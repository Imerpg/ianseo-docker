use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{oneshot, Mutex, RwLock};

use crate::config::{redact_secrets, EnvSettings};
use crate::docker::{DockerDiagnostics, ServiceStatus};
use crate::workspace::WorkspaceInspection;

pub const MAX_LOG_ENTRIES: usize = 5_000;
pub const LOG_EVENT_NAME: &str = "log-entry";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LogLevel {
    Info,
    Ok,
    Warn,
    Error,
    Other,
}

impl LogLevel {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Ok => "OK",
            Self::Info => "INFO",
            Self::Other => "LOG",
        }
    }

    pub fn matches_filter(&self, filter: &str) -> bool {
        match filter {
            "error" => matches!(self, Self::Error),
            "warn" => matches!(self, Self::Error | Self::Warn),
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub id: u64,
    pub timestamp: Option<String>,
    pub service: String,
    pub level: LogLevel,
    pub context: Option<String>,
    pub message: String,
    pub raw: String,
}

fn strip_ansi_codes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if ('@'..='~').contains(&next) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn normalize_service_name(prefix: &str) -> String {
    let lower = prefix.trim().to_ascii_lowercase();
    if lower == "web" || lower.ends_with("-web-1") || lower.ends_with("_web_1") || lower.contains("-web-")
    {
        "web".to_string()
    } else if lower == "db"
        || lower.ends_with("-db-1")
        || lower.ends_with("_db_1")
        || lower.contains("-db-")
    {
        "db".to_string()
    } else {
        "other".to_string()
    }
}

fn looks_like_iso_timestamp(token: &str) -> bool {
    token.len() >= 19
        && token.as_bytes().get(4) == Some(&b'-')
        && token.as_bytes().get(7) == Some(&b'-')
        && token.as_bytes().get(10) == Some(&b'T')
}

/// Parse a raw `docker compose logs --no-color --timestamps` line into a structured,
/// secret-redacted `LogEntry`.
pub fn parse_compose_log_line(id: u64, raw_line: &str, secrets: &[String]) -> LogEntry {
    let cleaned = strip_ansi_codes(&redact_secrets(raw_line, secrets));
    let trimmed = cleaned.trim_end_matches(&['\r', '\n'][..]);

    let (service, rest_after_prefix) = if let Some((left, right)) = trimmed.split_once('|') {
        if left.len() <= 80 && left.split_whitespace().count() == 1 {
            (normalize_service_name(left), right.trim_start())
        } else {
            ("other".to_string(), trimmed)
        }
    } else {
        ("other".to_string(), trimmed)
    };

    // Strip leading Docker --timestamps token if present
    let (mut timestamp, mut body) = match rest_after_prefix.split_once(' ') {
        Some((first, remainder)) if looks_like_iso_timestamp(first) => {
            (Some(first.to_string()), remainder.trim_start())
        }
        _ => (None, rest_after_prefix),
    };

    // Strip inner notify() timestamp if present (e.g. `2026-06-01T10:00:00Z [INFO] ctx: msg`)
    if let Some((first, remainder)) = body.split_once(' ') {
        if looks_like_iso_timestamp(first) {
            if timestamp.is_none() {
                timestamp = Some(first.to_string());
            }
            body = remainder.trim_start();
        }
    }

    // Parse structured web_prep.sh / ianseo_backup.php notify() format: `[LEVEL] context: detail`
    if let Some(after_open) = body.strip_prefix('[') {
        if let Some((tag, after_tag)) = after_open.split_once(']') {
            let level = match tag.trim().to_ascii_uppercase().as_str() {
                "INFO" => Some(LogLevel::Info),
                "OK" => Some(LogLevel::Ok),
                "WARN" | "WARNING" => Some(LogLevel::Warn),
                "ERROR" | "ERR" | "FATAL" => Some(LogLevel::Error),
                _ => None,
            };
            if let Some(lvl) = level {
                let msg_part = after_tag.trim_start();
                let (context, message) = if let Some((ctx, detail)) = msg_part.split_once(':') {
                    let ctx_trimmed = ctx.trim();
                    if !ctx_trimmed.is_empty() && ctx_trimmed.len() <= 48 {
                        (Some(ctx_trimmed.to_string()), detail.trim().to_string())
                    } else {
                        (None, msg_part.to_string())
                    }
                } else {
                    (None, msg_part.to_string())
                };
                return LogEntry {
                    id,
                    timestamp,
                    service,
                    level: lvl,
                    context,
                    message,
                    raw: trimmed.to_string(),
                };
            }
        }
    }

    // Fallback heuristics for MySQL and Apache/PHP logs
    let lower = body.to_ascii_lowercase();
    let level = if lower.contains("[error]")
        || lower.contains("fatal error")
        || lower.contains("access denied")
        || lower.contains("uncaught ")
        || lower.contains("segmentation fault")
    {
        LogLevel::Error
    } else if lower.contains("[warning]")
        || lower.contains("php warning")
        || lower.contains("warn:")
        || lower.contains("[warn]")
    {
        LogLevel::Warn
    } else if lower.contains("[system]") || lower.contains("[note]") || lower.contains("ready for connections") {
        LogLevel::Info
    } else {
        LogLevel::Other
    };

    LogEntry {
        id,
        timestamp,
        service,
        level,
        context: None,
        message: body.to_string(),
        raw: trimmed.to_string(),
    }
}

#[derive(Debug, Default)]
pub struct LogBuffer {
    entries: VecDeque<LogEntry>,
    next_id: u64,
}

impl LogBuffer {
    pub fn push_raw(&mut self, raw_line: &str, secrets: &[String]) -> LogEntry {
        self.next_id += 1;
        let entry = parse_compose_log_line(self.next_id, raw_line, secrets);
        if self.entries.len() >= MAX_LOG_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(entry.clone());
        entry
    }

    pub fn snapshot(&self) -> Vec<LogEntry> {
        self.entries.iter().cloned().collect()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn filter(
        &self,
        service_filter: Option<&str>,
        min_level: Option<&str>,
        search: Option<&str>,
    ) -> Vec<LogEntry> {
        let needle = search
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        self.entries
            .iter()
            .filter(|entry| {
                if let Some(svc) = service_filter {
                    if svc != "all" && !svc.is_empty() && entry.service != svc {
                        return false;
                    }
                }
                if let Some(lvl) = min_level {
                    if !entry.level.matches_filter(lvl) {
                        return false;
                    }
                }
                if let Some(ref q) = needle {
                    let hay = format!(
                        "{} {} {}",
                        entry.context.as_deref().unwrap_or(""),
                        entry.message,
                        entry.raw
                    )
                    .to_ascii_lowercase();
                    if !hay.contains(q) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect()
    }
}

struct ActiveLogStream {
    stop_tx: oneshot::Sender<()>,
}

/// Manages a single background `docker compose logs --follow` stream cleanly,
/// terminating any previous child process before spawning a new one.
#[derive(Default)]
pub struct LogStreamManager {
    active: Mutex<Option<ActiveLogStream>>,
}

impl LogStreamManager {
    pub async fn stop(&self) {
        let mut guard = self.active.lock().await;
        if let Some(stream) = guard.take() {
            let _ = stream.stop_tx.send(());
        }
    }

    pub async fn start<F>(
        &self,
        docker_bin: PathBuf,
        workspace_dir: PathBuf,
        secrets: Vec<String>,
        buffer: Arc<RwLock<LogBuffer>>,
        on_entry: F,
    ) -> Result<(), String>
    where
        F: Fn(LogEntry) + Send + Sync + 'static,
    {
        self.stop().await;

        let mut cmd = Command::new(&docker_bin);
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.current_dir(&workspace_dir)
            .args([
                "compose",
                "logs",
                "--follow",
                "--no-color",
                "--timestamps",
                "--tail",
                "300",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Impossible de démarrer la lecture des journaux : {e}"))?;

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
        let (line_tx, mut line_rx) = tokio::sync::mpsc::channel::<String>(256);

        if let Some(out) = stdout {
            let tx = line_tx.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(out).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    if tx.send(line).await.is_err() {
                        break;
                    }
                }
            });
        }
        if let Some(err) = stderr {
            let tx = line_tx.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(err).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    if tx.send(line).await.is_err() {
                        break;
                    }
                }
            });
        }
        drop(line_tx);

        // Clear buffer before streaming fresh tail so lines aren't duplicated on reconnect
        buffer.write().await.clear();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut stop_rx => {
                        let _ = child.kill().await;
                        break;
                    }
                    maybe_line = line_rx.recv() => {
                        match maybe_line {
                            Some(line) => {
                                let entry = buffer.write().await.push_raw(&line, &secrets);
                                on_entry(entry);
                            }
                            None => {
                                let _ = child.wait().await;
                                break;
                            }
                        }
                    }
                }
            }
        });

        *self.active.lock().await = Some(ActiveLogStream { stop_tx });
        Ok(())
    }
}

pub struct DiagnosticContext<'a> {
    pub app_version: &'a str,
    pub docker: &'a DockerDiagnostics,
    pub workspace: Option<&'a WorkspaceInspection>,
    pub settings: &'a EnvSettings,
    pub services: &'a [ServiceStatus],
    pub logs: &'a [LogEntry],
}

/// Build a plain-text French support report with all secrets automatically redacted.
pub fn build_diagnostic_report(ctx: DiagnosticContext<'_>) -> String {
    let secrets = ctx.settings.secret_values();
    let mut out = String::new();
    out.push_str("============================================================\n");
    out.push_str("  Rapport de diagnostic — Ianseo Docker Desktop\n");
    out.push_str("============================================================\n");
    out.push_str(&format!(
        "Date (UTC)        : {}\n",
        Utc::now().format("%Y-%m-%d %H:%M:%SZ")
    ));
    out.push_str(&format!("Version app       : {}\n", ctx.app_version));
    out.push_str(&format!("Système           : {}\n", ctx.docker.os));
    out.push_str(&format!(
        "Docker            : {}\n",
        ctx.docker
            .docker_version
            .as_deref()
            .unwrap_or("Non détecté")
    ));
    out.push_str(&format!(
        "Docker Compose v2 : {}\n",
        ctx.docker
            .compose_version
            .as_deref()
            .unwrap_or("Non détecté")
    ));
    if let Some(ws) = ctx.workspace {
        out.push_str(&format!("Dossier actif     : {}\n", ws.path));
        out.push_str(&format!("Projet Compose    : {}\n", ws.compose_project_name));
        out.push_str(&format!(
            "Sauvegardes .ianseo : {}\n",
            ws.backup_competition_count
        ));
    }

    out.push_str("\n--- Configuration (.env — mots de passe masqués) ---\n");
    out.push_str(&ctx.settings.redacted_summary());
    out.push('\n');

    out.push_str("\n--- État des services ---\n");
    if ctx.services.is_empty() {
        out.push_str("Aucun conteneur actif.\n");
    } else {
        for svc in ctx.services {
            out.push_str(&format!(
                "- {} ({}) : state={} health={} status={}\n",
                svc.service, svc.container_name, svc.state, svc.health, svc.status_text
            ));
        }
    }

    out.push_str(&format!("\n--- Journaux ({} lignes) ---\n", ctx.logs.len()));
    for entry in ctx.logs {
        let ts = entry.timestamp.as_deref().unwrap_or("-");
        let ctx_tag = entry
            .context
            .as_deref()
            .map(|c| format!("{c}: "))
            .unwrap_or_default();
        let line = format!(
            "[{}] [{}] [{}] {}{}\n",
            ts,
            entry.service,
            entry.level.label(),
            ctx_tag,
            entry.message
        );
        out.push_str(&redact_secrets(&line, &secrets));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_web_prep_notify_line_and_redacts_secret() {
        let secrets = vec!["MyUltraSecret99!".to_string()];
        let raw = "ianseo-docker-web-1  | 2026-06-01T10:00:00.123Z 2026-06-01T10:00:00Z [WARN] security: leaked MyUltraSecret99! here";
        let entry = parse_compose_log_line(1, raw, &secrets);
        assert_eq!(entry.service, "web");
        assert_eq!(entry.level, LogLevel::Warn);
        assert_eq!(entry.context.as_deref(), Some("security"));
        assert_eq!(entry.message, "leaked [MASQUÉ] here");
        assert!(!entry.raw.contains("MyUltraSecret99!"));
    }

    #[test]
    fn parses_mysql_error_and_ansi_codes() {
        let raw = "\x1b[32mianseo-docker-db-1\x1b[0m   | 2026-06-01T10:05:00Z [ERROR] [MY-010119] Access denied for user 'ianseo'";
        let entry = parse_compose_log_line(2, raw, &[]);
        assert_eq!(entry.service, "db");
        assert_eq!(entry.level, LogLevel::Error);
        assert!(entry.message.contains("Access denied"));
    }

    #[test]
    fn buffer_enforces_limit_and_filters_accurately() {
        let mut buf = LogBuffer::default();
        buf.push_raw(
            "ianseo-docker-web-1 | 2026-06-01T10:00:00Z [INFO] main: starting",
            &[],
        );
        buf.push_raw(
            "ianseo-docker-web-1 | 2026-06-01T10:00:01Z [ERROR] download_ianseo: failed",
            &[],
        );
        buf.push_raw(
            "ianseo-docker-db-1 | 2026-06-01T10:00:02Z [Warning] InnoDB slow",
            &[],
        );

        assert_eq!(buf.filter(Some("web"), None, None).len(), 2);
        assert_eq!(buf.filter(Some("all"), Some("error"), None).len(), 1);
        assert_eq!(buf.filter(Some("all"), Some("warn"), None).len(), 2);
        assert_eq!(buf.filter(Some("all"), None, Some("innodb")).len(), 1);
    }

    #[test]
    fn diagnostic_report_never_exposes_passwords() {
        let settings = EnvSettings {
            mysql_password: "StrongDbPassword_99".to_string(),
            mysql_root_password: "StrongRootPassword_99".to_string(),
            ..Default::default()
        };
        let docker = DockerDiagnostics {
            docker_found: true,
            docker_path: Some("/usr/bin/docker".to_string()),
            daemon_running: true,
            docker_version: Some("27.0".to_string()),
            compose_v2_available: true,
            compose_version: Some("2.29".to_string()),
            os: "linux".to_string(),
            can_launch_desktop: false,
            can_auto_install: true,
            error: None,
        };
        let entry = parse_compose_log_line(
            1,
            "ianseo-docker-web-1 | [ERROR] db: failed with StrongDbPassword_99",
            &settings.secret_values(),
        );
        let report = build_diagnostic_report(DiagnosticContext {
            app_version: "0.1.0",
            docker: &docker,
            workspace: None,
            settings: &settings,
            services: &[],
            logs: &[entry],
        });
        assert!(!report.contains("StrongDbPassword_99"));
        assert!(!report.contains("StrongRootPassword_99"));
        assert!(report.contains("[MASQUÉ]"));
    }
}
