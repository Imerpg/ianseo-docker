use serde::{Deserialize, Serialize};
use std::env;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::config::redact_secrets;
use crate::errors::{classify_docker_error, AppError};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DockerDiagnostics {
    pub docker_found: bool,
    pub docker_path: Option<String>,
    pub daemon_running: bool,
    pub docker_version: Option<String>,
    pub compose_v2_available: bool,
    pub compose_version: Option<String>,
    pub os: String,
    pub can_launch_desktop: bool,
    pub error: Option<AppError>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatus {
    pub service: String,
    pub container_name: String,
    pub state: String,
    pub health: String,
    pub status_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub operation: String,
    pub step_index: u8,
    pub total_steps: u8,
    pub percent: u8,
    pub label: String,
    pub detail_line: Option<String>,
}

fn current_os_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn docker_exe_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "docker.exe"
    } else {
        "docker"
    }
}

/// Apply platform-specific flags so Windows never flashes a console window
/// when running background Docker CLI commands.
fn configure_command(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd;
}

/// Locate the `docker` CLI binary robustly across Windows, macOS (including GUI launches
/// where `/usr/local/bin` and `/opt/homebrew/bin` are omitted from `PATH`), and Linux.
pub fn locate_docker_binary(custom_path: Option<&str>) -> Option<PathBuf> {
    if let Some(custom) = custom_path {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    let exe = docker_exe_name();
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    standard_docker_candidates()
        .into_iter()
        .find(|candidate| candidate.is_file())
}

fn standard_docker_candidates() -> Vec<PathBuf> {
    let mut list = Vec::new();
    #[cfg(target_os = "macos")]
    {
        list.push(PathBuf::from("/usr/local/bin/docker"));
        list.push(PathBuf::from("/opt/homebrew/bin/docker"));
        list.push(PathBuf::from(
            "/Applications/Docker.app/Contents/Resources/bin/docker",
        ));
        if let Some(home) = dirs::home_dir() {
            list.push(home.join(".rd/bin/docker"));
            list.push(home.join(".orbstack/bin/docker"));
            list.push(home.join(".docker/bin/docker"));
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(pf) = env::var_os("ProgramFiles") {
            list.push(
                PathBuf::from(pf)
                    .join("Docker")
                    .join("Docker")
                    .join("resources")
                    .join("bin")
                    .join("docker.exe"),
            );
        }
        if let Some(local) = env::var_os("LocalAppData") {
            list.push(
                PathBuf::from(local)
                    .join("Docker")
                    .join("Docker")
                    .join("resources")
                    .join("bin")
                    .join("docker.exe"),
            );
        }
    }
    #[cfg(target_os = "linux")]
    {
        list.push(PathBuf::from("/usr/bin/docker"));
        list.push(PathBuf::from("/usr/local/bin/docker"));
        list.push(PathBuf::from("/snap/bin/docker"));
    }
    list
}

fn can_launch_docker_desktop() -> bool {
    #[cfg(target_os = "macos")]
    {
        Path::new("/Applications/Docker.app").exists()
    }
    #[cfg(target_os = "windows")]
    {
        env::var_os("ProgramFiles")
            .map(|pf| {
                PathBuf::from(pf)
                    .join("Docker")
                    .join("Docker")
                    .join("Docker Desktop.exe")
                    .is_file()
            })
            .unwrap_or(false)
    }
    #[cfg(target_os = "linux")]
    {
        false
    }
}

/// Attempt to start Docker Desktop on Windows or macOS without opening a terminal.
pub async fn launch_docker_desktop() -> Result<(), AppError> {
    #[cfg(target_os = "macos")]
    {
        let status = Command::new("open")
            .args(["-a", "Docker"])
            .status()
            .await
            .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;
        if status.success() {
            return Ok(());
        }
        return Err(AppError::docker_stopped(Some(
            "Impossible de lancer Docker.app automatiquement.".to_string(),
        )));
    }
    #[cfg(target_os = "windows")]
    {
        let desktop_exe = env::var_os("ProgramFiles")
            .map(|pf| {
                PathBuf::from(pf)
                    .join("Docker")
                    .join("Docker")
                    .join("Docker Desktop.exe")
            })
            .filter(|p| p.is_file());
        if let Some(exe) = desktop_exe {
            let mut cmd = Command::new(exe);
            configure_command(&mut cmd);
            cmd.spawn()
                .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;
            return Ok(());
        }
        return Err(AppError::docker_stopped(Some(
            "Docker Desktop.exe introuvable dans Program Files.".to_string(),
        )));
    }
    #[cfg(target_os = "linux")]
    {
        Err(AppError::docker_stopped(Some(
            "Sur Linux, démarrez le service Docker avec : sudo systemctl enable --now docker"
                .to_string(),
        )))
    }
}

/// Inspect Docker CLI, daemon availability, and Docker Compose v2 plugin status.
pub async fn check_docker(custom_path: Option<&str>) -> DockerDiagnostics {
    let os = current_os_name().to_string();
    let can_launch = can_launch_docker_desktop();

    let Some(docker_bin) = locate_docker_binary(custom_path) else {
        return DockerDiagnostics {
            docker_found: false,
            docker_path: None,
            daemon_running: false,
            docker_version: None,
            compose_v2_available: false,
            compose_version: None,
            os,
            can_launch_desktop: can_launch,
            error: Some(AppError::docker_missing()),
        };
    };

    let docker_path = Some(docker_bin.display().to_string());

    let mut ver_cmd = Command::new(&docker_bin);
    configure_command(&mut ver_cmd);
    let docker_version = ver_cmd
        .args(["--version"])
        .output()
        .await
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());

    // Check Compose v2 plugin availability
    let mut compose_cmd = Command::new(&docker_bin);
    configure_command(&mut compose_cmd);
    let compose_out = compose_cmd
        .args(["compose", "version", "--short"])
        .output()
        .await;
    let (compose_v2_available, compose_version, compose_err) = match compose_out {
        Ok(o) if o.status.success() => (
            true,
            Some(String::from_utf8_lossy(&o.stdout).trim().to_string()),
            None,
        ),
        Ok(o) => {
            let combined = format!(
                "{}\n{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            (false, None, Some(combined.trim().to_string()))
        }
        Err(e) => (false, None, Some(e.to_string())),
    };

    // Check Docker daemon connectivity
    let mut info_cmd = Command::new(&docker_bin);
    configure_command(&mut info_cmd);
    let info_out = info_cmd
        .args(["info", "--format", "{{.ServerVersion}}"])
        .output()
        .await;

    let (daemon_running, daemon_err) = match info_out {
        Ok(o) if o.status.success() => (true, None),
        Ok(o) => {
            let combined = format!(
                "{}\n{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            (false, Some(classify_docker_error(&combined, None, None, &[])))
        }
        Err(e) => (false, Some(AppError::docker_stopped(Some(e.to_string())))),
    };

    let error = if !daemon_running {
        daemon_err.or_else(|| Some(AppError::docker_stopped(None)))
    } else if !compose_v2_available {
        Some(AppError::compose_v2_missing(compose_err))
    } else {
        None
    };

    DockerDiagnostics {
        docker_found: true,
        docker_path,
        daemon_running,
        docker_version,
        compose_v2_available,
        compose_version,
        os,
        can_launch_desktop: can_launch,
        error,
    }
}

/// Parse `docker compose ps --format json` output, supporting both NDJSON (Compose >= 2.21)
/// and JSON arrays (older Compose v2).
pub fn parse_compose_ps_json(raw: &str) -> Vec<ServiceStatus> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let values: Vec<serde_json::Value> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed).unwrap_or_default()
    } else {
        trimmed
            .lines()
            .filter_map(|line| {
                let l = line.trim();
                if l.is_empty() {
                    None
                } else {
                    serde_json::from_str::<serde_json::Value>(l).ok()
                }
            })
            .collect()
    };

    values
        .into_iter()
        .filter_map(|val| {
            let service = val.get("Service")?.as_str()?.to_string();
            let container_name = val
                .get("Name")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let state = val
                .get("State")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_ascii_lowercase();
            let health = val
                .get("Health")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let status_text = val
                .get("Status")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            Some(ServiceStatus {
                service,
                container_name,
                state,
                health,
                status_text,
            })
        })
        .collect()
}

pub async fn get_compose_services(
    docker_bin: &Path,
    workspace_dir: &Path,
) -> Result<Vec<ServiceStatus>, AppError> {
    let mut cmd = Command::new(docker_bin);
    configure_command(&mut cmd);
    let out = cmd
        .current_dir(workspace_dir)
        .args(["compose", "ps", "--all", "--format", "json"])
        .output()
        .await
        .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(classify_docker_error(&stderr, None, None, &[]));
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    Ok(parse_compose_ps_json(&stdout))
}

/// Check if the project's persistent `db_volume` already exists in Docker.
pub async fn has_existing_db_volume(docker_bin: &Path, compose_project_name: &str) -> bool {
    let target = format!("{compose_project_name}_db_volume");
    let mut cmd = Command::new(docker_bin);
    configure_command(&mut cmd);
    let Ok(out) = cmd
        .args([
            "volume",
            "ls",
            "--filter",
            &format!("name=^{target}$"),
            "--format",
            "{{.Name}}",
        ])
        .output()
        .await
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|line| line.trim() == target)
}

/// Map a raw Docker Compose or `web_prep.sh` log line into a friendly French progress milestone.
pub fn parse_progress_milestone(line: &str) -> Option<(u8, u8, &'static str)> {
    let lower = line.to_ascii_lowercase();
    if lower.contains("building") || lower.contains("=> [") || lower.contains("install-php-extensions")
    {
        return Some((2, 25, "Construction de l’environnement serveur…"));
    }
    if lower.contains("pulling") || lower.contains("downloading") && lower.contains("mysql") {
        return Some((2, 30, "Téléchargement de la base de données…"));
    }
    if lower.contains("container") && (lower.contains("starting") || lower.contains("creating")) {
        return Some((3, 45, "Démarrage de la base de données et du serveur…"));
    }
    if lower.contains("waiting") && lower.contains("db") {
        return Some((3, 52, "Initialisation de la base de données…"));
    }
    if lower.contains("download_ianseo") {
        return Some((4, 62, "Téléchargement d’Ianseo…"));
    }
    if lower.contains("extract_ianseo_zip") {
        return Some((4, 70, "Extraction des fichiers d’Ianseo…"));
    }
    if lower.contains("install_modules") {
        return Some((4, 76, "Préparation des modules complémentaires…"));
    }
    if lower.contains("update_ianseo") || lower.contains("generate_config") {
        return Some((4, 82, "Configuration de la base Ianseo…"));
    }
    if lower.contains("doupdate") || lower.contains("showprocess") {
        return Some((4, 88, "Vérification et mise à jour d’Ianseo…"));
    }
    if lower.contains("import_competitions") {
        return Some((4, 94, "Synchronisation des sauvegardes de compétitions…"));
    }
    if lower.contains("ianseo is ready") || (lower.contains("container") && lower.contains("healthy"))
    {
        return Some((5, 100, "Ianseo est prêt !"));
    }
    None
}

pub struct ComposeRunOptions<'a> {
    pub docker_bin: &'a Path,
    pub workspace_dir: &'a Path,
    pub args: &'a [&'a str],
    pub operation: &'a str,
    pub configured_port: Option<u16>,
    pub fallback_port: Option<u16>,
    pub secrets: &'a [String],
}

/// Execute `docker compose <args>` directly (without a shell), streaming redacted output lines
/// and progress events back to the caller.
pub async fn run_compose_streaming<F>(
    opts: ComposeRunOptions<'_>,
    mut on_progress: F,
) -> Result<String, AppError>
where
    F: FnMut(ProgressEvent),
{
    let mut cmd = Command::new(opts.docker_bin);
    configure_command(&mut cmd);
    cmd.current_dir(opts.workspace_dir)
        .arg("compose")
        .args(opts.args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(256);

    if let Some(out) = stdout {
        let tx_out = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tx_out.send(line).await.is_err() {
                    break;
                }
            }
        });
    }
    if let Some(err) = stderr {
        let tx_err = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tx_err.send(line).await.is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);

    let mut collected = Vec::<String>::new();
    let mut current_step = 1u8;
    let mut current_percent = 10u8;
    let mut current_label = "Préparation de l’opération…".to_string();

    while let Some(raw_line) = rx.recv().await {
        let safe_line = redact_secrets(&raw_line, opts.secrets);
        if let Some((step, pct, label)) = parse_progress_milestone(&safe_line) {
            if pct >= current_percent {
                current_step = step;
                current_percent = pct;
                current_label = label.to_string();
            }
        }
        on_progress(ProgressEvent {
            operation: opts.operation.to_string(),
            step_index: current_step,
            total_steps: 5,
            percent: current_percent,
            label: current_label.clone(),
            detail_line: Some(safe_line.clone()),
        });
        collected.push(safe_line);
        if collected.len() > 2000 {
            collected.drain(0..500);
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;

    let full_output = collected.join("\n");
    if !status.success() {
        return Err(classify_docker_error(
            &full_output,
            opts.configured_port,
            opts.fallback_port,
            opts.secrets,
        ));
    }

    on_progress(ProgressEvent {
        operation: opts.operation.to_string(),
        step_index: 5,
        total_steps: 5,
        percent: 100,
        label: "Opération terminée.".to_string(),
        detail_line: None,
    });

    Ok(full_output)
}

/// Execute `docker compose exec -T` with optional environment variables (forwarded via child
/// process env with `-e KEY` so values NEVER appear in CLI arguments) and optional stdin payload.
pub async fn run_compose_exec_with_input(
    docker_bin: &Path,
    workspace_dir: &Path,
    service: &str,
    env_vars: &[(&str, &str)],
    cmd_args: &[&str],
    stdin_payload: Option<&[u8]>,
    secrets: &[String],
) -> Result<String, AppError> {
    use tokio::io::AsyncWriteExt;

    let mut cmd = Command::new(docker_bin);
    configure_command(&mut cmd);
    cmd.current_dir(workspace_dir).args(["compose", "exec", "-T"]);
    for (k, v) in env_vars {
        cmd.env(k, v);
        cmd.arg("-e").arg(k);
    }
    cmd.arg(service)
        .args(cmd_args)
        .stdin(if stdin_payload.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;

    if let Some(payload) = stdin_payload {
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(payload)
                .await
                .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;
            let _ = stdin.shutdown().await;
        }
    }

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;

    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let redacted = redact_secrets(&combined, secrets);
    if !output.status.success() {
        return Err(classify_docker_error(&redacted, None, None, secrets));
    }
    Ok(redacted)
}

/// Remove previously installed custom modules under `/var/www/html/ianseo/Modules/Custom`
/// so disabling (`none`) or switching `IANSEO_MODULES` leaves no stale module files behind.
pub async fn cleanup_custom_modules(
    docker_bin: &Path,
    workspace_dir: &Path,
    secrets: &[String],
) -> Result<(), AppError> {
    let mut paths: Vec<String> = vec![
        "/var/www/html/ianseo/Modules/Custom/_shared".to_string(),
        "/var/www/html/ianseo/Modules/Custom/.installed_modules".to_string(),
    ];
    for module in crate::config::custom_modules_catalog() {
        paths.push(format!("/var/www/html/ianseo/Modules/Custom/{}", module.id));
    }

    let mut args: Vec<&str> = vec!["rm", "-rf"];
    for p in &paths {
        args.push(p.as_str());
    }

    run_compose_exec_with_input(docker_bin, workspace_dir, "web", &[], &args, None, secrets)
        .await?;
    Ok(())
}

/// Remove `Common/config.inc.php` inside `web_volume` so `web_prep.sh` regenerates it
/// atomically with `var_export()` and `0640` permissions on the next start/recreate.
pub async fn remove_ianseo_config_inc(
    docker_bin: &Path,
    workspace_dir: &Path,
    secrets: &[String],
) -> Result<(), AppError> {
    run_compose_exec_with_input(
        docker_bin,
        workspace_dir,
        "web",
        &[],
        &["rm", "-f", "/var/www/html/ianseo/Common/config.inc.php"],
        None,
        secrets,
    )
    .await?;
    Ok(())
}

pub struct MysqlRotationOptions<'a> {
    pub docker_bin: &'a Path,
    pub workspace_dir: &'a Path,
    pub current_root_password: &'a str,
    pub mysql_user: &'a str,
    pub new_user_password: &'a str,
    pub new_root_password: &'a str,
    pub secrets: &'a [String],
}

/// Safely rotate the application and root MySQL passwords in the running `db` container.
/// Both passwords must already be validated by `validate_password_value` (no quotes/semicolons).
pub async fn execute_mysql_password_rotation(opts: MysqlRotationOptions<'_>) -> Result<(), AppError> {
    let sql = format!(
        "ALTER USER IF EXISTS '{}'@'%' IDENTIFIED BY '{}';\n\
         ALTER USER IF EXISTS '{}'@'localhost' IDENTIFIED BY '{}';\n\
         ALTER USER IF EXISTS 'root'@'localhost' IDENTIFIED BY '{}';\n\
         ALTER USER IF EXISTS 'root'@'%' IDENTIFIED BY '{}';\n\
         FLUSH PRIVILEGES;\n",
        opts.mysql_user,
        opts.new_user_password,
        opts.mysql_user,
        opts.new_user_password,
        opts.new_root_password,
        opts.new_root_password
    );

    run_compose_exec_with_input(
        opts.docker_bin,
        opts.workspace_dir,
        "db",
        &[("MYSQL_PWD", opts.current_root_password)],
        &["mysql", "-u", "root"],
        Some(sql.as_bytes()),
        opts.secrets,
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compose_ps_ndjson_and_array() {
        let ndjson = "\
{\"Service\":\"db\",\"Name\":\"ianseo-docker-db-1\",\"State\":\"running\",\"Health\":\"healthy\",\"Status\":\"Up 3 minutes (healthy)\"}
{\"Service\":\"web\",\"Name\":\"ianseo-docker-web-1\",\"State\":\"running\",\"Health\":\"starting\",\"Status\":\"Up 10 seconds (health: starting)\"}
";
        let services = parse_compose_ps_json(ndjson);
        assert_eq!(services.len(), 2);
        assert_eq!(services[0].service, "db");
        assert_eq!(services[0].health, "healthy");
        assert_eq!(services[1].service, "web");
        assert_eq!(services[1].health, "starting");

        let array = "[{\"Service\":\"web\",\"Name\":\"x-web-1\",\"State\":\"exited\",\"Health\":\"\",\"Status\":\"Exited (0) 2 minutes ago\"}]";
        let services_arr = parse_compose_ps_json(array);
        assert_eq!(services_arr.len(), 1);
        assert_eq!(services_arr[0].state, "exited");
    }

    #[test]
    fn parses_web_prep_progress_milestones() {
        assert_eq!(
            parse_progress_milestone("2026-06-01T10:00:00Z [INFO] download_ianseo: downloading"),
            Some((4, 62, "Téléchargement d’Ianseo…"))
        );
        assert_eq!(
            parse_progress_milestone("2026-06-01T10:01:00Z [OK] main: Ianseo is ready"),
            Some((5, 100, "Ianseo est prêt !"))
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn mock_docker_binary_diagnostics_and_ps() {
        use std::os::unix::fs::PermissionsExt;
        use tempfile::TempDir;

        let tmp = TempDir::new().unwrap();
        let fake_docker = tmp.path().join("docker");
        let script = r#"#!/bin/sh
case "$1" in
  --version)
    echo "Docker version 27.3.1, build mock"
    exit 0
    ;;
  info)
    echo "27.3.1"
    exit 0
    ;;
  compose)
    if [ "$2" = "version" ]; then
      echo "2.29.7"
      exit 0
    fi
    if [ "$2" = "ps" ]; then
      echo '{"Service":"db","Name":"test-db-1","State":"running","Health":"healthy","Status":"Up 5m (healthy)"}'
      echo '{"Service":"web","Name":"test-web-1","State":"running","Health":"healthy","Status":"Up 5m (healthy)"}'
      exit 0
    fi
    if [ "$2" = "up" ]; then
      echo "Building web"
      echo "Container test-web-1 Healthy"
      exit 0
    fi
    ;;
  volume)
    echo "ianseo-docker_db_volume"
    exit 0
    ;;
esac
exit 0
"#;
        std::fs::write(&fake_docker, script).unwrap();
        std::fs::set_permissions(&fake_docker, std::fs::Permissions::from_mode(0o755)).unwrap();

        let diag = check_docker(Some(&fake_docker.display().to_string())).await;
        assert!(diag.docker_found);
        assert!(diag.daemon_running);
        assert!(diag.compose_v2_available);
        assert!(diag.error.is_none());

        let svcs = get_compose_services(&fake_docker, tmp.path()).await.unwrap();
        assert_eq!(svcs.len(), 2);
        assert!(has_existing_db_volume(&fake_docker, "ianseo-docker").await);

        let mut events = Vec::new();
        let out = run_compose_streaming(
            ComposeRunOptions {
                docker_bin: &fake_docker,
                workspace_dir: tmp.path(),
                args: &["up", "-d", "--build", "--wait"],
                operation: "start",
                configured_port: Some(80),
                fallback_port: Some(8080),
                secrets: &[],
            },
            |ev| events.push(ev),
        )
        .await
        .unwrap();
        assert!(out.contains("Healthy"));
        assert!(events.iter().any(|e| e.percent == 100));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn mock_docker_password_rotation_and_module_cleanup() {
        use std::os::unix::fs::PermissionsExt;
        use tempfile::TempDir;

        let tmp = TempDir::new().unwrap();
        let fake_docker = tmp.path().join("docker");
        let args_log = tmp.path().join("args.log");
        let stdin_log = tmp.path().join("stdin.log");
        let env_log = tmp.path().join("env.log");

        let script = format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$*\" >> \"{}\"\n\
             printf '%s\\n' \"${{MYSQL_PWD:-}}\" >> \"{}\"\n\
             cat >> \"{}\"\n\
             exit 0\n",
            args_log.display(),
            env_log.display(),
            stdin_log.display()
        );
        std::fs::write(&fake_docker, script).unwrap();
        std::fs::set_permissions(&fake_docker, std::fs::Permissions::from_mode(0o755)).unwrap();

        execute_mysql_password_rotation(MysqlRotationOptions {
            docker_bin: &fake_docker,
            workspace_dir: tmp.path(),
            current_root_password: "OldRootSecret_123",
            mysql_user: "ianseo",
            new_user_password: "NewUserSecret_456",
            new_root_password: "NewRootSecret_789",
            secrets: &["OldRootSecret_123".to_string()],
        })
        .await
        .unwrap();

        let recorded_args = std::fs::read_to_string(&args_log).unwrap();
        let recorded_env = std::fs::read_to_string(&env_log).unwrap();
        let recorded_stdin = std::fs::read_to_string(&stdin_log).unwrap();

        // Password must NOT appear in CLI arguments, only in child env
        assert!(!recorded_args.contains("OldRootSecret_123"));
        assert!(recorded_args.contains("-e MYSQL_PWD"));
        assert!(recorded_env.contains("OldRootSecret_123"));
        assert!(recorded_stdin.contains("ALTER USER IF EXISTS 'ianseo'@'%' IDENTIFIED BY 'NewUserSecret_456'"));
        assert!(recorded_stdin.contains("FLUSH PRIVILEGES;"));

        cleanup_custom_modules(&fake_docker, tmp.path(), &[])
            .await
            .unwrap();
        let recorded_args_after = std::fs::read_to_string(&args_log).unwrap();
        assert!(recorded_args_after.contains("/var/www/html/ianseo/Modules/Custom/_shared"));
        assert!(recorded_args_after.contains("/var/www/html/ianseo/Modules/Custom/GUIDE"));
    }
}
