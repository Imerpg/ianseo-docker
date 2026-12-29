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
    pub can_auto_install: bool,
    pub error: Option<AppError>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DockerInstallOutcome {
    pub diagnostics: DockerDiagnostics,
    pub reboot_recommended: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UninstallCapabilities {
    pub os: String,
    pub can_auto_uninstall_docker: bool,
    pub has_windows_uninstaller: bool,
    pub is_wsl: bool,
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
        for env_key in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(pf) = env::var_os(env_key) {
                list.push(
                    PathBuf::from(pf)
                        .join("Docker")
                        .join("Docker")
                        .join("resources")
                        .join("bin")
                        .join("docker.exe"),
                );
            }
        }
        if let Some(local) = env::var_os("LocalAppData") {
            let local_path = PathBuf::from(local);
            list.push(
                local_path
                    .join("Docker")
                    .join("Docker")
                    .join("resources")
                    .join("bin")
                    .join("docker.exe"),
            );
            list.push(
                local_path
                    .join("Programs")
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

/// Derive candidate Windows GUI launcher executables relative to a discovered `docker.exe` path
/// (e.g. `D:\Docker\Docker\resources\bin\docker.exe` -> `D:\Docker\Docker\Docker Desktop.exe`).
pub fn resolve_docker_desktop_candidates_from_cli_path(docker_bin: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let mut current = docker_bin.parent();
    for _ in 0..4 {
        let Some(dir) = current else {
            break;
        };
        candidates.push(dir.join("Docker Desktop.exe"));
        candidates.push(dir.join("Rancher Desktop.exe"));
        candidates.push(dir.join("Podman Desktop.exe"));
        current = dir.parent();
    }
    candidates
}

/// Parse a `REG_SZ` / `REG_EXPAND_SZ` value from `reg.exe query` output.
pub fn parse_windows_reg_query_value(output: &str) -> Option<String> {
    for line in output.lines() {
        for marker in ["REG_EXPAND_SZ", "REG_SZ"] {
            if let Some((_, rhs)) = line.split_once(marker) {
                let cleaned = rhs.trim().trim_matches('"').trim();
                if !cleaned.is_empty() {
                    return Some(cleaned.to_string());
                }
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn query_windows_registry_path(key: &str, value_name: Option<&str>) -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new("reg.exe");
    cmd.creation_flags(CREATE_NO_WINDOW).args(["query", key]);
    match value_name {
        Some(name) => {
            cmd.args(["/v", name]);
        }
        None => {
            cmd.arg("/ve");
        }
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let val = parse_windows_reg_query_value(&raw)?;
    let path = PathBuf::from(&val);
    if path.is_file() {
        return Some(path);
    }
    let joined = path.join("Docker Desktop.exe");
    if joined.is_file() {
        return Some(joined);
    }
    None
}

#[cfg(target_os = "windows")]
fn find_windows_docker_desktop_exe(docker_bin: Option<&Path>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for env_key in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = env::var_os(env_key) {
            let base = PathBuf::from(pf);
            candidates.push(base.join("Docker").join("Docker").join("Docker Desktop.exe"));
            candidates.push(base.join("Rancher Desktop").join("Rancher Desktop.exe"));
        }
    }
    if let Some(local) = env::var_os("LocalAppData") {
        let base = PathBuf::from(local);
        candidates.push(base.join("Docker").join("Docker").join("Docker Desktop.exe"));
        candidates.push(
            base.join("Programs")
                .join("Docker")
                .join("Docker")
                .join("Docker Desktop.exe"),
        );
        candidates.push(
            base.join("Programs")
                .join("Rancher Desktop")
                .join("Rancher Desktop.exe"),
        );
    }
    if let Some(bin) = docker_bin {
        candidates.extend(resolve_docker_desktop_candidates_from_cli_path(bin));
    }

    if let Some(found) = candidates.into_iter().find(|p| p.is_file()) {
        return Some(found);
    }

    let reg_queries: &[(&str, Option<&str>)] = &[
        (r"HKLM\SOFTWARE\Docker Inc.\Docker\1.0", Some("AppPath")),
        (r"HKCU\SOFTWARE\Docker Inc.\Docker\1.0", Some("AppPath")),
        (
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\Docker Desktop.exe",
            None,
        ),
        (
            r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\Docker Desktop.exe",
            None,
        ),
        (
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Docker Desktop",
            Some("InstallLocation"),
        ),
        (
            r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Docker Desktop",
            Some("InstallLocation"),
        ),
    ];
    for (key, value_name) in reg_queries {
        if let Some(found) = query_windows_registry_path(key, *value_name) {
            return Some(found);
        }
    }

    None
}

#[cfg(target_os = "windows")]
fn find_windows_docker_shortcut() -> Option<PathBuf> {
    for env_key in ["ProgramData", "APPDATA"] {
        if let Some(base) = env::var_os(env_key) {
            let shortcut = PathBuf::from(base)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Docker Desktop.lnk");
            if shortcut.is_file() {
                return Some(shortcut);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn linux_binary_exists(name: &str) -> bool {
    [
        format!("/usr/bin/{name}"),
        format!("/bin/{name}"),
        format!("/usr/sbin/{name}"),
        format!("/sbin/{name}"),
    ]
    .iter()
    .any(|p| Path::new(p).is_file())
}

#[cfg(target_os = "linux")]
pub fn is_wsl_linux() -> bool {
    env::var_os("WSL_DISTRO_NAME").is_some()
        || std::fs::read_to_string("/proc/version")
            .map(|v| v.to_ascii_lowercase().contains("microsoft"))
            .unwrap_or(false)
}

pub fn is_valid_posix_username(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first == b'_') {
        return false;
    }
    bytes
        .iter()
        .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

#[cfg(target_os = "linux")]
async fn resolve_linux_current_username() -> Result<String, AppError> {
    let out = Command::new("id")
        .arg("-un")
        .output()
        .await
        .map_err(|e| AppError::validation(format!("Impossible d'identifier l'utilisateur Linux courant : {e}")))?;
    if !out.status.success() {
        return Err(AppError::validation(
            "Impossible d'identifier l'utilisateur Linux courant via id -un.",
        ));
    }
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if is_valid_posix_username(&name) {
        Ok(name)
    } else {
        Err(AppError::validation(
            "Nom d'utilisateur Linux invalide pour l'attribution des droits Docker.",
        ))
    }
}

fn can_auto_install_docker() -> bool {
    #[cfg(target_os = "windows")]
    {
        true
    }
    #[cfg(target_os = "linux")]
    {
        !is_wsl_linux() && linux_binary_exists("pkexec") && linux_binary_exists("apt-get")
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        false
    }
}

#[cfg(target_os = "linux")]
fn wsl_docker_desktop_exe() -> Option<PathBuf> {
    if !is_wsl_linux() {
        return None;
    }
    let candidate = PathBuf::from("/mnt/c/Program Files/Docker/Docker/Docker Desktop.exe");
    if candidate.is_file() {
        return Some(candidate);
    }
    if let Ok(entries) = std::fs::read_dir("/mnt/c/Users") {
        for entry in entries.flatten() {
            let local_candidate = entry
                .path()
                .join("AppData")
                .join("Local")
                .join("Docker")
                .join("Docker")
                .join("Docker Desktop.exe");
            if local_candidate.is_file() {
                return Some(local_candidate);
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn find_macos_docker_app() -> Option<&'static str> {
    if Path::new("/Applications/Docker.app").exists()
        || dirs::home_dir().is_some_and(|h| h.join("Applications/Docker.app").exists())
    {
        return Some("Docker");
    }
    if Path::new("/Applications/OrbStack.app").exists() {
        return Some("OrbStack");
    }
    if Path::new("/Applications/Rancher Desktop.app").exists() {
        return Some("Rancher Desktop");
    }
    None
}

fn can_launch_docker_desktop(docker_bin: Option<&Path>) -> bool {
    #[cfg(target_os = "macos")]
    {
        find_macos_docker_app().is_some() || docker_bin.is_some()
    }
    #[cfg(target_os = "windows")]
    {
        find_windows_docker_desktop_exe(docker_bin).is_some()
            || find_windows_docker_shortcut().is_some()
            || docker_bin.is_some()
    }
    #[cfg(target_os = "linux")]
    {
        if is_wsl_linux() {
            wsl_docker_desktop_exe().is_some() || docker_bin.is_some()
        } else {
            linux_binary_exists("pkexec") && linux_binary_exists("systemctl")
        }
    }
}

/// Attempt to start Docker Desktop (Windows/macOS/WSL2) or the systemd Docker service (Linux via pkexec).
pub async fn launch_docker_desktop(custom_docker_path: Option<&str>) -> Result<(), AppError> {
    let docker_bin = locate_docker_binary(custom_docker_path);

    #[cfg(target_os = "macos")]
    {
        let app_name = find_macos_docker_app().unwrap_or("Docker");
        if let Ok(status) = Command::new("open").args(["-a", app_name]).status().await {
            if status.success() {
                return Ok(());
            }
        }
        if let Some(bin) = docker_bin {
            if let Ok(Ok(status)) = tokio::time::timeout(
                std::time::Duration::from_secs(15),
                Command::new(bin)
                    .args(["desktop", "start"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status(),
            )
            .await
            {
                if status.success() {
                    return Ok(());
                }
            }
        }
        return Err(AppError::docker_stopped(Some(
            "Impossible de lancer Docker Desktop automatiquement sur macOS. Ouvrez Docker depuis le dossier Applications.".to_string(),
        )));
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(exe) = find_windows_docker_desktop_exe(docker_bin.as_deref()) {
            let mut cmd = Command::new(&exe);
            configure_command(&mut cmd);
            cmd.spawn()
                .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;
            return Ok(());
        }

        if let Some(shortcut) = find_windows_docker_shortcut() {
            let mut cmd = Command::new("cmd.exe");
            configure_command(&mut cmd);
            let launched = cmd
                .args(["/C", "start", ""])
                .arg(&shortcut)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if launched.is_ok() {
                return Ok(());
            }
        }

        if let Some(bin) = docker_bin {
            let mut desktop_start = Command::new(&bin);
            configure_command(&mut desktop_start);
            if let Ok(Ok(status)) = tokio::time::timeout(
                std::time::Duration::from_secs(15),
                desktop_start
                    .args(["desktop", "start"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status(),
            )
            .await
            {
                if status.success() {
                    return Ok(());
                }
            }
        }

        let mut shell_start = Command::new("cmd.exe");
        configure_command(&mut shell_start);
        if let Ok(status) = shell_start
            .args(["/C", "start", "", "Docker Desktop"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
        {
            if status.success() {
                return Ok(());
            }
        }

        return Err(AppError::docker_stopped(Some(
            "Impossible de localiser ou démarrer Docker Desktop automatiquement. Ouvrez Docker Desktop depuis le menu Démarrer ou utilisez le Guide d'installation Docker."
                .to_string(),
        )));
    }
    #[cfg(target_os = "linux")]
    {
        if is_wsl_linux() {
            if let Some(exe) = wsl_docker_desktop_exe() {
                Command::new(exe)
                    .spawn()
                    .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;
                return Ok(());
            }
            if let Some(bin) = docker_bin {
                if let Ok(Ok(status)) = tokio::time::timeout(
                    std::time::Duration::from_secs(15),
                    Command::new(bin)
                        .args(["desktop", "start"])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status(),
                )
                .await
                {
                    if status.success() {
                        return Ok(());
                    }
                }
            }
            return Err(AppError::docker_stopped(Some(
                "Docker Desktop.exe introuvable côté Windows. Ouvrez Docker Desktop depuis le menu Démarrer de Windows.".to_string(),
            )));
        }
        let _ = docker_bin;
        if linux_binary_exists("pkexec") && linux_binary_exists("systemctl") {
            let out = Command::new("pkexec")
                .args(["systemctl", "enable", "--now", "docker"])
                .output()
                .await
                .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;
            if out.status.success() {
                return Ok(());
            }
            let detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(AppError::docker_stopped(Some(if detail.is_empty() {
                "Autorisation annulée ou échec du démarrage du service Docker.".to_string()
            } else {
                detail
            })));
        }
        Err(AppError::docker_stopped(Some(
            "Sur Linux, démarrez le service Docker avec : sudo systemctl enable --now docker"
                .to_string(),
        )))
    }
}

/// Gracefully stop the Ianseo Compose stack (giving `web_prep.sh` up to 35s to finish its final
/// competition backup) and gently ask Docker Desktop to stop ONLY if `compose stop` succeeded
/// cleanly and no unrelated containers remain. Never force-kills Docker/MySQL processes.
pub async fn shutdown_managed_docker_on_exit(
    custom_docker_path: Option<&str>,
    workspace_dir: Option<&Path>,
) {
    let Some(docker_bin) = locate_docker_binary(custom_docker_path) else {
        return;
    };

    let mut stack_stopped_cleanly = true;
    if let Some(ws) = workspace_dir {
        if ws.join("docker-compose.yml").is_file() {
            let mut stop_cmd = Command::new(&docker_bin);
            configure_command(&mut stop_cmd);
            stack_stopped_cleanly = tokio::time::timeout(
                std::time::Duration::from_secs(35),
                stop_cmd
                    .current_dir(ws)
                    .args(["compose", "stop"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status(),
            )
            .await
            .ok()
            .and_then(Result::ok)
            .map(|s| s.success())
            .unwrap_or(false);
        }
    }

    if !stack_stopped_cleanly {
        return;
    }

    // Never close Docker Desktop if another non-Ianseo container is still running!
    let mut ps_cmd = Command::new(&docker_bin);
    configure_command(&mut ps_cmd);
    let remaining = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        ps_cmd.args(["ps", "-q"]).output(),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .filter(|o| o.status.success())
    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    .unwrap_or_default();

    if !remaining.is_empty() {
        return;
    }

    #[cfg(target_os = "windows")]
    {
        // Graceful stop only — never `taskkill /F` Docker Desktop backend / InnoDB.
        let mut desktop_stop = Command::new(&docker_bin);
        configure_command(&mut desktop_stop);
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            desktop_stop
                .args(["desktop", "stop"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status(),
        )
        .await;
    }

    #[cfg(target_os = "macos")]
    {
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            Command::new("osascript")
                .args(["-e", "quit app \"Docker\""])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status(),
        )
        .await;
    }

    #[cfg(target_os = "linux")]
    {
        if wsl_docker_desktop_exe().is_some() {
            let mut desktop_stop = Command::new(&docker_bin);
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(10),
                desktop_stop
                    .args(["desktop", "stop"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status(),
            )
            .await;
        }
    }
}

#[cfg(target_os = "windows")]
fn windows_docker_installer_url() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "https://desktop.docker.com/win/main/arm64/Docker%20Desktop%20Installer.exe"
    } else {
        "https://desktop.docker.com/win/main/amd64/Docker%20Desktop%20Installer.exe"
    }
}

#[cfg(target_os = "windows")]
async fn verify_windows_docker_signature(installer_path: &Path) -> Result<(), AppError> {
    let mut ps = Command::new("powershell");
    configure_command(&mut ps);
    let out = ps
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$sig = Get-AuthenticodeSignature -LiteralPath $env:IANSEO_INSTALLER_PATH; \
             if ($sig.Status -eq 'Valid' -and $sig.SignerCertificate.Subject -like '*Docker Inc*') { exit 0 } else { Write-Error ($sig.Status.ToString() + ': ' + $sig.SignerCertificate.Subject); exit 1 }",
        ])
        .env("IANSEO_INSTALLER_PATH", installer_path)
        .output()
        .await
        .map_err(|e| {
            AppError::workspace(format!(
                "Impossible de vérifier la signature Authenticode de Docker Desktop : {e}"
            ))
        })?;
    if !out.status.success() {
        let err_detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(AppError::workspace(format!(
            "La signature numérique officielle (Docker Inc.) de l'installeur téléchargé n'est pas valide ({err_detail}). Installation annulée par sécurité."
        )));
    }
    Ok(())
}

/// Download, verify, install, and start Docker with user-approved elevation (Windows UAC or Linux pkexec).
pub async fn install_and_start_docker<F>(
    custom_docker_path: Option<&str>,
    mut on_progress: F,
) -> Result<DockerInstallOutcome, AppError>
where
    F: FnMut(ProgressEvent),
{
    #[cfg(target_os = "windows")]
    {
        use tokio::io::AsyncWriteExt;

        on_progress(ProgressEvent {
            operation: "docker-install".to_string(),
            step_index: 1,
            total_steps: 4,
            percent: 5,
            label: "Connexion au serveur officiel Docker…".to_string(),
            detail_line: None,
        });

        let client = reqwest::Client::builder()
            .user_agent("IanseoDockerDesktop")
            .build()
            .map_err(|e| AppError::workspace(format!("Erreur réseau : {e}")))?;

        let mut resp = client
            .get(windows_docker_installer_url())
            .send()
            .await
            .map_err(|e| {
                AppError::workspace(format!(
                    "Impossible de télécharger Docker Desktop depuis desktop.docker.com : {e}"
                ))
            })?;

        if !resp.status().is_success() {
            return Err(AppError::workspace(format!(
                "Le serveur Docker a répondu avec le code HTTP {}.",
                resp.status()
            )));
        }

        let total_bytes = resp.content_length();
        let rand_suffix: u32 = rand::random();
        let temp_dir = env::temp_dir().join(format!(
            "ianseo-docker-install-{}-{rand_suffix:08x}",
            std::process::id()
        ));
        tokio::fs::create_dir_all(&temp_dir).await.map_err(|e| {
            AppError::workspace(format!("Impossible de créer le dossier temporaire : {e}"))
        })?;
        let installer_path = temp_dir.join("DockerDesktopInstaller.exe");
        let mut file = tokio::fs::File::create(&installer_path)
            .await
            .map_err(|e| {
                let _ = std::fs::remove_dir_all(&temp_dir);
                AppError::workspace(format!("Impossible de créer le fichier temporaire : {e}"))
            })?;

        let mut downloaded: u64 = 0;
        let mut last_pct: u8 = 5;
        while let Some(chunk) = resp.chunk().await.map_err(|e| {
            let _ = std::fs::remove_dir_all(&temp_dir);
            AppError::workspace(format!("Téléchargement de Docker Desktop interrompu : {e}"))
        })? {
            file.write_all(&chunk).await.map_err(|e| {
                let _ = std::fs::remove_dir_all(&temp_dir);
                AppError::workspace(format!("Impossible d'écrire l'installeur Docker : {e}"))
            })?;
            downloaded = downloaded.saturating_add(chunk.len() as u64);
            let pct = total_bytes
                .filter(|&t| t > 0)
                .map(|t| 5 + ((downloaded as f64 / t as f64) * 50.0).min(50.0) as u8)
                .unwrap_or(30);
            if pct != last_pct {
                last_pct = pct;
                let mb = downloaded as f64 / (1024.0 * 1024.0);
                on_progress(ProgressEvent {
                    operation: "docker-install".to_string(),
                    step_index: 1,
                    total_steps: 4,
                    percent: pct,
                    label: format!("Téléchargement de Docker Desktop… ({mb:.0} Mo)"),
                    detail_line: None,
                });
            }
        }
        file.flush().await.ok();
        drop(file);

        on_progress(ProgressEvent {
            operation: "docker-install".to_string(),
            step_index: 2,
            total_steps: 4,
            percent: 58,
            label: "Vérification de la signature numérique Docker Inc.…".to_string(),
            detail_line: None,
        });

        if let Err(err) = verify_windows_docker_signature(&installer_path).await {
            let _ = std::fs::remove_dir_all(&temp_dir);
            return Err(err);
        }

        on_progress(ProgressEvent {
            operation: "docker-install".to_string(),
            step_index: 2,
            total_steps: 4,
            percent: 62,
            label: "Installation de Docker Desktop (validez la fenêtre Windows si demandée)…"
                .to_string(),
            detail_line: None,
        });

        let mut install_cmd = Command::new(&installer_path);
        configure_command(&mut install_cmd);
        let install_out = install_cmd
            .args(["install", "--accept-license"])
            .output()
            .await;

        let _ = std::fs::remove_dir_all(&temp_dir);

        let install_out = install_out.map_err(|e| {
            AppError::workspace(format!("Impossible de lancer l'installeur Docker : {e}"))
        })?;
        if !install_out.status.success() {
            let detail = format!(
                "{}\n{}",
                String::from_utf8_lossy(&install_out.stdout),
                String::from_utf8_lossy(&install_out.stderr)
            );
            return Err(AppError::workspace(format!(
                "L'installation de Docker Desktop a été annulée ou a échoué. {}",
                detail.trim()
            )));
        }

        on_progress(ProgressEvent {
            operation: "docker-install".to_string(),
            step_index: 3,
            total_steps: 4,
            percent: 80,
            label: "Démarrage de Docker Desktop…".to_string(),
            detail_line: None,
        });

        let _ = launch_docker_desktop(custom_docker_path).await;

        for attempt in 0..22u8 {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            let diag = check_docker(custom_docker_path).await;
            if diag.docker_found && diag.daemon_running && diag.compose_v2_available {
                on_progress(ProgressEvent {
                    operation: "docker-install".to_string(),
                    step_index: 4,
                    total_steps: 4,
                    percent: 100,
                    label: "Docker Desktop est installé et prêt !".to_string(),
                    detail_line: None,
                });
                return Ok(DockerInstallOutcome {
                    diagnostics: diag,
                    reboot_recommended: false,
                    message: "Docker Desktop a été installé et démarré avec succès.".to_string(),
                });
            }
            on_progress(ProgressEvent {
                operation: "docker-install".to_string(),
                step_index: 4,
                total_steps: 4,
                percent: (82 + (attempt / 2)).min(96),
                label: "Attente du démarrage du moteur Docker Desktop…".to_string(),
                detail_line: None,
            });
        }

        let diag = check_docker(custom_docker_path).await;
        Ok(DockerInstallOutcome {
            diagnostics: diag,
            reboot_recommended: true,
            message: "Docker Desktop est installé ! Redémarrez votre ordinateur une fois (nécessaire sous Windows pour activer WSL 2 et vos droits Docker), puis relancez Ianseo Docker.".to_string(),
        })
    }

    #[cfg(target_os = "linux")]
    {
        if is_wsl_linux() {
            return Err(AppError::validation(
                "Sous Windows Subsystem for Linux (WSL), installez Docker Desktop côté Windows et activez l'intégration WSL dans ses réglages.",
            ));
        }
        if !linux_binary_exists("pkexec") || !linux_binary_exists("apt-get") {
            return Err(AppError::validation(
                "L'installation automatique en un clic nécessite Ubuntu ou Debian avec Polkit (pkexec). Installez Docker via le gestionnaire de paquets de votre distribution.",
            ));
        }

        let username = resolve_linux_current_username().await?;

        on_progress(ProgressEvent {
            operation: "docker-install".to_string(),
            step_index: 1,
            total_steps: 4,
            percent: 15,
            label: "Demande d'autorisation système (mot de passe administrateur)…".to_string(),
            detail_line: None,
        });

        let install_script = r#"set -e
export DEBIAN_FRONTEND=noninteractive
apt-get update
if apt-cache show docker-compose-v2 >/dev/null 2>&1; then
  apt-get install -y docker.io docker-compose-v2 acl
else
  apt-get install -y docker.io docker-compose-plugin acl
fi
systemctl enable --now docker
usermod -aG docker "$1"
if command -v setfacl >/dev/null 2>&1 && [ -S /var/run/docker.sock ]; then
  setfacl -m "u:$1:rw" /var/run/docker.sock || true
fi
"#;

        on_progress(ProgressEvent {
            operation: "docker-install".to_string(),
            step_index: 2,
            total_steps: 4,
            percent: 45,
            label: "Installation de Docker Engine et Docker Compose v2…".to_string(),
            detail_line: None,
        });

        let out = Command::new("pkexec")
            .args(["sh", "-c", install_script, "_", &username])
            .output()
            .await
            .map_err(|e| AppError::workspace(format!("Impossible de lancer pkexec : {e}")))?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = if out.status.code() == Some(126) || out.status.code() == Some(127) {
                "Installation annulée : l'autorisation administrateur a été refusée.".to_string()
            } else if stderr.is_empty() {
                "Échec de l'installation automatique de Docker sur Linux.".to_string()
            } else {
                format!("Échec de l'installation de Docker : {stderr}")
            };
            return Err(AppError::workspace(msg));
        }

        on_progress(ProgressEvent {
            operation: "docker-install".to_string(),
            step_index: 3,
            total_steps: 4,
            percent: 85,
            label: "Vérification du démarrage de Docker…".to_string(),
            detail_line: None,
        });

        for _ in 0..8 {
            let diag = check_docker(custom_docker_path).await;
            if diag.docker_found && diag.daemon_running && diag.compose_v2_available {
                on_progress(ProgressEvent {
                    operation: "docker-install".to_string(),
                    step_index: 4,
                    total_steps: 4,
                    percent: 100,
                    label: "Docker est installé et prêt !".to_string(),
                    detail_line: None,
                });
                return Ok(DockerInstallOutcome {
                    diagnostics: diag,
                    reboot_recommended: false,
                    message: "Docker Engine et Docker Compose v2 ont été installés et démarrés avec succès.".to_string(),
                });
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }

        let diag = check_docker(custom_docker_path).await;
        Ok(DockerInstallOutcome {
            diagnostics: diag,
            reboot_recommended: true,
            message: "Docker est installé ! Fermez puis rouvrez votre session Ubuntu/Debian pour activer définitivement les droits du groupe docker.".to_string(),
        })
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (custom_docker_path, &mut on_progress);
        Err(AppError::validation(
            "L'installation automatique de Docker n'est pas encore disponible sur ce système. Téléchargez Docker Desktop depuis docker.com.",
        ))
    }
}

/// Grant Docker socket access and ensure the Docker service is running on Linux via pkexec.
pub async fn fix_linux_docker_permissions(
    custom_docker_path: Option<&str>,
) -> Result<DockerInstallOutcome, AppError> {
    #[cfg(target_os = "linux")]
    {
        if is_wsl_linux() || !linux_binary_exists("pkexec") {
            return Err(AppError::validation(
                "Exécutez dans un terminal : sudo usermod -aG docker $USER puis reconnectez votre session.",
            ));
        }
        let username = resolve_linux_current_username().await?;

        let script = r#"set -e
systemctl enable --now docker
usermod -aG docker "$1"
if command -v setfacl >/dev/null 2>&1 && [ -S /var/run/docker.sock ]; then
  setfacl -m "u:$1:rw" /var/run/docker.sock || true
fi
"#;
        let out = Command::new("pkexec")
            .args(["sh", "-c", script, "_", &username])
            .output()
            .await
            .map_err(|e| AppError::workspace(format!("Impossible de lancer pkexec : {e}")))?;

        if !out.status.success() {
            return Err(AppError::workspace(
                "Impossible d'appliquer les droits Docker (autorisation annulée ou échec système).",
            ));
        }

        let diag = check_docker(custom_docker_path).await;
        let ready = diag.docker_found && diag.daemon_running && diag.compose_v2_available;
        Ok(DockerInstallOutcome {
            diagnostics: diag,
            reboot_recommended: !ready,
            message: if ready {
                "Les droits Docker ont été appliqués et le moteur est actif !".to_string()
            } else {
                "Votre compte a été ajouté au groupe docker. Fermez puis rouvrez votre session pour activer l'accès.".to_string()
            },
        })
    }

    #[cfg(not(target_os = "linux"))]
    {
        let diag = check_docker(custom_docker_path).await;
        Ok(DockerInstallOutcome {
            diagnostics: diag,
            reboot_recommended: false,
            message: "Cette opération concerne uniquement Linux.".to_string(),
        })
    }
}

/// Locate the Windows NSIS uninstaller (`uninstall.exe`) next to the running binary if present.
pub fn find_windows_app_uninstaller() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("uninstall.exe")))
            .filter(|candidate| candidate.is_file())
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Report platform capabilities for the in-app uninstall screen.
pub fn detect_uninstall_capabilities() -> UninstallCapabilities {
    #[cfg(target_os = "linux")]
    let is_wsl = is_wsl_linux();
    #[cfg(not(target_os = "linux"))]
    let is_wsl = false;

    UninstallCapabilities {
        os: current_os_name().to_string(),
        can_auto_uninstall_docker: can_auto_install_docker(),
        has_windows_uninstaller: find_windows_app_uninstaller().is_some(),
        is_wsl,
    }
}

/// Uninstall Docker and its dependencies with user-approved elevation (Windows UAC or Linux pkexec).
/// Never touches the user's workspace folder or `backups/` directory.
/// Returns non-fatal informational warnings if any optional cleanup step was skipped.
pub async fn uninstall_docker_and_dependencies<F>(
    workspace_dir: Option<&Path>,
    windows_script_path: Option<&Path>,
    mut on_progress: F,
) -> Result<Vec<String>, AppError>
where
    F: FnMut(ProgressEvent),
{
    #[cfg(target_os = "windows")]
    {
        const EMBEDDED_UNINSTALL_PS1: &str =
            include_str!("../../resources/scripts/uninstall-docker.ps1");

        let mut warnings = Vec::new();
        let mut temp_dir_to_clean: Option<PathBuf> = None;

        let script_path = match windows_script_path.filter(|p| p.is_file()) {
            Some(existing) => existing.to_path_buf(),
            None => {
                let rand_suffix: u32 = rand::random();
                let temp_dir = env::temp_dir().join(format!(
                    "ianseo-docker-uninstall-{}-{rand_suffix:08x}",
                    std::process::id()
                ));
                tokio::fs::create_dir_all(&temp_dir).await.map_err(|e| {
                    AppError::workspace(format!("Impossible de créer le dossier temporaire : {e}"))
                })?;
                let script = temp_dir.join("uninstall-docker.ps1");
                tokio::fs::write(&script, EMBEDDED_UNINSTALL_PS1)
                    .await
                    .map_err(|e| {
                        let _ = std::fs::remove_dir_all(&temp_dir);
                        AppError::workspace(format!(
                            "Impossible d'écrire le script de désinstallation : {e}"
                        ))
                    })?;
                temp_dir_to_clean = Some(temp_dir);
                script
            }
        };

        on_progress(ProgressEvent {
            operation: "uninstall".to_string(),
            step_index: 3,
            total_steps: 4,
            percent: 60,
            label: "Désinstallation de Docker Desktop et nettoyage des dépendances (validez la fenêtre Windows si demandée)…"
                .to_string(),
            detail_line: None,
        });

        let mut cmd = Command::new("powershell.exe");
        configure_command(&mut cmd);
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .args(["-SkipComposeDown", "-OutputUtf8"]);

        if let Some(ws) = workspace_dir {
            cmd.arg("-WorkspacePath").arg(ws);
        }

        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => {
                if let Some(dir) = temp_dir_to_clean {
                    let _ = std::fs::remove_dir_all(dir);
                }
                return Err(AppError::workspace(format!(
                    "Impossible de lancer PowerShell pour désinstaller Docker Desktop : {e}"
                )));
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let stderr_handle = tokio::spawn(async move {
            let mut lines = Vec::new();
            if let Some(err_stream) = stderr {
                let mut reader = BufReader::new(err_stream).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        lines.push(trimmed.to_string());
                    }
                }
            }
            lines.join("\n")
        });

        let mut pct: u8 = 65;
        if let Some(out_stream) = stdout {
            let mut reader = BufReader::new(out_stream).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                pct = (pct + 4).min(92);
                on_progress(ProgressEvent {
                    operation: "uninstall".to_string(),
                    step_index: 3,
                    total_steps: 4,
                    percent: pct,
                    label: "Suppression de Docker Desktop et des dépendances…".to_string(),
                    detail_line: Some(trimmed.to_string()),
                });
            }
        }

        let status = child.wait().await;
        let stderr_text = stderr_handle.await.unwrap_or_default();

        if let Some(dir) = temp_dir_to_clean {
            let _ = std::fs::remove_dir_all(dir);
        }

        let status = status.map_err(|e| {
            AppError::workspace(format!(
                "Erreur lors de l'attente du script de désinstallation Docker : {e}"
            ))
        })?;

        if !status.success() {
            let code = status.code().unwrap_or(-1);
            if code == 1223 || code == 1602 {
                return Err(AppError::validation(
                    "Désinstallation de Docker Desktop annulée : la confirmation administrateur Windows a été refusée.",
                ));
            }
            let detail = if stderr_text.is_empty() {
                format!("Code de sortie {code}.")
            } else {
                stderr_text
            };
            warnings.push(format!(
                "Le désinstalleur Docker Desktop s'est terminé avec un avertissement ({detail})."
            ));
        }

        on_progress(ProgressEvent {
            operation: "uninstall".to_string(),
            step_index: 4,
            total_steps: 4,
            percent: 100,
            label: "Docker Desktop et ses dépendances ont été supprimés.".to_string(),
            detail_line: None,
        });

        Ok(warnings)
    }

    #[cfg(target_os = "linux")]
    {
        let _ = (workspace_dir, windows_script_path);
        if is_wsl_linux() {
            return Err(AppError::validation(
                "Sous Windows Subsystem for Linux (WSL), Docker Desktop est installé côté Windows. Désinstallez-le depuis Windows (Paramètres → Applications) ou via le désinstalleur Windows d'Ianseo Docker.",
            ));
        }
        if !linux_binary_exists("pkexec") || !linux_binary_exists("apt-get") {
            return Err(AppError::validation(
                "La désinstallation automatique de Docker nécessite Ubuntu ou Debian avec Polkit (pkexec). Supprimez les paquets Docker via le gestionnaire de paquets de votre distribution.",
            ));
        }

        let username = resolve_linux_current_username().await?;

        on_progress(ProgressEvent {
            operation: "uninstall".to_string(),
            step_index: 3,
            total_steps: 4,
            percent: 55,
            label: "Demande d'autorisation système (mot de passe administrateur)…".to_string(),
            detail_line: None,
        });

        let uninstall_script = r#"set -e
export DEBIAN_FRONTEND=noninteractive
systemctl stop docker.socket docker.service containerd.service 2>/dev/null || true
systemctl disable docker.socket docker.service containerd.service 2>/dev/null || true
PKGS=""
for p in docker.io docker-compose-v2 docker-compose-plugin docker-ce docker-ce-cli containerd containerd.io docker-buildx-plugin docker-buildx docker-doc docker-ce-rootless-extras runc; do
  if dpkg-query -W -f='${Status}\n' "$p" 2>/dev/null | grep -q "install ok installed"; then
    PKGS="$PKGS $p"
  fi
done
if [ -n "$PKGS" ]; then
  apt-get purge -y $PKGS
fi
apt-get autoremove --purge -y
rm -rf /var/lib/docker /var/lib/containerd /etc/docker /var/run/docker.sock
if getent group docker >/dev/null 2>&1; then
  gpasswd -d "$1" docker 2>/dev/null || true
fi
"#;

        on_progress(ProgressEvent {
            operation: "uninstall".to_string(),
            step_index: 3,
            total_steps: 4,
            percent: 70,
            label: "Suppression des paquets Docker, dépendances et données /var/lib/docker…"
                .to_string(),
            detail_line: None,
        });

        let out = Command::new("pkexec")
            .args(["sh", "-c", uninstall_script, "_", &username])
            .output()
            .await
            .map_err(|e| AppError::workspace(format!("Impossible de lancer pkexec : {e}")))?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = if out.status.code() == Some(126) || out.status.code() == Some(127) {
                "Désinstallation de Docker annulée : l'autorisation administrateur a été refusée."
                    .to_string()
            } else if stderr.is_empty() {
                "Échec de la désinstallation automatique de Docker sur Linux.".to_string()
            } else {
                format!("Échec de la désinstallation de Docker : {stderr}")
            };
            return Err(AppError::workspace(msg));
        }

        if let Some(home) = dirs::home_dir() {
            let user_docker_dir = home.join(".docker");
            if user_docker_dir.exists() {
                let _ = std::fs::remove_dir_all(user_docker_dir);
            }
        }

        on_progress(ProgressEvent {
            operation: "uninstall".to_string(),
            step_index: 4,
            total_steps: 4,
            percent: 100,
            label: "Docker Engine et ses dépendances ont été supprimés.".to_string(),
            detail_line: None,
        });

        Ok(Vec::new())
    }

    #[cfg(target_os = "macos")]
    {
        let _ = (workspace_dir, windows_script_path);
        on_progress(ProgressEvent {
            operation: "uninstall".to_string(),
            step_index: 3,
            total_steps: 4,
            percent: 75,
            label: "Fermeture de Docker Desktop et nettoyage du dossier ~/.docker…".to_string(),
            detail_line: None,
        });
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            Command::new("osascript")
                .args(["-e", "quit app \"Docker\""])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status(),
        )
        .await;
        if let Some(home) = dirs::home_dir() {
            let user_docker_dir = home.join(".docker");
            if user_docker_dir.exists() {
                let _ = std::fs::remove_dir_all(user_docker_dir);
            }
        }
        on_progress(ProgressEvent {
            operation: "uninstall".to_string(),
            step_index: 4,
            total_steps: 4,
            percent: 100,
            label: "Nettoyage terminé.".to_string(),
            detail_line: None,
        });
        Ok(vec![
            "Sur macOS, déplacez /Applications/Docker.app vers la Corbeille pour supprimer totalement Docker Desktop.".to_string(),
        ])
    }
}

/// Verify that `https://ianseo.net/Release/Ianseo_<version>.zip` actually exists and is reachable
/// BEFORE destroying `web_volume` during a targeted version reinstall.
pub async fn check_ianseo_release_reachable(
    docker_bin: &Path,
    workspace_dir: &Path,
    version: &str,
    web_running: bool,
) -> Result<(), AppError> {
    let url = format!("https://ianseo.net/Release/Ianseo_{version}.zip");

    // Prefer checking via the running `web` container (always has `curl`), else fall back to host `curl`.
    let out = if web_running {
        let mut cmd = Command::new(docker_bin);
        configure_command(&mut cmd);
        cmd.current_dir(workspace_dir)
            .args([
                "compose",
                "exec",
                "-T",
                "web",
                "curl",
                "-fsIL",
                "--connect-timeout",
                "10",
                "--max-time",
                "20",
                &url,
            ])
            .output()
            .await
    } else {
        let mut cmd = Command::new("curl");
        configure_command(&mut cmd);
        cmd.args([
            "-fsIL",
            "--connect-timeout",
            "10",
            "--max-time",
            "20",
            &url,
        ])
        .output()
        .await
    };

    match out {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => {
            let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
            Err(AppError::validation(format!(
                "L'archive officielle Ianseo_{version}.zip est introuvable ou injoignable sur ianseo.net. Vos fichiers actuels n'ont pas été modifiés. ({stderr})"
            )))
        }
        Err(_) => {
            // Host curl unavailable while web stopped — refuse blindly wiping web_volume offline
            Err(AppError::validation(format!(
                "Impossible de vérifier la disponibilité de Ianseo_{version}.zip sur ianseo.net. Démarrez Ianseo ou vérifiez votre connexion Internet avant de réinstaller."
            )))
        }
    }
}

/// Static Docker CLI metadata cached across dashboard polls so polling only runs `docker info`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedDockerStatic {
    pub docker_path: String,
    pub docker_version: Option<String>,
    pub compose_v2_available: bool,
    pub compose_version: Option<String>,
}

/// Inspect Docker CLI, daemon availability, and Docker Compose v2 plugin status, reusing cached
/// CLI/Compose versions when the binary path has not changed.
pub async fn check_docker_with_cache(
    custom_path: Option<&str>,
    cached: Option<&CachedDockerStatic>,
) -> (DockerDiagnostics, Option<CachedDockerStatic>) {
    let os = current_os_name().to_string();
    let docker_bin = locate_docker_binary(custom_path);
    let can_launch = can_launch_docker_desktop(docker_bin.as_deref());
    let can_auto_install = can_auto_install_docker();

    let Some(docker_bin) = docker_bin else {
        return (
            DockerDiagnostics {
                docker_found: false,
                docker_path: None,
                daemon_running: false,
                docker_version: None,
                compose_v2_available: false,
                compose_version: None,
                os,
                can_launch_desktop: can_launch,
                can_auto_install,
                error: Some(AppError::docker_missing()),
            },
            None,
        );
    };

    let docker_path_str = docker_bin.display().to_string();
    let cache_hit = cached.filter(|c| c.docker_path == docker_path_str && c.compose_v2_available);

    let (docker_version, compose_v2_available, compose_version, compose_err, next_cache) =
        if let Some(hit) = cache_hit {
            (
                hit.docker_version.clone(),
                hit.compose_v2_available,
                hit.compose_version.clone(),
                None,
                None,
            )
        } else {
            let mut ver_cmd = Command::new(&docker_bin);
            configure_command(&mut ver_cmd);
            let mut compose_cmd = Command::new(&docker_bin);
            configure_command(&mut compose_cmd);

            let (ver_out, compose_out) = tokio::join!(
                ver_cmd.args(["--version"]).output(),
                compose_cmd.args(["compose", "version", "--short"]).output()
            );

            let docker_version = ver_out
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|s| !s.is_empty());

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

            let entry = CachedDockerStatic {
                docker_path: docker_path_str.clone(),
                docker_version: docker_version.clone(),
                compose_v2_available,
                compose_version: compose_version.clone(),
            };
            (
                docker_version,
                compose_v2_available,
                compose_version,
                compose_err,
                Some(entry),
            )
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

    (
        DockerDiagnostics {
            docker_found: true,
            docker_path: Some(docker_path_str),
            daemon_running,
            docker_version,
            compose_v2_available,
            compose_version,
            os,
            can_launch_desktop: can_launch,
            can_auto_install,
            error,
        },
        next_cache,
    )
}

/// Inspect Docker CLI, daemon availability, and Docker Compose v2 plugin status.
pub async fn check_docker(custom_path: Option<&str>) -> DockerDiagnostics {
    check_docker_with_cache(custom_path, None).await.0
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
        "/var/www/html/ianseo/Modules/Custom/.installed_modules_dirs".to_string(),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IanseoBackupOutcome {
    pub output: String,
    pub lock_busy: bool,
}

/// Run `docker compose exec -T web ianseo-backup <args...>` handling `flock` lock timeouts
/// gracefully so periodic background backups never surface as fatal errors.
pub async fn run_ianseo_backup_cmd(
    docker_bin: &Path,
    workspace_dir: &Path,
    subcommand_args: &[&str],
    secrets: &[String],
) -> Result<IanseoBackupOutcome, AppError> {
    let mut cmd_args = Vec::with_capacity(1 + subcommand_args.len());
    cmd_args.push("ianseo-backup");
    cmd_args.extend_from_slice(subcommand_args);

    let mut cmd = Command::new(docker_bin);
    configure_command(&mut cmd);
    cmd.kill_on_drop(true);
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(120),
        cmd.current_dir(workspace_dir)
            .args(["compose", "exec", "-T", "web"])
            .args(&cmd_args)
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| {
        AppError::workspace(
            "La commande de sauvegarde/restauration dans Ianseo n'a pas répondu dans le délai imparti (2 min). Vérifiez l'état du serveur ou réessayez.",
        )
    })?
    .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;

    let stdout = redact_secrets(&String::from_utf8_lossy(&output.stdout), secrets);
    let stderr = redact_secrets(&String::from_utf8_lossy(&output.stderr), secrets);
    let combined = format!("{stdout}\n{stderr}");
    let lower = combined.to_ascii_lowercase();

    if lower.contains("another backup/import process is still running")
        || lower.contains("lock timeout")
    {
        return Ok(IanseoBackupOutcome {
            output: combined,
            lock_busy: true,
        });
    }

    if !output.status.success() {
        return Err(classify_docker_error(&combined, None, None, secrets));
    }

    Ok(IanseoBackupOutcome {
        output: stdout,
        lock_busy: false,
    })
}

pub struct SqlDumpOptions<'a> {
    pub docker_bin: &'a Path,
    pub workspace_dir: &'a Path,
    pub mysql_root_password: &'a str,
    pub mysql_database: &'a str,
    pub target_path: &'a Path,
    pub secrets: &'a [String],
}

/// Stream a full MySQL dump (`--single-transaction --routines --triggers`) atomically into
/// `target_path` without exposing credentials in CLI arguments.
pub async fn run_mysqldump_to_file(opts: SqlDumpOptions<'_>) -> Result<u64, AppError> {
    use tokio::io::AsyncWriteExt;

    if let Some(parent) = opts.target_path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|e| {
            AppError::workspace(format!("Impossible de créer le dossier de destination : {e}"))
        })?;
    }

    let tmp_path = opts.target_path.with_extension(format!("sql.tmp.{}", std::process::id()));

    let mut cmd = Command::new(opts.docker_bin);
    configure_command(&mut cmd);
    cmd.current_dir(opts.workspace_dir)
        .env("MYSQL_PWD", opts.mysql_root_password)
        .args([
            "compose",
            "exec",
            "-T",
            "-e",
            "MYSQL_PWD",
            "db",
            "mysqldump",
            "-u",
            "root",
            "--single-transaction",
            "--routines",
            "--triggers",
            opts.mysql_database,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::workspace("Flux de sortie mysqldump indisponible."))?;
    let mut stderr = child.stderr.take();

    let mut file = tokio::fs::File::create(&tmp_path).await.map_err(|e| {
        AppError::workspace(format!("Impossible de créer le fichier SQL temporaire : {e}"))
    })?;

    let stderr_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(ref mut err) = stderr {
            let _ = tokio::io::AsyncReadExt::read_to_end(err, &mut buf).await;
        }
        String::from_utf8_lossy(&buf).to_string()
    });

    let bytes_copied = tokio::io::copy(&mut stdout, &mut file)
        .await
        .map_err(|e| AppError::workspace(format!("Erreur lors de l'écriture du dump SQL : {e}")))?;
    let _ = file.flush().await;
    drop(file);

    let status = child
        .wait()
        .await
        .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;
    let stderr_text = stderr_task.await.unwrap_or_default();

    if !status.success() || bytes_copied == 0 {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        let msg = if stderr_text.trim().is_empty() {
            "La sauvegarde SQL complète a échoué ou a produit un fichier vide.".to_string()
        } else {
            stderr_text
        };
        return Err(classify_docker_error(&msg, None, None, opts.secrets));
    }

    tokio::fs::rename(&tmp_path, opts.target_path)
        .await
        .map_err(|e| {
            AppError::workspace(format!("Impossible de finaliser le fichier SQL : {e}"))
        })?;

    Ok(bytes_copied)
}

pub struct SqlRestoreOptions<'a> {
    pub docker_bin: &'a Path,
    pub workspace_dir: &'a Path,
    pub mysql_root_password: &'a str,
    pub mysql_database: &'a str,
    pub source_path: &'a Path,
    pub secrets: &'a [String],
}

/// Stream a `.sql` file from disk directly into MySQL via `docker compose exec -T db mysql`.
pub async fn run_mysql_restore_from_file(opts: SqlRestoreOptions<'_>) -> Result<(), AppError> {
    use tokio::io::AsyncWriteExt;

    let mut cmd = Command::new(opts.docker_bin);
    configure_command(&mut cmd);
    cmd.current_dir(opts.workspace_dir)
        .env("MYSQL_PWD", opts.mysql_root_password)
        .args([
            "compose",
            "exec",
            "-T",
            "-e",
            "MYSQL_PWD",
            "db",
            "mysql",
            "-u",
            "root",
            opts.mysql_database,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;

    if let Some(mut stdin) = child.stdin.take() {
        let mut src = tokio::fs::File::open(opts.source_path).await.map_err(|e| {
            AppError::workspace(format!("Impossible d'ouvrir le fichier SQL à restaurer : {e}"))
        })?;
        tokio::io::copy(&mut src, &mut stdin)
            .await
            .map_err(|e| AppError::workspace(format!("Erreur d'envoi du fichier SQL : {e}")))?;
        let _ = stdin.shutdown().await;
    }

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;

    if !output.status.success() {
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return Err(classify_docker_error(&combined, None, None, opts.secrets));
    }

    Ok(())
}

/// Remove a specific Docker volume (e.g., `<project>_web_volume` during a targeted version reinstall).
pub async fn remove_named_volume(
    docker_bin: &Path,
    volume_name: &str,
    secrets: &[String],
) -> Result<(), AppError> {
    let mut cmd = Command::new(docker_bin);
    configure_command(&mut cmd);
    let output = cmd
        .args(["volume", "rm", "-f", volume_name])
        .output()
        .await
        .map_err(|e| AppError::docker_stopped(Some(e.to_string())))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(classify_docker_error(&stderr, None, None, secrets));
    }
    Ok(())
}

/// Extract clean human-readable status from `web_prep.sh` `showProcess` lines during Ianseo updates.
pub fn parse_show_process_status(line: &str) -> Option<String> {
    let idx = line.find("showProcess")?;
    let after = &line[idx..];
    let (_, msg) = after.split_once(':')?;
    let cleaned = msg.trim();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_string())
    }
}

/// Run a Compose lifecycle command while tailing `web` container logs in parallel so live
/// `web_prep.sh` & `showProcess` updates stream directly to the UI progress bar.
pub async fn run_compose_watching_web_logs<F>(
    opts: ComposeRunOptions<'_>,
    on_progress: F,
) -> Result<String, AppError>
where
    F: Fn(ProgressEvent) + Send + Sync + 'static,
{
    let callback = std::sync::Arc::new(on_progress);
    let since_ts = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();

    let (stop_tx, mut stop_rx) = tokio::sync::oneshot::channel::<()>();
    let docker_bin_owned = opts.docker_bin.to_path_buf();
    let ws_owned = opts.workspace_dir.to_path_buf();
    let op_owned = opts.operation.to_string();
    let secrets_owned = opts.secrets.to_vec();
    let cb_watcher = callback.clone();

    let watcher = tokio::spawn(async move {
        // Brief delay so newly recreated web container is visible to `compose logs`
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        let mut cmd = Command::new(&docker_bin_owned);
        configure_command(&mut cmd);
        cmd.current_dir(&ws_owned)
            .args([
                "compose",
                "logs",
                "--follow",
                "--no-color",
                "--since",
                &since_ts,
                "web",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let Ok(mut child) = cmd.spawn() else {
            return;
        };
        let Some(stdout) = child.stdout.take() else {
            return;
        };
        let mut lines = BufReader::new(stdout).lines();

        loop {
            tokio::select! {
                _ = &mut stop_rx => {
                    let _ = child.kill().await;
                    break;
                }
                next = lines.next_line() => {
                    match next {
                        Ok(Some(raw)) => {
                            let safe = redact_secrets(&raw, &secrets_owned);
                            if let Some(sp) = parse_show_process_status(&safe) {
                                cb_watcher(ProgressEvent {
                                    operation: op_owned.clone(),
                                    step_index: 4,
                                    total_steps: 5,
                                    percent: 85,
                                    label: format!("Mise à jour d'Ianseo : {sp}"),
                                    detail_line: Some(safe),
                                });
                            } else if let Some((step, pct, lbl)) = parse_progress_milestone(&safe) {
                                cb_watcher(ProgressEvent {
                                    operation: op_owned.clone(),
                                    step_index: step,
                                    total_steps: 5,
                                    percent: pct,
                                    label: lbl.to_string(),
                                    detail_line: Some(safe),
                                });
                            }
                        }
                        _ => break,
                    }
                }
            }
        }
    });

    let cb_main = callback.clone();
    let result = run_compose_streaming(opts, move |ev| cb_main(ev)).await;
    let _ = stop_tx.send(());
    let _ = watcher.await;
    result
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

    #[test]
    fn parses_show_process_status_lines() {
        assert_eq!(
            parse_show_process_status(
                "ianseo-web-1 | 2026-06-01T10:00:00Z [INFO] showProcess: Extracting files (45%)"
            ),
            Some("Extracting files (45%)".to_string())
        );
        assert_eq!(parse_show_process_status("unrelated line"), None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn mock_docker_mysqldump_restore_and_lock_busy() {
        use std::os::unix::fs::PermissionsExt;
        use tempfile::TempDir;

        let tmp = TempDir::new().unwrap();
        let fake_docker = tmp.path().join("docker");
        let restored_capture = tmp.path().join("restored.sql");
        let dump_target = tmp.path().join("out/backup.sql");

        let script = format!(
            "#!/bin/sh\n\
             case \"$*\" in\n\
               *mysqldump*)\n\
                 echo \"-- MySQL dump mock (pwd=${{MYSQL_PWD}})\"\n\
                 echo \"CREATE TABLE Tournament (ToId INT);\"\n\
                 exit 0\n\
                 ;;\n\
               *\" mysql -u root \"*)\n\
                 cat > \"{}\"\n\
                 exit 0\n\
                 ;;\n\
               *\"ianseo-backup export\"*)\n\
                 echo \"2026-06-01T10:00:00Z [WARN] ianseo-backup: another backup/import process is still running\" >&2\n\
                 exit 1\n\
                 ;;\n\
             esac\n\
             exit 0\n",
            restored_capture.display()
        );
        std::fs::write(&fake_docker, script).unwrap();
        std::fs::set_permissions(&fake_docker, std::fs::Permissions::from_mode(0o755)).unwrap();

        let bytes = run_mysqldump_to_file(SqlDumpOptions {
            docker_bin: &fake_docker,
            workspace_dir: tmp.path(),
            mysql_root_password: "RootSecret_99",
            mysql_database: "ianseo",
            target_path: &dump_target,
            secrets: &["RootSecret_99".to_string()],
        })
        .await
        .unwrap();
        assert!(bytes > 0);
        assert!(dump_target.is_file());

        run_mysql_restore_from_file(SqlRestoreOptions {
            docker_bin: &fake_docker,
            workspace_dir: tmp.path(),
            mysql_root_password: "RootSecret_99",
            mysql_database: "ianseo",
            source_path: &dump_target,
            secrets: &["RootSecret_99".to_string()],
        })
        .await
        .unwrap();
        assert!(std::fs::read_to_string(&restored_capture)
            .unwrap()
            .contains("CREATE TABLE Tournament"));

        let lock_res = run_ianseo_backup_cmd(&fake_docker, tmp.path(), &["export"], &[])
            .await
            .unwrap();
        assert!(lock_res.lock_busy);
    }

    #[test]
    fn posix_username_validation_rejects_shell_metacharacters() {
        assert!(is_valid_posix_username("imer"));
        assert!(is_valid_posix_username("club_tir-2026"));
        assert!(!is_valid_posix_username(""));
        assert!(!is_valid_posix_username("root; rm -rf /"));
        assert!(!is_valid_posix_username("UserWithCaps"));
        assert!(!is_valid_posix_username("../etc"));
    }

    #[test]
    fn resolves_docker_desktop_candidates_relative_to_cli_path() {
        let cli = Path::new("/opt/Docker/Docker/resources/bin/docker.exe");
        let candidates = resolve_docker_desktop_candidates_from_cli_path(cli);
        assert!(candidates.contains(&PathBuf::from("/opt/Docker/Docker/Docker Desktop.exe")));
        assert!(candidates.contains(&PathBuf::from("/opt/Docker/Docker/Rancher Desktop.exe")));
    }

    #[test]
    fn parses_windows_reg_query_values_cleanly() {
        let sample = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Docker Inc.\\Docker\\1.0\r\n    AppPath    REG_SZ    C:\\Program Files\\Docker\\Docker\r\n";
        assert_eq!(
            parse_windows_reg_query_value(sample).as_deref(),
            Some("C:\\Program Files\\Docker\\Docker")
        );

        let quoted = "    (Default)    REG_EXPAND_SZ    \"D:\\Apps\\Docker\\Docker Desktop.exe\"\n";
        assert_eq!(
            parse_windows_reg_query_value(quoted).as_deref(),
            Some("D:\\Apps\\Docker\\Docker Desktop.exe")
        );

        assert_eq!(parse_windows_reg_query_value("ERROR: The system was unable to find the specified registry key."), None);
    }
}
