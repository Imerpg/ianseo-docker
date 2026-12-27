use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, State};

use crate::commands::{build_dashboard_snapshot, emit_progress, resolve_workspace_path};
use crate::docker::{
    check_docker, fix_linux_docker_permissions, install_and_start_docker, launch_docker_desktop,
    shutdown_managed_docker_on_exit, DockerDiagnostics, DockerInstallOutcome,
};
use crate::errors::AppError;
use crate::network::{check_port, recommend_initial_port, PortCheckResult};
use crate::state::{AppRuntimeState, DashboardSnapshot, OperationKind};
use crate::workspace::{preferences_file_path, resolve_backup_dir, save_preferences_to};

#[tauri::command]
pub async fn check_docker_status(
    state: State<'_, AppRuntimeState>,
) -> Result<DockerDiagnostics, AppError> {
    let custom = state.preferences.read().await.custom_docker_path.clone();
    *state.docker_static_cache.write().await = None;
    Ok(check_docker(custom.as_deref()).await)
}

#[tauri::command]
pub async fn launch_docker() -> Result<(), AppError> {
    launch_docker_desktop().await
}

/// Launch Docker after explicit user consent, optionally remembering consent so future app
/// openings start Docker automatically without prompting again.
#[tauri::command]
pub async fn launch_docker_with_consent(
    remember_consent: bool,
    state: State<'_, AppRuntimeState>,
) -> Result<DockerDiagnostics, AppError> {
    if remember_consent {
        let mut prefs = state.preferences.write().await;
        prefs.auto_start_docker_consent = true;
        save_preferences_to(&preferences_file_path(), &prefs).map_err(AppError::workspace)?;
    }
    launch_docker_desktop().await?;
    let custom = state.preferences.read().await.custom_docker_path.clone();
    Ok(check_docker(custom.as_deref()).await)
}

/// Update Docker lifecycle preferences (auto-start with consent on open, and novice auto-stop on close).
#[tauri::command]
pub async fn set_docker_lifecycle_prefs(
    auto_start_docker_consent: bool,
    stop_docker_on_exit: bool,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    {
        let mut prefs = state.preferences.write().await;
        prefs.auto_start_docker_consent = auto_start_docker_consent;
        prefs.stop_docker_on_exit = stop_docker_on_exit;
        save_preferences_to(&preferences_file_path(), &prefs).map_err(AppError::workspace)?;
    }
    Ok(build_dashboard_snapshot(&state).await)
}

/// Close the desktop application cleanly after the user chooses whether to keep Ianseo running
/// in the background or gracefully save & stop the containers first.
#[tauri::command]
pub async fn close_app_now(
    stop_stack_and_docker: bool,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<(), AppError> {
    if state.is_closing.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    if stop_stack_and_docker {
        let _ = app.emit(
            "app-closing",
            "Sauvegarde finale et arrêt sécurisé d'Ianseo en cours…",
        );
        let prefs = state.preferences.read().await.clone();
        let ws_path = prefs.workspace_path.as_deref().map(PathBuf::from);
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(45),
            shutdown_managed_docker_on_exit(
                prefs.custom_docker_path.as_deref(),
                ws_path.as_deref(),
            ),
        )
        .await;
    }
    app.exit(0);
    Ok(())
}

/// Download, install, and start Docker automatically ONLY after explicit user & RGPD approval.
#[tauri::command]
pub async fn install_docker_automatically(
    approved: bool,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DockerInstallOutcome, AppError> {
    if !approved {
        return Err(AppError::validation(
            "Votre approbation explicite (conditions et RGPD) est requise avant d'installer Docker.",
        ));
    }

    let _guard = state
        .try_begin_operation(
            OperationKind::DockerInstall,
            "Installation et démarrage de Docker",
        )
        .await?;

    let custom_path = state.preferences.read().await.custom_docker_path.clone();
    let app_clone = app.clone();
    let outcome = install_and_start_docker(custom_path.as_deref(), move |ev| {
        emit_progress(&app_clone, ev);
    })
    .await;

    *state.docker_static_cache.write().await = None;
    match outcome {
        Ok(res) => {
            state.finish_operation(None).await;
            Ok(res)
        }
        Err(err) => {
            state.finish_operation(Some(err.clone())).await;
            Err(err)
        }
    }
}

/// Fix Linux `/var/run/docker.sock` group & ACL permissions and start Docker service via pkexec
/// ONLY after explicit user approval.
#[tauri::command]
pub async fn fix_docker_linux_permissions(
    approved: bool,
    state: State<'_, AppRuntimeState>,
) -> Result<DockerInstallOutcome, AppError> {
    if !approved {
        return Err(AppError::validation(
            "Votre approbation explicite est requise pour modifier les droits Docker.",
        ));
    }

    let _guard = state
        .try_begin_operation(
            OperationKind::DockerInstall,
            "Configuration des droits Docker",
        )
        .await?;

    let custom_path = state.preferences.read().await.custom_docker_path.clone();
    let outcome = fix_linux_docker_permissions(custom_path.as_deref()).await;

    *state.docker_static_cache.write().await = None;
    match outcome {
        Ok(res) => {
            state.finish_operation(None).await;
            Ok(res)
        }
        Err(err) => {
            state.finish_operation(Some(err.clone())).await;
            Err(err)
        }
    }
}

#[tauri::command]
pub fn check_port_availability(bind_address: String, port: u16) -> PortCheckResult {
    check_port(&bind_address, port)
}

#[tauri::command]
pub fn recommend_port(bind_address: String) -> u16 {
    recommend_initial_port(&bind_address)
}

pub fn validate_external_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let parsed = tauri::Url::parse(trimmed)
        .map_err(|_| "L'adresse web à ouvrir est invalide.".to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("Seuls les liens http:// et https:// peuvent être ouverts.".to_string());
    }
    if parsed.host_str().map(str::is_empty).unwrap_or(true) {
        return Err("L'adresse web ne contient pas de nom d'hôte valide.".to_string());
    }
    Ok(parsed.to_string())
}

#[cfg(target_os = "linux")]
fn try_open_on_wsl(target: &str) -> bool {
    if !crate::docker::is_wsl_linux() {
        return false;
    }
    std::process::Command::new("explorer.exe")
        .arg(target)
        .spawn()
        .is_ok()
}

/// Open an `http://` or `https://` URL in the system default browser.
/// Works across Windows, macOS, native Linux (`xdg-open`/`gio`), and WSL (`explorer.exe`).
#[tauri::command]
pub async fn open_external_url(url: String) -> Result<(), AppError> {
    let validated = validate_external_url(&url).map_err(AppError::validation)?;

    if tauri_plugin_opener::open_url(&validated, None::<&str>).is_ok() {
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    if try_open_on_wsl(&validated) {
        return Ok(());
    }

    Err(AppError::workspace(format!(
        "Impossible d'ouvrir le navigateur automatiquement. Copiez et ouvrez cette adresse manuellement : {validated}"
    )))
}

/// Open a folder strictly confined inside the configured workspace directory or its configured
/// `IANSEO_BACKUP_DIR` (e.g. `./backups` or an external backup directory set in `.env`).
#[tauri::command]
pub async fn open_workspace_folder(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<(), AppError> {
    let ws = resolve_workspace_path(&state).await?;
    let backup_dir = resolve_backup_dir(&ws);
    let target = PathBuf::from(path.trim());

    // Ensure `<workspace>/backups` or configured `IANSEO_BACKUP_DIR` exists when requested directly.
    if !target.exists() && (target == ws.join("backups") || target == backup_dir) {
        fs::create_dir_all(&target).map_err(|e| {
            AppError::workspace(format!("Impossible de créer le dossier de sauvegardes : {e}"))
        })?;
    }

    let canon_ws = fs::canonicalize(&ws)
        .map_err(|e| AppError::workspace(format!("Dossier d'installation inaccessible : {e}")))?;
    let canon_backup = fs::canonicalize(&backup_dir).ok();
    let canon_target = fs::canonicalize(&target)
        .map_err(|e| AppError::workspace(format!("Le dossier demandé est introuvable : {e}")))?;

    let allowed = canon_target.starts_with(&canon_ws)
        || canon_backup
            .as_ref()
            .is_some_and(|b| canon_target.starts_with(b));

    if !allowed || !canon_target.is_dir() {
        return Err(AppError::validation(
            "Seuls les dossiers situés dans votre installation Ianseo ou votre dossier de sauvegardes peuvent être ouverts.",
        ));
    }

    if tauri_plugin_opener::open_path(&canon_target, None::<&str>).is_ok() {
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    if crate::docker::is_wsl_linux() {
        if let Ok(out) = std::process::Command::new("wslpath")
            .arg("-w")
            .arg(&canon_target)
            .output()
        {
            if out.status.success() {
                let win_path = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !win_path.is_empty() && try_open_on_wsl(&win_path) {
                    return Ok(());
                }
            }
        }
    }

    Err(AppError::workspace(format!(
        "Impossible d'ouvrir le gestionnaire de fichiers pour : {}",
        canon_target.display()
    )))
}
