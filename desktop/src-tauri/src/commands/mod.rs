mod backups;
mod docker_ctl;
mod logs;
mod settings;
mod stack;
mod updater;
mod workspace;

use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State};

use crate::config::load_settings_from_workspace;
use crate::docker::{
    check_docker, check_docker_with_cache, get_compose_services, has_existing_db_volume,
    locate_docker_binary, ProgressEvent,
};
use crate::errors::AppError;
use crate::network::{detect_lan_addresses, format_ianseo_url};
use crate::state::{compute_lifecycle_state, AppRuntimeState, DashboardSnapshot};
use crate::workspace::{inspect_workspace_fast, resolve_backup_dir_from_setting};

pub use backups::*;
pub use docker_ctl::*;
pub use logs::*;
pub use settings::*;
pub use stack::*;
pub use updater::*;
pub use workspace::*;

pub const PROGRESS_EVENT_NAME: &str = "stack-progress";

pub(crate) fn emit_progress(app: &AppHandle, event: ProgressEvent) {
    let _ = app.emit(PROGRESS_EVENT_NAME, event);
}

pub(crate) async fn resolve_workspace_path(state: &AppRuntimeState) -> Result<PathBuf, AppError> {
    let prefs = state.preferences.read().await;
    prefs
        .workspace_path
        .as_ref()
        .map(PathBuf::from)
        .ok_or_else(|| {
            AppError::workspace("Aucun dossier d'installation n'est encore configuré.")
        })
}

pub(crate) async fn ensure_docker_ready(state: &AppRuntimeState) -> Result<PathBuf, AppError> {
    let custom = state.preferences.read().await.custom_docker_path.clone();
    let diag = check_docker(custom.as_deref()).await;
    if let Some(err) = diag.error {
        return Err(err);
    }
    locate_docker_binary(custom.as_deref()).ok_or_else(AppError::docker_missing)
}

pub(crate) async fn build_dashboard_snapshot(state: &AppRuntimeState) -> DashboardSnapshot {
    let prefs = state.preferences.read().await.clone();
    let active_operation = state.active_operation.read().await.clone();
    let last_error = state.last_error.read().await.clone();

    // Reuse cached static Docker CLI version info so routine polling only runs `docker info`.
    let cached_docker = state.docker_static_cache.read().await.clone();
    let (docker, new_docker_cache) =
        check_docker_with_cache(prefs.custom_docker_path.as_deref(), cached_docker.as_ref()).await;
    if let Some(entry) = new_docker_cache {
        *state.docker_static_cache.write().await = Some(entry);
    }

    let workspace_path = prefs.workspace_path.as_deref().map(PathBuf::from);
    let settings = workspace_path
        .as_deref()
        .and_then(|p| load_settings_from_workspace(p).ok())
        .map(|(s, _)| s)
        .unwrap_or_default();

    let backup_dir_path = workspace_path
        .as_deref()
        .map(|p| resolve_backup_dir_from_setting(p, &settings.ianseo_backup_dir));
    let backup_dir = backup_dir_path
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "./backups".to_string());

    let cached_hash = state.workspace_hash_cache.read().await.clone();
    let (workspace, new_hash_cache) = match (workspace_path.as_deref(), backup_dir_path.as_deref())
    {
        (Some(p), Some(bdir)) => {
            let (insp, updated) = inspect_workspace_fast(
                p,
                state.embedded_stack_hash.as_deref(),
                bdir,
                cached_hash.as_ref(),
            );
            (Some(insp), updated)
        }
        _ => (None, None),
    };
    if let Some(entry) = new_hash_cache {
        *state.workspace_hash_cache.write().await = Some(entry);
    }

    // Evaluate warnings on real secrets BEFORE redacting the snapshot payload sent to the webview.
    let security_warnings = settings.security_warnings();
    let redacted_settings = settings.with_redacted_secrets();
    let local_url = format_ianseo_url("localhost", settings.web_port);
    let lan_addresses = if security_warnings.exposed_on_lan {
        detect_lan_addresses(settings.web_port)
    } else {
        Vec::new()
    };

    let (services, has_existing_db_volume_flag) = match (
        workspace_path.as_deref(),
        docker.docker_path.as_deref(),
        docker.daemon_running && docker.compose_v2_available,
    ) {
        (Some(ws), Some(bin), true) if ws.is_dir() => {
            let docker_bin = PathBuf::from(bin);
            let project_name = workspace
                .as_ref()
                .map(|w| w.compose_project_name.as_str())
                .unwrap_or("ianseo-docker");
            let (svcs_res, has_vol) = tokio::join!(
                get_compose_services(&docker_bin, ws),
                has_existing_db_volume(&docker_bin, project_name)
            );
            (svcs_res.unwrap_or_default(), has_vol)
        }
        _ => (Vec::new(), false),
    };

    let effective_error = last_error.or_else(|| docker.error.clone());
    let has_workspace = workspace
        .as_ref()
        .map(|w| w.is_valid_stack)
        .unwrap_or(false);
    let lifecycle = compute_lifecycle_state(
        has_workspace,
        &docker,
        active_operation.as_ref(),
        &services,
        effective_error.is_some(),
    );

    DashboardSnapshot {
        lifecycle,
        active_operation,
        workspace,
        settings: redacted_settings,
        security_warnings,
        docker,
        services,
        has_existing_db_volume: has_existing_db_volume_flag,
        backup_dir,
        local_url,
        lan_addresses,
        last_error: effective_error,
        auto_update_app: prefs.auto_update_app,
        auto_start_docker_consent: prefs.auto_start_docker_consent,
        stop_docker_on_exit: prefs.stop_docker_on_exit,
    }
}

#[tauri::command]
pub async fn get_dashboard_snapshot(
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    Ok(build_dashboard_snapshot(&state).await)
}

#[cfg(test)]
mod tests {
    use super::{
        effective_updater_pubkey, is_unknown_code_option_error, is_unknown_file_option_error,
        normalize_reset_confirmation, normalize_uninstall_confirmation, validate_external_url,
    };
    use crate::errors::classify_docker_error;

    #[test]
    fn validate_external_url_allows_http_and_https_and_blocks_other_schemes() {
        assert_eq!(
            validate_external_url("https://www.docker.com/products/docker-desktop/").unwrap(),
            "https://www.docker.com/products/docker-desktop/"
        );
        assert_eq!(
            validate_external_url("http://localhost:8080/ianseo/").unwrap(),
            "http://localhost:8080/ianseo/"
        );
        assert!(validate_external_url("file:///etc/passwd").is_err());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("not a url").is_err());
    }

    #[test]
    fn normalize_reset_confirmation_handles_accents_and_case() {
        assert_eq!(normalize_reset_confirmation("REINITIALISER"), "REINITIALISER");
        assert_eq!(
            normalize_reset_confirmation("  réinitialiser "),
            "REINITIALISER"
        );
        assert_eq!(normalize_reset_confirmation("RÉINITIALISER"), "REINITIALISER");
        assert_ne!(normalize_reset_confirmation("RESET"), "REINITIALISER");
    }

    #[test]
    fn normalize_uninstall_confirmation_handles_accents_and_case() {
        assert_eq!(
            normalize_uninstall_confirmation("DESINSTALLER"),
            "DESINSTALLER"
        );
        assert_eq!(
            normalize_uninstall_confirmation("  désinstaller "),
            "DESINSTALLER"
        );
        assert_eq!(
            normalize_uninstall_confirmation("DÉSINSTALLER"),
            "DESINSTALLER"
        );
        assert_ne!(
            normalize_uninstall_confirmation("SUPPRIMER"),
            "DESINSTALLER"
        );
    }

    #[test]
    fn effective_updater_pubkey_is_configured_from_tauri_conf() {
        let key = effective_updater_pubkey();
        assert!(
            !key.is_empty(),
            "updater pubkey must be embedded in tauri.conf.json or TAURI_UPDATER_PUBKEY"
        );
    }

    #[test]
    fn detects_legacy_container_unknown_file_option_error() {
        let legacy = classify_docker_error(
            "2026-12-25T09:30:32Z [ERROR] ianseo_backup: unknown option: --file=hbtyfdhf.ianseo",
            None,
            None,
            &[],
        );
        assert!(is_unknown_file_option_error(&legacy));

        let other = classify_docker_error(
            "2026-12-25T09:30:32Z [ERROR] database unreachable",
            None,
            None,
            &[],
        );
        assert!(!is_unknown_file_option_error(&other));
    }

    #[test]
    fn detects_legacy_container_unknown_code_option_error() {
        let legacy = classify_docker_error(
            "2026-12-25T09:30:32Z [ERROR] ianseo_backup: unknown option: --code=CLUB2026",
            None,
            None,
            &[],
        );
        assert!(is_unknown_code_option_error(&legacy));

        let other = classify_docker_error(
            "2026-12-25T09:30:32Z [ERROR] database unreachable",
            None,
            None,
            &[],
        );
        assert!(!is_unknown_code_option_error(&other));
    }
}
