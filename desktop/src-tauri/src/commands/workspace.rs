use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, State};

use crate::commands::{
    build_dashboard_snapshot, emit_progress, ensure_docker_ready, resolve_workspace_path,
};
use crate::config::{load_settings_from_workspace, save_settings_to_workspace, EnvSettings};
use crate::docker::{run_compose_watching_web_logs, ComposeRunOptions, ProgressEvent};
use crate::errors::AppError;
use crate::network::{check_port, find_first_free_port};
use crate::state::{AppRuntimeState, DashboardSnapshot, OperationKind};
use crate::workspace::{
    default_workspace_dir, deploy_embedded_stack, inspect_workspace, list_stack_backups,
    preferences_file_path, restore_stack_backup, save_preferences_to, validate_existing_workspace,
    StackBackupEntry, WorkspaceInspection,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupNewWorkspaceInput {
    pub target_dir: String,
    pub settings: EnvSettings,
}

#[tauri::command]
pub fn get_default_workspace_dir() -> String {
    default_workspace_dir().display().to_string()
}

#[tauri::command]
pub fn inspect_workspace_dir(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> WorkspaceInspection {
    let embedded_ref = if state.embedded_stack_dir.is_dir() {
        Some(state.embedded_stack_dir.as_path())
    } else {
        None
    };
    inspect_workspace(&PathBuf::from(path), embedded_ref)
}

#[tauri::command]
pub async fn setup_new_workspace(
    input: SetupNewWorkspaceInput,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    input.settings.validate().map_err(AppError::validation)?;

    let port_check = check_port(&input.settings.web_bind_address, input.settings.web_port);
    if !port_check.available {
        return Err(if port_check.permission_denied {
            AppError::port_permission_denied(
                input.settings.web_port,
                port_check.suggested_port,
                None,
            )
        } else {
            AppError::port_in_use(input.settings.web_port, port_check.suggested_port, None)
        });
    }

    let target = PathBuf::from(input.target_dir.trim());
    if input.target_dir.trim().is_empty() {
        return Err(AppError::validation(
            "Veuillez choisir un dossier d'installation valide.",
        ));
    }

    let report = deploy_embedded_stack(&state.embedded_stack_dir, &target)
        .map_err(AppError::workspace)?;
    save_settings_to_workspace(&target, &input.settings).map_err(AppError::workspace)?;

    {
        let mut prefs = state.preferences.write().await;
        prefs.workspace_path = Some(target.display().to_string());
        prefs.adopted_existing = false;
        prefs.deployed_stack_hash = Some(report.stack_hash);
        save_preferences_to(&preferences_file_path(), &prefs).map_err(AppError::workspace)?;
    }

    *state.workspace_hash_cache.write().await = None;
    *state.last_error.write().await = None;
    Ok(build_dashboard_snapshot(&state).await)
}

#[tauri::command]
pub async fn adopt_workspace(
    path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let dir = PathBuf::from(path.trim());
    let embedded_ref = if state.embedded_stack_dir.is_dir() {
        Some(state.embedded_stack_dir.as_path())
    } else {
        None
    };
    validate_existing_workspace(&dir, embedded_ref).map_err(AppError::workspace)?;

    {
        let mut prefs = state.preferences.write().await;
        prefs.workspace_path = Some(dir.display().to_string());
        prefs.adopted_existing = true;
        save_preferences_to(&preferences_file_path(), &prefs).map_err(AppError::workspace)?;
    }

    *state.workspace_hash_cache.write().await = None;
    *state.last_error.write().await = None;
    Ok(build_dashboard_snapshot(&state).await)
}

#[tauri::command]
pub async fn reset_workspace_selection(state: State<'_, AppRuntimeState>) -> Result<(), AppError> {
    let _guard = state
        .try_begin_operation(OperationKind::SwitchWorkspace, "Changement de dossier")
        .await?;
    {
        let mut prefs = state.preferences.write().await;
        prefs.workspace_path = None;
        prefs.adopted_existing = false;
        save_preferences_to(&preferences_file_path(), &prefs).map_err(AppError::workspace)?;
    }
    *state.workspace_hash_cache.write().await = None;
    state.finish_operation(None).await;
    Ok(())
}

#[tauri::command]
pub async fn get_stack_backups(
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<StackBackupEntry>, AppError> {
    let ws = resolve_workspace_path(&state).await?;
    Ok(list_stack_backups(&ws))
}

/// Roll back `Dockerfile`, `docker-compose.yml`, and `web/*` from a previous `.app-backup/`
/// snapshot and rebuild/restart the stack without touching `.env`, volumes, or `./backups/`.
#[tauri::command]
pub async fn rollback_server_stack(
    backup_name: String,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation(
            OperationKind::Build,
            "Retour arrière de l'environnement serveur",
        )
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();

        emit_progress(
            &app,
            ProgressEvent {
                operation: "rebuild".to_string(),
                step_index: 1,
                total_steps: 5,
                percent: 15,
                label: "Restauration des anciens fichiers serveur…".to_string(),
                detail_line: None,
            },
        );
        restore_stack_backup(&ws, &backup_name).map_err(AppError::workspace)?;
        *state.workspace_hash_cache.write().await = None;

        let fallback_port = find_first_free_port(&settings.web_bind_address, 8080);
        let app_clone = app.clone();
        run_compose_watching_web_logs(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &["up", "-d", "--build", "--wait", "--wait-timeout", "480"],
                operation: "rebuild",
                configured_port: Some(settings.web_port),
                fallback_port: Some(fallback_port),
                secrets: &secrets,
            },
            move |ev| emit_progress(&app_clone, ev),
        )
        .await?;

        Ok(())
    }
    .await;

    match result {
        Ok(()) => {
            state.finish_operation(None).await;
            Ok(build_dashboard_snapshot(&state).await)
        }
        Err(err) => {
            state.finish_operation(Some(err.clone())).await;
            Err(err)
        }
    }
}
