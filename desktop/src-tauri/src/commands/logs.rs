use tauri::{AppHandle, Emitter, State};

use crate::commands::{build_dashboard_snapshot, ensure_docker_ready, resolve_workspace_path};
use crate::config::{load_settings_from_workspace, validate_user_file_path, write_private_file};
use crate::errors::AppError;
use crate::logs::{build_diagnostic_report, DiagnosticContext, LogEntry, LOG_EVENT_NAME};
use crate::state::AppRuntimeState;

#[tauri::command]
pub async fn start_log_stream(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<(), AppError> {
    let ws = resolve_workspace_path(&state).await?;
    let docker_bin = ensure_docker_ready(&state).await?;
    let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
    let secrets = settings.secret_values();

    let app_clone = app.clone();
    state
        .log_stream
        .start(
            docker_bin,
            ws,
            secrets,
            state.log_buffer.clone(),
            move |entry| {
                let _ = app_clone.emit(LOG_EVENT_NAME, entry);
            },
        )
        .await
        .map_err(AppError::workspace)
}

#[tauri::command]
pub async fn stop_log_stream(state: State<'_, AppRuntimeState>) -> Result<(), AppError> {
    state.log_stream.stop().await;
    Ok(())
}

#[tauri::command]
pub async fn get_buffered_logs(
    state: State<'_, AppRuntimeState>,
) -> Result<Vec<LogEntry>, AppError> {
    Ok(state.log_buffer.read().await.snapshot())
}

#[tauri::command]
pub async fn clear_buffered_logs(state: State<'_, AppRuntimeState>) -> Result<(), AppError> {
    state.log_buffer.write().await.clear();
    Ok(())
}

#[tauri::command]
pub async fn export_diagnostic_report(
    target_path: String,
    service_filter: Option<String>,
    min_level: Option<String>,
    search: Option<String>,
    state: State<'_, AppRuntimeState>,
) -> Result<String, AppError> {
    let target = validate_user_file_path(&target_path, &["txt", "log"], "Rapport de diagnostic")
        .map_err(AppError::validation)?;

    let snapshot = build_dashboard_snapshot(&state).await;
    let filtered_logs = state.log_buffer.read().await.filter(
        service_filter.as_deref(),
        min_level.as_deref(),
        search.as_deref(),
    );

    let report = build_diagnostic_report(DiagnosticContext {
        app_version: env!("CARGO_PKG_VERSION"),
        docker: &snapshot.docker,
        workspace: snapshot.workspace.as_ref(),
        settings: &snapshot.settings,
        services: &snapshot.services,
        logs: &filtered_logs,
    });

    write_private_file(&target, report.as_bytes()).map_err(|e| {
        AppError::workspace(format!(
            "Impossible d'enregistrer le rapport de diagnostic : {e}"
        ))
    })?;
    Ok(target.display().to_string())
}
