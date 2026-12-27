use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, State};

use crate::backup::{
    archive_active_competitions_for_reset, archive_active_competitions_with_prefix,
    parse_ianseo_backup_status, purge_archived_and_safety_dumps, restore_local_backup_file,
    scan_local_backups, stage_ianseo_file_for_import, validate_sql_restore_file, BackupOverview,
};
use crate::config::{
    custom_modules_catalog, generate_strong_password, load_settings_from_workspace,
    save_settings_to_workspace, validate_password_value, write_env_atomic, CustomModuleInfo,
    EnvSettings, DEFAULT_PASSWORD_LEN,
};
use crate::docker::{
    check_docker, check_ianseo_release_reachable, cleanup_custom_modules,
    execute_mysql_password_rotation, fix_linux_docker_permissions, get_compose_services,
    has_existing_db_volume, install_and_start_docker, launch_docker_desktop, locate_docker_binary,
    remove_ianseo_config_inc, remove_named_volume, run_compose_streaming,
    run_compose_watching_web_logs, run_ianseo_backup_cmd, run_mysql_restore_from_file,
    run_mysqldump_to_file, shutdown_managed_docker_on_exit, ComposeRunOptions, DockerDiagnostics,
    DockerInstallOutcome, MysqlRotationOptions, ProgressEvent, SqlDumpOptions, SqlRestoreOptions,
};
use crate::errors::AppError;
use crate::logs::{build_diagnostic_report, DiagnosticContext, LogEntry, LOG_EVENT_NAME};
use crate::network::{
    check_port, detect_lan_addresses, find_first_free_port, format_ianseo_url,
    recommend_initial_port, PortCheckResult,
};
use crate::state::{compute_lifecycle_state, AppRuntimeState, DashboardSnapshot};
use crate::workspace::{
    default_workspace_dir, deploy_embedded_stack, inspect_workspace, inspect_workspace_with_hash,
    list_stack_backups, preferences_file_path, resolve_backup_dir, resolve_compose_project_name,
    restore_stack_backup, save_preferences_to, validate_existing_workspace, StackBackupEntry,
    WorkspaceInspection,
};

pub const PROGRESS_EVENT_NAME: &str = "stack-progress";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedPasswords {
    pub mysql_password: String,
    pub mysql_root_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupNewWorkspaceInput {
    pub target_dir: String,
    pub settings: EnvSettings,
}

fn emit_progress(app: &AppHandle, event: ProgressEvent) {
    let _ = app.emit(PROGRESS_EVENT_NAME, event);
}

async fn resolve_workspace_path(state: &AppRuntimeState) -> Result<PathBuf, AppError> {
    let prefs = state.preferences.read().await;
    prefs
        .workspace_path
        .as_ref()
        .map(PathBuf::from)
        .ok_or_else(|| {
            AppError::workspace("Aucun dossier d'installation n'est encore configuré.")
        })
}

async fn build_dashboard_snapshot(state: &AppRuntimeState) -> DashboardSnapshot {
    let prefs = state.preferences.read().await.clone();
    let active_operation = state.active_operation.read().await.clone();
    let last_error = state.last_error.read().await.clone();

    let docker = check_docker(prefs.custom_docker_path.as_deref()).await;

    let workspace_path = prefs.workspace_path.as_deref().map(PathBuf::from);
    let workspace = workspace_path
        .as_deref()
        .map(|p| inspect_workspace_with_hash(p, state.embedded_stack_hash.as_deref()));

    let settings = workspace_path
        .as_deref()
        .and_then(|p| load_settings_from_workspace(p).ok())
        .map(|(s, _)| s)
        .unwrap_or_default();

    let backup_dir = workspace_path
        .as_deref()
        .map(|p| resolve_backup_dir(p).display().to_string())
        .unwrap_or_else(|| "./backups".to_string());

    let security_warnings = settings.security_warnings();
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
            let svcs = get_compose_services(&docker_bin, ws)
                .await
                .unwrap_or_default();
            let project_name = workspace
                .as_ref()
                .map(|w| w.compose_project_name.as_str())
                .unwrap_or("ianseo-docker");
            let has_vol = has_existing_db_volume(&docker_bin, project_name).await;
            (svcs, has_vol)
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
        settings,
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
pub async fn check_docker_status(state: State<'_, AppRuntimeState>) -> Result<DockerDiagnostics, AppError> {
    let custom = state.preferences.read().await.custom_docker_path.clone();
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
            shutdown_managed_docker_on_exit(prefs.custom_docker_path.as_deref(), ws_path.as_deref()),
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
        .try_begin_operation("docker-install", "Installation et démarrage de Docker")
        .await?;

    let custom_path = state.preferences.read().await.custom_docker_path.clone();
    let app_clone = app.clone();
    let outcome = install_and_start_docker(custom_path.as_deref(), move |ev| {
        emit_progress(&app_clone, ev);
    })
    .await;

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
        .try_begin_operation("docker-install", "Configuration des droits Docker")
        .await?;

    let custom_path = state.preferences.read().await.custom_docker_path.clone();
    let outcome = fix_linux_docker_permissions(custom_path.as_deref()).await;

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

#[tauri::command]
pub fn generate_passwords() -> GeneratedPasswords {
    GeneratedPasswords {
        mysql_password: generate_strong_password(DEFAULT_PASSWORD_LEN),
        mysql_root_password: generate_strong_password(DEFAULT_PASSWORD_LEN),
    }
}

#[tauri::command]
pub async fn get_dashboard_snapshot(state: State<'_, AppRuntimeState>) -> Result<DashboardSnapshot, AppError> {
    Ok(build_dashboard_snapshot(&state).await)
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
        prefs.stop_docker_on_exit = false;
        prefs.deployed_stack_hash = Some(report.stack_hash);
        save_preferences_to(&preferences_file_path(), &prefs).map_err(AppError::workspace)?;
    }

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
        prefs.stop_docker_on_exit = false;
        save_preferences_to(&preferences_file_path(), &prefs).map_err(AppError::workspace)?;
    }

    *state.last_error.write().await = None;
    Ok(build_dashboard_snapshot(&state).await)
}

#[tauri::command]
pub async fn reset_workspace_selection(state: State<'_, AppRuntimeState>) -> Result<(), AppError> {
    let _guard = state
        .try_begin_operation("switch", "Changement de dossier")
        .await?;
    {
        let mut prefs = state.preferences.write().await;
        prefs.workspace_path = None;
        prefs.adopted_existing = false;
        save_preferences_to(&preferences_file_path(), &prefs).map_err(AppError::workspace)?;
    }
    state.finish_operation(None).await;
    Ok(())
}

async fn ensure_docker_ready(state: &AppRuntimeState) -> Result<PathBuf, AppError> {
    let custom = state.preferences.read().await.custom_docker_path.clone();
    let diag = check_docker(custom.as_deref()).await;
    if let Some(err) = diag.error {
        return Err(err);
    }
    locate_docker_binary(custom.as_deref()).ok_or_else(AppError::docker_missing)
}

#[tauri::command]
pub async fn start_stack(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation("build", "Démarrage d'Ianseo")
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();

        // Only pre-check the port when the `web` container is not already running and holding it.
        let existing_services = get_compose_services(&docker_bin, &ws)
            .await
            .unwrap_or_default();
        let web_running = existing_services
            .iter()
            .any(|s| s.service == "web" && s.state == "running");
        if !web_running {
            let port_check = check_port(&settings.web_bind_address, settings.web_port);
            if !port_check.available {
                return Err(if port_check.permission_denied {
                    AppError::port_permission_denied(
                        settings.web_port,
                        port_check.suggested_port,
                        None,
                    )
                } else {
                    AppError::port_in_use(settings.web_port, port_check.suggested_port, None)
                });
            }
        }

        emit_progress(
            &app,
            ProgressEvent {
                operation: "start".to_string(),
                step_index: 1,
                total_steps: 5,
                percent: 10,
                label: "Préparation de l'environnement Ianseo…".to_string(),
                detail_line: None,
            },
        );

        let fallback_port = find_first_free_port(&settings.web_bind_address, 8080);
        let app_clone = app.clone();
        run_compose_streaming(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &["up", "-d", "--build", "--wait", "--wait-timeout", "360"],
                operation: "start",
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

#[tauri::command]
pub async fn stop_stack(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation("stop", "Arrêt d'Ianseo et sauvegarde finale")
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();

        emit_progress(
            &app,
            ProgressEvent {
                operation: "stop".to_string(),
                step_index: 1,
                total_steps: 5,
                percent: 25,
                label: "Sauvegarde finale des compétitions et arrêt en cours…".to_string(),
                detail_line: None,
            },
        );

        let app_clone = app.clone();
        run_compose_streaming(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &["down"],
                operation: "stop",
                configured_port: Some(settings.web_port),
                fallback_port: None,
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

#[tauri::command]
pub async fn restart_stack(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation("restart", "Redémarrage d'Ianseo")
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();

        emit_progress(
            &app,
            ProgressEvent {
                operation: "restart".to_string(),
                step_index: 1,
                total_steps: 5,
                percent: 20,
                label: "Redémarrage du serveur Ianseo et de la base de données…".to_string(),
                detail_line: None,
            },
        );

        let fallback_port = find_first_free_port(&settings.web_bind_address, 8080);
        let app_clone = app.clone();
        run_compose_streaming(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &["restart"],
                operation: "restart",
                configured_port: Some(settings.web_port),
                fallback_port: Some(fallback_port),
                secrets: &secrets,
            },
            move |ev| emit_progress(&app_clone, ev),
        )
        .await?;

        // Wait until healthchecks report ready again
        let app_clone_wait = app.clone();
        run_compose_streaming(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &["up", "-d", "--no-build", "--wait", "--wait-timeout", "360"],
                operation: "restart",
                configured_port: Some(settings.web_port),
                fallback_port: Some(fallback_port),
                secrets: &secrets,
            },
            move |ev| emit_progress(&app_clone_wait, ev),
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

/// One-click remediation when `WEB_PORT` is occupied or requires admin privileges.
#[tauri::command]
pub async fn apply_port_fix(
    new_port: u16,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let ws = resolve_workspace_path(&state).await?;
    let (mut settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
    settings.web_port = new_port;
    save_settings_to_workspace(&ws, &settings).map_err(AppError::workspace)?;
    start_stack(app, state).await
}

/// One-click remediation when `.env` credentials were changed out of sync with MySQL.
#[tauri::command]
pub async fn restore_env_backup(
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let ws = resolve_workspace_path(&state).await?;
    let bak = ws.join(".env.bak");
    if !bak.is_file() {
        return Err(AppError::workspace(
            "Aucune copie de secours .env.bak n'a été trouvée dans ce dossier.",
        ));
    }
    let content = fs::read_to_string(&bak)
        .map_err(|e| AppError::workspace(format!("Impossible de lire .env.bak : {e}")))?;
    write_env_atomic(&ws.join(".env"), &content).map_err(AppError::workspace)?;
    *state.last_error.write().await = None;
    Ok(build_dashboard_snapshot(&state).await)
}

#[tauri::command]
pub fn get_custom_modules_catalog() -> Vec<CustomModuleInfo> {
    custom_modules_catalog()
}

/// Save `.env` settings losslessly and optionally apply them immediately via `docker compose up -d`.
/// Protects MySQL credentials once `db_volume` exists and cleans up `Modules/Custom` when changing
/// or disabling `IANSEO_MODULES`.
#[tauri::command]
pub async fn save_env_settings(
    settings: EnvSettings,
    apply_now: bool,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    settings.validate().map_err(AppError::validation)?;

    let _guard = state
        .try_begin_operation("settings", "Enregistrement des réglages")
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let (current, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;

        let custom = state.preferences.read().await.custom_docker_path.clone();
        let docker_diag = check_docker(custom.as_deref()).await;
        let docker_bin = locate_docker_binary(custom.as_deref());
        let project_name = resolve_compose_project_name(&ws);

        let has_db_vol = match (&docker_bin, docker_diag.daemon_running) {
            (Some(bin), true) => has_existing_db_volume(bin, &project_name).await,
            _ => false,
        };

        if has_db_vol && settings.mysql_credentials_differ(&current) {
            return Err(AppError::validation(
                "La base de données est déjà initialisée. Utilisez le bouton « Changer les mots de passe en sécurité » pour modifier les identifiants MySQL sans couper l'accès à vos données.",
            ));
        }

        if apply_now && settings.web_port != current.web_port {
            let port_check = check_port(&settings.web_bind_address, settings.web_port);
            if !port_check.available {
                return Err(if port_check.permission_denied {
                    AppError::port_permission_denied(
                        settings.web_port,
                        port_check.suggested_port,
                        None,
                    )
                } else {
                    AppError::port_in_use(settings.web_port, port_check.suggested_port, None)
                });
            }
        }

        save_settings_to_workspace(&ws, &settings).map_err(AppError::workspace)?;

        if apply_now && docker_diag.daemon_running && docker_diag.compose_v2_available {
            if let Some(bin) = docker_bin {
                let svcs = get_compose_services(&bin, &ws).await.unwrap_or_default();
                let web_running = svcs.iter().any(|s| s.service == "web" && s.state == "running");
                let any_running = svcs.iter().any(|s| s.state == "running");
                let secrets = settings.secret_values();

                if any_running {
                    let modules_changed = settings.ianseo_modules != current.ianseo_modules;
                    if web_running && (modules_changed || settings.ianseo_modules == "none") {
                        emit_progress(
                            &app,
                            ProgressEvent {
                                operation: "settings".to_string(),
                                step_index: 2,
                                total_steps: 5,
                                percent: 35,
                                label: "Nettoyage des anciens modules complémentaires…".to_string(),
                                detail_line: None,
                            },
                        );
                        cleanup_custom_modules(&bin, &ws, &secrets).await?;
                    }

                    emit_progress(
                        &app,
                        ProgressEvent {
                            operation: "settings".to_string(),
                            step_index: 3,
                            total_steps: 5,
                            percent: 60,
                            label: "Application des nouveaux réglages sur le serveur…".to_string(),
                            detail_line: None,
                        },
                    );

                    let fallback_port = find_first_free_port(&settings.web_bind_address, 8080);
                    let app_clone = app.clone();
                    run_compose_streaming(
                        ComposeRunOptions {
                            docker_bin: &bin,
                            workspace_dir: &ws,
                            args: &["up", "-d", "--no-build", "--wait", "--wait-timeout", "360"],
                            operation: "settings",
                            configured_port: Some(settings.web_port),
                            fallback_port: Some(fallback_port),
                            secrets: &secrets,
                        },
                        move |ev| emit_progress(&app_clone, ev),
                    )
                    .await?;
                }
            }
        }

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

/// Safely rotate `MYSQL_PASSWORD` and `MYSQL_ROOT_PASSWORD` on a running stack:
/// 1. Execute `ALTER USER` in MySQL (secrets sent via env & stdin only).
/// 2. Atomically save `.env` (preserving `.env.bak`).
/// 3. Delete `Common/config.inc.php` in `web` and recreate `web` so `web_prep.sh` regenerates it.
#[tauri::command]
pub async fn rotate_database_passwords(
    new_mysql_password: String,
    new_root_password: String,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    validate_password_value("Le nouveau mot de passe applicatif MySQL", &new_mysql_password)
        .map_err(AppError::validation)?;
    validate_password_value(
        "Le nouveau mot de passe administrateur MySQL",
        &new_root_password,
    )
    .map_err(AppError::validation)?;

    let _guard = state
        .try_begin_operation("rotate-passwords", "Changement sécurisé des mots de passe")
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (current, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        current.validate().map_err(AppError::validation)?;

        let svcs = get_compose_services(&docker_bin, &ws).await?;
        let db_running = svcs.iter().any(|s| s.service == "db" && s.state == "running");
        let web_running = svcs.iter().any(|s| s.service == "web" && s.state == "running");
        if !db_running || !web_running {
            return Err(AppError::validation(
                "Démarrez d'abord Ianseo depuis le tableau de bord avant de changer les mots de passe de la base de données.",
            ));
        }

        let mut secrets = current.secret_values();
        secrets.push(new_mysql_password.clone());
        secrets.push(new_root_password.clone());

        emit_progress(
            &app,
            ProgressEvent {
                operation: "rotate-passwords".to_string(),
                step_index: 1,
                total_steps: 5,
                percent: 25,
                label: "Mise à jour des mots de passe dans la base de données…".to_string(),
                detail_line: None,
            },
        );

        execute_mysql_password_rotation(MysqlRotationOptions {
            docker_bin: &docker_bin,
            workspace_dir: &ws,
            current_root_password: &current.mysql_root_password,
            mysql_user: &current.mysql_user,
            new_user_password: &new_mysql_password,
            new_root_password: &new_root_password,
            secrets: &secrets,
        })
        .await?;

        emit_progress(
            &app,
            ProgressEvent {
                operation: "rotate-passwords".to_string(),
                step_index: 2,
                total_steps: 5,
                percent: 50,
                label: "Enregistrement sécurisé du fichier .env…".to_string(),
                detail_line: None,
            },
        );

        let mut updated = current.clone();
        updated.mysql_password = new_mysql_password.clone();
        updated.mysql_root_password = new_root_password.clone();
        if let Err(env_err) = save_settings_to_workspace(&ws, &updated) {
            // Roll back MySQL passwords to stay synchronized with the unchanged .env
            let _ = execute_mysql_password_rotation(MysqlRotationOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                current_root_password: &new_root_password,
                mysql_user: &current.mysql_user,
                new_user_password: &current.mysql_password,
                new_root_password: &current.mysql_root_password,
                secrets: &secrets,
            })
            .await;
            return Err(AppError::workspace(env_err));
        }

        emit_progress(
            &app,
            ProgressEvent {
                operation: "rotate-passwords".to_string(),
                step_index: 3,
                total_steps: 5,
                percent: 70,
                label: "Synchronisation de la configuration PHP d'Ianseo…".to_string(),
                detail_line: None,
            },
        );

        remove_ianseo_config_inc(&docker_bin, &ws, &secrets).await?;

        let fallback_port = find_first_free_port(&updated.web_bind_address, 8080);
        let app_clone = app.clone();
        run_compose_streaming(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &["up", "-d", "--no-build", "--wait", "--wait-timeout", "360"],
                operation: "rotate-passwords",
                configured_port: Some(updated.web_port),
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
pub async fn get_buffered_logs(state: State<'_, AppRuntimeState>) -> Result<Vec<LogEntry>, AppError> {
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
    let trimmed = target_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation(
            "Veuillez choisir un emplacement pour enregistrer le rapport.",
        ));
    }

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

    fs::write(trimmed, report).map_err(|e| {
        AppError::workspace(format!("Impossible d'enregistrer le rapport de diagnostic : {e}"))
    })?;
    Ok(trimmed.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SqlExportResult {
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetOutcome {
    pub snapshot: DashboardSnapshot,
    pub safety_backup_note: Option<String>,
    pub archived_competitions_dir: Option<String>,
}

/// Toggle offline/frozen mode (`IANSEO_AUTO_UPDATE=0` vs `1`), saving `.env` and applying
/// immediately if containers are running.
#[tauri::command]
pub async fn toggle_offline_mode(
    offline: bool,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation("settings", "Modification du mode hors-ligne")
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let (mut settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        settings.ianseo_auto_update = !offline;
        save_settings_to_workspace(&ws, &settings).map_err(AppError::workspace)?;

        let custom = state.preferences.read().await.custom_docker_path.clone();
        let diag = check_docker(custom.as_deref()).await;
        if diag.daemon_running && diag.compose_v2_available {
            if let Some(bin) = locate_docker_binary(custom.as_deref()) {
                let svcs = get_compose_services(&bin, &ws).await.unwrap_or_default();
                if svcs.iter().any(|s| s.state == "running") {
                    let fallback_port = find_first_free_port(&settings.web_bind_address, 8080);
                    let secrets = settings.secret_values();
                    let app_clone = app.clone();
                    run_compose_streaming(
                        ComposeRunOptions {
                            docker_bin: &bin,
                            workspace_dir: &ws,
                            args: &["up", "-d", "--no-build", "--wait", "--wait-timeout", "360"],
                            operation: "update",
                            configured_port: Some(settings.web_port),
                            fallback_port: Some(fallback_port),
                            secrets: &secrets,
                        },
                        move |ev| emit_progress(&app_clone, ev),
                    )
                    .await?;
                }
            }
        }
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

/// Trigger Ianseo's official updater (`doUpdate` via `web_prep.sh`) with a safety backup
/// beforehand and live `showProcess` progress streaming.
#[tauri::command]
pub async fn update_ianseo_now(
    force: bool,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation("update", "Mise à jour d'Ianseo vers la dernière version")
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (original_settings, _) =
            load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = original_settings.secret_values();

        // Mandatory pre-update safety export if web is currently running
        let svcs = get_compose_services(&docker_bin, &ws).await.unwrap_or_default();
        let web_running = svcs.iter().any(|s| s.service == "web" && s.state == "running");
        if web_running {
            emit_progress(
                &app,
                ProgressEvent {
                    operation: "update".to_string(),
                    step_index: 1,
                    total_steps: 5,
                    percent: 15,
                    label: "Sauvegarde préventive des compétitions avant mise à jour…".to_string(),
                    detail_line: None,
                },
            );
            run_ianseo_backup_cmd(
                &docker_bin,
                &ws,
                &["export", "--no-archive", "--quiet-unchanged", "--reason=pre-update"],
                &secrets,
            )
            .await?;
        }

        // Temporarily enable auto-update (and force flag if requested) for this run
        let mut update_settings = original_settings.clone();
        update_settings.ianseo_auto_update = true;
        update_settings.ianseo_update_force = force;
        let temporarily_modified = update_settings != original_settings;
        if temporarily_modified {
            save_settings_to_workspace(&ws, &update_settings).map_err(AppError::workspace)?;
        }

        emit_progress(
            &app,
            ProgressEvent {
                operation: "update".to_string(),
                step_index: 2,
                total_steps: 5,
                percent: 30,
                label: "Relance du serveur pour déclencher la mise à jour officielle d'Ianseo…"
                    .to_string(),
                detail_line: None,
            },
        );

        let fallback_port = find_first_free_port(&update_settings.web_bind_address, 8080);
        let app_clone = app.clone();
        let run_res = run_compose_watching_web_logs(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &[
                    "up",
                    "-d",
                    "--no-build",
                    "--force-recreate",
                    "--wait",
                    "--wait-timeout",
                    "480",
                    "web",
                ],
                operation: "update",
                configured_port: Some(update_settings.web_port),
                fallback_port: Some(fallback_port),
                secrets: &secrets,
            },
            move |ev| emit_progress(&app_clone, ev),
        )
        .await;

        // Always restore original offline/force preferences in `.env` and re-apply them to the
        // `web` container so a future `docker compose restart` never retains `IANSEO_AUTO_UPDATE=1`.
        if temporarily_modified {
            let mut restored = original_settings.clone();
            restored.ianseo_update_force = false;
            let _ = save_settings_to_workspace(&ws, &restored);
            if run_res.is_ok() && !restored.ianseo_auto_update {
                let app_restore = app.clone();
                let _ = run_compose_streaming(
                    ComposeRunOptions {
                        docker_bin: &docker_bin,
                        workspace_dir: &ws,
                        args: &["up", "-d", "--no-build", "--wait", "--wait-timeout", "180", "web"],
                        operation: "update",
                        configured_port: Some(restored.web_port),
                        fallback_port: Some(fallback_port),
                        secrets: &secrets,
                    },
                    move |ev| emit_progress(&app_restore, ev),
                )
                .await;
            }
        }

        run_res?;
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

/// Optionally synchronize the bundled `ianseo-docker` stack files (backing up any existing files
/// into `.app-backup/`) and rebuild/restart the Docker Compose stack.
#[tauri::command]
pub async fn rebuild_server_stack(
    sync_bundled_files: bool,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation("build", "Mise à jour de l'environnement serveur")
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();

        if sync_bundled_files && state.embedded_stack_dir.is_dir() {
            emit_progress(
                &app,
                ProgressEvent {
                    operation: "rebuild".to_string(),
                    step_index: 1,
                    total_steps: 5,
                    percent: 12,
                    label: "Synchronisation des fichiers serveur (avec copie de secours)…"
                        .to_string(),
                    detail_line: None,
                },
            );
            let report = deploy_embedded_stack(&state.embedded_stack_dir, &ws)
                .map_err(AppError::workspace)?;
            let mut prefs = state.preferences.write().await;
            prefs.deployed_stack_hash = Some(report.stack_hash);
            save_preferences_to(&preferences_file_path(), &prefs).map_err(AppError::workspace)?;
        }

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

/// Reinstall `web_volume` on a specific `IANSEO_VERSION` (`AAAAMMJJ`) while preserving
/// `db_volume` and `./backups/`. Verifies the target release exists before deleting `web_volume`.
#[tauri::command]
pub async fn reinstall_ianseo_version(
    version: String,
    freeze_version: bool,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let trimmed_ver = version.trim().to_string();
    if trimmed_ver.len() != 8 || !trimmed_ver.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::validation(
            "La version d'Ianseo doit contenir exactement 8 chiffres au format AAAAMMJJ (ex. 20250210).",
        ));
    }

    let _guard = state
        .try_begin_operation("update", "Installation de la version d'Ianseo choisie")
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (mut settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();
        let project_name = resolve_compose_project_name(&ws);

        let svcs = get_compose_services(&docker_bin, &ws).await.unwrap_or_default();
        let web_running = svcs.iter().any(|s| s.service == "web" && s.state == "running");

        // 1. Verify the target archive actually exists on ianseo.net BEFORE deleting web_volume
        emit_progress(
            &app,
            ProgressEvent {
                operation: "reinstall-version".to_string(),
                step_index: 1,
                total_steps: 5,
                percent: 10,
                label: format!("Vérification de la disponibilité d'Ianseo {trimmed_ver}…"),
                detail_line: None,
            },
        );
        check_ianseo_release_reachable(&docker_bin, &ws, &trimmed_ver, web_running).await?;

        // 2. Mandatory preventive backup if web is running
        if web_running {
            emit_progress(
                &app,
                ProgressEvent {
                    operation: "reinstall-version".to_string(),
                    step_index: 1,
                    total_steps: 5,
                    percent: 18,
                    label: "Sauvegarde préventive des compétitions…".to_string(),
                    detail_line: None,
                },
            );
            run_ianseo_backup_cmd(
                &docker_bin,
                &ws,
                &["export", "--no-archive", "--quiet-unchanged", "--reason=pre-version"],
                &secrets,
            )
            .await?;
        }

        settings.ianseo_version = trimmed_ver;
        settings.ianseo_auto_update = !freeze_version;
        settings.ianseo_update_force = false;
        save_settings_to_workspace(&ws, &settings).map_err(AppError::workspace)?;

        emit_progress(
            &app,
            ProgressEvent {
                operation: "reinstall-version".to_string(),
                step_index: 2,
                total_steps: 5,
                percent: 30,
                label: "Réinitialisation des fichiers web d'Ianseo (base de données conservée)…"
                    .to_string(),
                detail_line: None,
            },
        );

        let app_stop = app.clone();
        let _ = run_compose_streaming(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &["rm", "-sf", "web"],
                operation: "reinstall-version",
                configured_port: Some(settings.web_port),
                fallback_port: None,
                secrets: &secrets,
            },
            move |ev| emit_progress(&app_stop, ev),
        )
        .await;

        let web_vol_name = format!("{project_name}_web_volume");
        let _ = remove_named_volume(&docker_bin, &web_vol_name, &secrets).await;

        let fallback_port = find_first_free_port(&settings.web_bind_address, 8080);
        let app_up = app.clone();
        run_compose_watching_web_logs(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &["up", "-d", "--no-build", "--wait", "--wait-timeout", "480"],
                operation: "reinstall-version",
                configured_port: Some(settings.web_port),
                fallback_port: Some(fallback_port),
                secrets: &secrets,
            },
            move |ev| emit_progress(&app_up, ev),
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

async fn build_backup_overview_inner(
    state: &AppRuntimeState,
    notice: Option<String>,
) -> Result<BackupOverview, AppError> {
    let ws = resolve_workspace_path(state).await?;
    let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
    let secrets = settings.secret_values();

    let custom = state.preferences.read().await.custom_docker_path.clone();
    let diag = check_docker(custom.as_deref()).await;
    let docker_bin = locate_docker_binary(custom.as_deref());

    let mut container_running = false;
    let mut live_status = None;
    let mut effective_notice = notice;

    if let (Some(bin), true) = (docker_bin, diag.daemon_running && diag.compose_v2_available) {
        let svcs = get_compose_services(&bin, &ws).await.unwrap_or_default();
        let web_healthy = svcs
            .iter()
            .any(|s| s.service == "web" && s.state == "running");
        if web_healthy {
            container_running = true;
            match run_ianseo_backup_cmd(&bin, &ws, &["status"], &secrets).await {
                Ok(outcome) if outcome.lock_busy => {
                    effective_notice = Some(
                        "Une sauvegarde automatique est actuellement en cours en arrière-plan. Réessayez dans quelques secondes."
                            .to_string(),
                    );
                }
                Ok(outcome) => {
                    live_status = Some(parse_ianseo_backup_status(&outcome.output));
                }
                Err(_) => {
                    // Container may still be initializing; fall back cleanly to local filesystem inventory
                }
            }
        }
    }

    Ok(scan_local_backups(
        &ws,
        container_running,
        live_status,
        effective_notice,
    ))
}

#[tauri::command]
pub async fn get_backup_overview(
    state: State<'_, AppRuntimeState>,
) -> Result<BackupOverview, AppError> {
    build_backup_overview_inner(&state, None).await
}

#[tauri::command]
pub async fn run_competition_export(
    force: bool,
    code: Option<String>,
    state: State<'_, AppRuntimeState>,
) -> Result<BackupOverview, AppError> {
    let target_code = code
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());

    if let Some(ref c) = target_code {
        if c.chars().any(|ch| ch.is_control() || ch == '/' || ch == '\\') {
            return Err(AppError::validation("Code de compétition invalide."));
        }
    }

    let op_label = match &target_code {
        Some(c) => format!("Sauvegarde de la compétition {c}"),
        None => "Sauvegarde des compétitions".to_string(),
    };
    let _guard = state.try_begin_operation("backup-export", &op_label).await?;

    let result: Result<Option<String>, AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();

        let base_args: Vec<&str> = if force {
            vec!["export", "--force", "--reason=manual"]
        } else {
            vec!["export", "--reason=manual"]
        };

        let outcome = if let Some(ref c) = target_code {
            let code_arg = format!("--code={c}");
            let mut targeted_args = base_args.clone();
            targeted_args.push(&code_arg);
            match run_ianseo_backup_cmd(&docker_bin, &ws, &targeted_args, &secrets).await {
                Ok(out) => out,
                Err(err) if is_unknown_code_option_error(&err) => {
                    // Backward-compatibility with containers built before `--code=` was added.
                    run_ianseo_backup_cmd(&docker_bin, &ws, &base_args, &secrets).await?
                }
                Err(err) => return Err(err),
            }
        } else {
            run_ianseo_backup_cmd(&docker_bin, &ws, &base_args, &secrets).await?
        };

        let notice = if outcome.lock_busy {
            Some(
                "Une sauvegarde automatique tourne déjà en arrière-plan. Patientez quelques secondes puis actualisez."
                    .to_string(),
            )
        } else if let Some(ref c) = target_code {
            Some(format!("Compétition {c} sauvegardée avec succès."))
        } else {
            Some("Sauvegarde des compétitions terminée avec succès.".to_string())
        };
        Ok(notice)
    }
    .await;

    match result {
        Ok(notice) => {
            state.finish_operation(None).await;
            build_backup_overview_inner(&state, notice).await
        }
        Err(err) => {
            state.finish_operation(Some(err.clone())).await;
            Err(err)
        }
    }
}

fn is_unknown_file_option_error(err: &AppError) -> bool {
    err.technical_details
        .as_deref()
        .map(|d| {
            let lower = d.to_ascii_lowercase();
            lower.contains("unknown option") && lower.contains("--file=")
        })
        .unwrap_or(false)
}

fn is_unknown_code_option_error(err: &AppError) -> bool {
    err.technical_details
        .as_deref()
        .map(|d| {
            let lower = d.to_ascii_lowercase();
            lower.contains("unknown option") && lower.contains("--code=")
        })
        .unwrap_or(false)
}

#[tauri::command]
pub async fn import_competition_file(
    source_path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<BackupOverview, AppError> {
    let _guard = state
        .try_begin_operation("backup-import", "Import d'une compétition (.ianseo)")
        .await?;

    let result: Result<String, AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let staged = stage_ianseo_file_for_import(&ws, &PathBuf::from(source_path.trim()))
            .map_err(AppError::validation)?;

        let custom = state.preferences.read().await.custom_docker_path.clone();
        let diag = check_docker(custom.as_deref()).await;
        let docker_bin = locate_docker_binary(custom.as_deref());
        let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();

        let staged_name = staged
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();

        let mut notice = format!(
            "Fichier {staged_name} copié dans backups/competitions/. Il sera importé automatiquement au prochain démarrage d'Ianseo."
        );

        if let (Some(bin), true) = (docker_bin, diag.daemon_running && diag.compose_v2_available) {
            let svcs = get_compose_services(&bin, &ws).await.unwrap_or_default();
            if svcs.iter().any(|s| s.service == "web" && s.state == "running") {
                let file_arg = format!("--file={staged_name}");
                let outcome =
                    match run_ianseo_backup_cmd(&bin, &ws, &["import", &file_arg], &secrets).await {
                        Ok(out) => out,
                        Err(err) if is_unknown_file_option_error(&err) => {
                            // Backward-compatibility with containers built before `--file=` was added.
                            run_ianseo_backup_cmd(&bin, &ws, &["import"], &secrets).await?
                        }
                        Err(err) => return Err(err),
                    };
                notice = if outcome.lock_busy {
                    "Fichier copié ; une synchronisation est déjà en cours, il sera importé automatiquement sous peu."
                        .to_string()
                } else {
                    "Compétition importée immédiatement dans Ianseo.".to_string()
                };
            }
        }

        Ok(notice)
    }
    .await;

    match result {
        Ok(notice) => {
            state.finish_operation(None).await;
            build_backup_overview_inner(&state, Some(notice)).await
        }
        Err(err) => {
            state.finish_operation(Some(err.clone())).await;
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn restore_competition_snapshot(
    category: String,
    file_name: String,
    state: State<'_, AppRuntimeState>,
) -> Result<BackupOverview, AppError> {
    let _guard = state
        .try_begin_operation("backup-restore", "Restauration de la sauvegarde")
        .await?;

    let result: Result<String, AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let restored_path = restore_local_backup_file(&ws, &category, &file_name)
            .map_err(AppError::validation)?;

        let custom = state.preferences.read().await.custom_docker_path.clone();
        let diag = check_docker(custom.as_deref()).await;
        let docker_bin = locate_docker_binary(custom.as_deref());
        let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();

        let target_name = restored_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .ok_or_else(|| {
                AppError::validation("Nom du fichier restauré introuvable sur disque.")
            })?;

        let mut notice = format!(
            "Archive restaurée dans backups/competitions/{target_name}. Elle sera réimportée au prochain démarrage d'Ianseo."
        );

        if let (Some(bin), true) = (docker_bin, diag.daemon_running && diag.compose_v2_available) {
            let svcs = get_compose_services(&bin, &ws).await.unwrap_or_default();
            if svcs.iter().any(|s| s.service == "web" && s.state == "running") {
                // Target ONLY the single restored competition file so other active competitions
                // in the database are never overwritten by stale local files.
                let file_arg = format!("--file={target_name}");
                let (outcome, used_legacy_fallback) = match run_ianseo_backup_cmd(
                    &bin,
                    &ws,
                    &["import", "--force", &file_arg],
                    &secrets,
                )
                .await
                {
                    Ok(out) => (out, false),
                    Err(err) if is_unknown_file_option_error(&err) => {
                        // Older Docker image without `--file=`:
                        // 1) Export all active competitions from MySQL (with `--no-archive` and a
                        //    `pre-restore` snapshot) so no other competition can be overwritten by
                        //    a stale `.ianseo` file on disk.
                        // 2) Re-stage the requested snapshot into `backups/competitions/<target_name>`.
                        // 3) Run `ianseo-backup import --force`.
                        let export_out = run_ianseo_backup_cmd(
                            &bin,
                            &ws,
                            &["export", "--no-archive", "--reason=pre-restore"],
                            &secrets,
                        )
                        .await?;
                        if export_out.lock_busy {
                            (export_out, true)
                        } else {
                            let _ = restore_local_backup_file(&ws, &category, &file_name)
                                .map_err(AppError::validation)?;
                            let import_out = run_ianseo_backup_cmd(
                                &bin,
                                &ws,
                                &["import", "--force"],
                                &secrets,
                            )
                            .await?;
                            (import_out, true)
                        }
                    }
                    Err(err) => return Err(err),
                };
                notice = if outcome.lock_busy {
                    "Archive restaurée sur disque ; une synchronisation tourne déjà, réessayez l'import dans un instant."
                        .to_string()
                } else if used_legacy_fallback {
                    format!(
                        "Version {target_name} restaurée dans Ianseo (copie de sécurité conservée dans l'historique). Pensez à mettre à jour le serveur dans Avancé → Version & serveur pour activer le nouveau moteur de sauvegarde."
                    )
                } else {
                    format!(
                        "Version {target_name} restaurée dans Ianseo (les autres compétitions n'ont pas été touchées et une copie de sécurité a été conservée dans l'historique)."
                    )
                };
            }
        }

        Ok(notice)
    }
    .await;

    match result {
        Ok(notice) => {
            state.finish_operation(None).await;
            build_backup_overview_inner(&state, Some(notice)).await
        }
        Err(err) => {
            state.finish_operation(Some(err.clone())).await;
            Err(err)
        }
    }
}

/// Remove archived competitions, history snapshots, and automatic pre-reset/pre-restore SQL dumps
/// to support RGPD end-of-season cleanup without touching active competitions.
#[tauri::command]
pub async fn purge_archived_backups(
    state: State<'_, AppRuntimeState>,
) -> Result<BackupOverview, AppError> {
    let _guard = state
        .try_begin_operation("purge-backups", "Nettoyage des archives et anciens dumps")
        .await?;

    let result: Result<String, AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let removed = purge_archived_and_safety_dumps(&ws).map_err(AppError::workspace)?;
        if removed == 0 {
            Ok("Aucune archive ni ancien dump de sécurité à nettoyer.".to_string())
        } else {
            Ok(format!(
                "{removed} fichier(s) d'archive et ancien(s) dump(s) supprimé(s). Les compétitions actives ont été conservées."
            ))
        }
    }
    .await;

    match result {
        Ok(notice) => {
            state.finish_operation(None).await;
            build_backup_overview_inner(&state, Some(notice)).await
        }
        Err(err) => {
            state.finish_operation(Some(err.clone())).await;
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn export_sql_dump(
    target_path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<SqlExportResult, AppError> {
    let trimmed = target_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation(
            "Veuillez choisir un emplacement pour enregistrer la sauvegarde SQL.",
        ));
    }

    let _guard = state
        .try_begin_operation("backup-sql", "Sauvegarde complète de la base MySQL")
        .await?;

    let result: Result<SqlExportResult, AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();

        let svcs = get_compose_services(&docker_bin, &ws).await?;
        if !svcs.iter().any(|s| s.service == "db" && s.state == "running") {
            return Err(AppError::validation(
                "La base de données doit être démarrée pour créer une sauvegarde SQL complète.",
            ));
        }

        let target = PathBuf::from(trimmed);
        let size_bytes = run_mysqldump_to_file(SqlDumpOptions {
            docker_bin: &docker_bin,
            workspace_dir: &ws,
            mysql_root_password: &settings.mysql_root_password,
            mysql_database: &settings.mysql_database,
            target_path: &target,
            secrets: &secrets,
        })
        .await?;

        Ok(SqlExportResult {
            path: trimmed.to_string(),
            size_bytes,
        })
    }
    .await;

    match result {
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
pub async fn restore_sql_dump(
    source_path: String,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let src = PathBuf::from(source_path.trim());
    validate_sql_restore_file(&src).map_err(AppError::validation)?;

    let _guard = state
        .try_begin_operation("restore-sql", "Restauration complète de la base MySQL")
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();

        let svcs = get_compose_services(&docker_bin, &ws).await?;
        if !svcs.iter().any(|s| s.service == "db" && s.state == "running") {
            return Err(AppError::validation(
                "Démarrez d'abord Ianseo avant de restaurer une sauvegarde SQL complète.",
            ));
        }

        // Create a mandatory safety SQL dump before overwriting the DB
        emit_progress(
            &app,
            ProgressEvent {
                operation: "restore-sql".to_string(),
                step_index: 1,
                total_steps: 5,
                percent: 20,
                label: "Création d'un point de sécurité avant restauration…".to_string(),
                detail_line: None,
            },
        );
        let safety_path = resolve_backup_dir(&ws).join(format!(
            "pre-restore-{}.sql",
            Utc::now().format("%Y%m%d-%H%M%S")
        ));
        run_mysqldump_to_file(SqlDumpOptions {
            docker_bin: &docker_bin,
            workspace_dir: &ws,
            mysql_root_password: &settings.mysql_root_password,
            mysql_database: &settings.mysql_database,
            target_path: &safety_path,
            secrets: &secrets,
        })
        .await
        .map_err(|err| {
            AppError::workspace(format!(
                "Restauration SQL annulée : impossible de créer la sauvegarde de sécurité préalable ({}).",
                err.message
            ))
        })?;

        emit_progress(
            &app,
            ProgressEvent {
                operation: "restore-sql".to_string(),
                step_index: 3,
                total_steps: 5,
                percent: 55,
                label: "Importation du fichier SQL dans la base de données…".to_string(),
                detail_line: None,
            },
        );
        run_mysql_restore_from_file(SqlRestoreOptions {
            docker_bin: &docker_bin,
            workspace_dir: &ws,
            mysql_root_password: &settings.mysql_root_password,
            mysql_database: &settings.mysql_database,
            source_path: &src,
            secrets: &secrets,
        })
        .await?;

        // Archive pre-restore .ianseo files so web startup import does not resurrect or
        // overwrite competitions from the restored SQL dump.
        let _ = archive_active_competitions_with_prefix(&ws, "pre-sql-restore")
            .map_err(AppError::workspace)?;

        // Restart web so OPcache & Ianseo sync state reflect the restored DB
        emit_progress(
            &app,
            ProgressEvent {
                operation: "restore-sql".to_string(),
                step_index: 4,
                total_steps: 5,
                percent: 80,
                label: "Redémarrage du serveur Ianseo…".to_string(),
                detail_line: None,
            },
        );
        let fallback_port = find_first_free_port(&settings.web_bind_address, 8080);
        let app_clone = app.clone();
        run_compose_streaming(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &["restart", "web"],
                operation: "restore-sql",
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

pub fn normalize_reset_confirmation(input: &str) -> String {
    input
        .trim()
        .to_uppercase()
        .chars()
        .map(|c| match c {
            'É' | 'È' | 'Ê' | 'Ë' => 'E',
            _ => c,
        })
        .collect()
}

/// Reset the Docker stack (`down -v` then `up -d --build --wait`) with mandatory server-side
/// confirmation (`REINITIALISER` / `RÉINITIALISER`, case- and accent-insensitive), mandatory
/// pre-reset safety backup when `backup_before` is true, and clear separation between:
/// - `technical`: wipes Docker volumes only (competitions in `./backups/competitions/` auto-reimport).
/// - `full`: wipes Docker volumes AND moves active `.ianseo` files into `backups/archived/reset_<ts>/`.
#[tauri::command]
pub async fn reset_stack(
    mode: String,
    backup_before: bool,
    confirmation_text: String,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<ResetOutcome, AppError> {
    if normalize_reset_confirmation(&confirmation_text) != "REINITIALISER" {
        return Err(AppError::validation(
            "Confirmation refusée : saisissez le mot RÉINITIALISER (avec ou sans accent).",
        ));
    }
    if mode != "technical" && mode != "full" {
        return Err(AppError::validation(
            "Mode de réinitialisation inconnu (technical ou full attendu).",
        ));
    }

    let _guard = state
        .try_begin_operation("reset", "Réinitialisation du serveur Ianseo")
        .await?;

    let result: Result<(Option<String>, Option<String>), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();

        let mut safety_note: Option<String> = None;

        if backup_before {
            emit_progress(
                &app,
                ProgressEvent {
                    operation: "reset".to_string(),
                    step_index: 1,
                    total_steps: 5,
                    percent: 15,
                    label: "Création de la sauvegarde de sécurité avant réinitialisation…"
                        .to_string(),
                    detail_line: None,
                },
            );
            let svcs = get_compose_services(&docker_bin, &ws).await.unwrap_or_default();
            let web_running = svcs.iter().any(|s| s.service == "web" && s.state == "running");
            let db_running = svcs.iter().any(|s| s.service == "db" && s.state == "running");

            let mut parts = Vec::new();
            if web_running {
                let outcome = run_ianseo_backup_cmd(
                    &docker_bin,
                    &ws,
                    &["export", "--reason=pre-reset"],
                    &secrets,
                )
                .await
                .map_err(|err| {
                    AppError::workspace(format!(
                        "Réinitialisation annulée : la sauvegarde préalable des compétitions a échoué ({}).",
                        err.message
                    ))
                })?;
                if outcome.lock_busy {
                    return Err(AppError::validation(
                        "Réinitialisation annulée : une sauvegarde automatique est déjà en cours. Patientez quelques secondes puis réessayez.",
                    ));
                }
                parts.push("compétitions (.ianseo) exportées".to_string());
            }
            if db_running {
                let sql_path = resolve_backup_dir(&ws).join(format!(
                    "pre-reset-{}.sql",
                    Utc::now().format("%Y%m%d-%H%M%S")
                ));
                run_mysqldump_to_file(SqlDumpOptions {
                    docker_bin: &docker_bin,
                    workspace_dir: &ws,
                    mysql_root_password: &settings.mysql_root_password,
                    mysql_database: &settings.mysql_database,
                    target_path: &sql_path,
                    secrets: &secrets,
                })
                .await
                .map_err(|err| {
                    AppError::workspace(format!(
                        "Réinitialisation annulée : la sauvegarde SQL préalable a échoué ({}).",
                        err.message
                    ))
                })?;
                parts.push(format!("dump SQL enregistré ({})", sql_path.display()));
            }
            if !parts.is_empty() {
                safety_note = Some(parts.join(" ; "));
            }
        }

        emit_progress(
            &app,
            ProgressEvent {
                operation: "reset".to_string(),
                step_index: 2,
                total_steps: 5,
                percent: 35,
                label: "Suppression des conteneurs et des volumes Docker…".to_string(),
                detail_line: None,
            },
        );
        let app_down = app.clone();
        run_compose_streaming(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &["down", "-v"],
                operation: "reset",
                configured_port: Some(settings.web_port),
                fallback_port: None,
                secrets: &secrets,
            },
            move |ev| emit_progress(&app_down, ev),
        )
        .await?;

        let archived_dir = if mode == "full" {
            archive_active_competitions_for_reset(&ws)
                .map_err(AppError::workspace)?
                .map(|p| p.display().to_string())
        } else {
            None
        };

        emit_progress(
            &app,
            ProgressEvent {
                operation: "reset".to_string(),
                step_index: 3,
                total_steps: 5,
                percent: 55,
                label: "Reconstruction et redémarrage d'un serveur Ianseo propre…".to_string(),
                detail_line: None,
            },
        );
        let fallback_port = find_first_free_port(&settings.web_bind_address, 8080);
        let app_up = app.clone();
        run_compose_watching_web_logs(
            ComposeRunOptions {
                docker_bin: &docker_bin,
                workspace_dir: &ws,
                args: &["up", "-d", "--build", "--wait", "--wait-timeout", "480"],
                operation: "reset",
                configured_port: Some(settings.web_port),
                fallback_port: Some(fallback_port),
                secrets: &secrets,
            },
            move |ev| emit_progress(&app_up, ev),
        )
        .await?;

        Ok((safety_note, archived_dir))
    }
    .await;

    match result {
        Ok((safety_backup_note, archived_competitions_dir)) => {
            state.finish_operation(None).await;
            Ok(ResetOutcome {
                snapshot: build_dashboard_snapshot(&state).await,
                safety_backup_note,
                archived_competitions_dir,
            })
        }
        Err(err) => {
            state.finish_operation(Some(err.clone())).await;
            Err(err)
        }
    }
}

pub const GITHUB_RELEASES_URL: &str = "https://github.com/Imerpg/ianseo-docker/releases";
pub const UPDATER_ENDPOINT_URL: &str =
    "https://github.com/Imerpg/ianseo-docker/releases/latest/download/latest.json";

pub const APP_UPDATE_PROGRESS_EVENT_NAME: &str = "app-update-progress";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub status: String,
    pub current_version: String,
    pub available_version: Option<String>,
    pub notes: Option<String>,
    pub releases_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateProgressEvent {
    pub version: String,
    pub percent: u8,
    pub stage: String,
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Enable or disable automatic background download and installation of desktop app updates.
#[tauri::command]
pub async fn set_auto_update_enabled(
    enabled: bool,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    {
        let mut prefs = state.preferences.write().await;
        prefs.auto_update_app = enabled;
        save_preferences_to(&preferences_file_path(), &prefs).map_err(AppError::workspace)?;
    }
    Ok(build_dashboard_snapshot(&state).await)
}

/// Resolve the Ed25519 updater public key from `TAURI_UPDATER_PUBKEY` (compile-time env)
/// or fall back to the public key committed in `desktop/src-tauri/tauri.conf.json`.
pub fn effective_updater_pubkey() -> String {
    let from_env = option_env!("TAURI_UPDATER_PUBKEY").unwrap_or("").trim();
    if !from_env.is_empty() {
        return from_env.to_string();
    }
    let raw_cfg = include_str!("../../tauri.conf.json");
    serde_json::from_str::<serde_json::Value>(raw_cfg)
        .ok()
        .and_then(|v| {
            v.get("plugins")?
                .get("updater")?
                .get("pubkey")?
                .as_str()
                .map(|s| s.trim().to_string())
        })
        .unwrap_or_default()
}

/// Check GitHub Releases for a signed desktop application update (silently skipped when
/// no Ed25519 public key is configured or when offline).
#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<AppUpdateInfo, AppError> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let cached = state.pending_app_update.lock().await;
        if let Some(pending) = cached.as_ref() {
            return Ok(AppUpdateInfo {
                status: "ready".to_string(),
                current_version,
                available_version: Some(pending.version.clone()),
                notes: pending.notes.clone(),
                releases_url: GITHUB_RELEASES_URL.to_string(),
            });
        }
    }

    let pubkey = effective_updater_pubkey();

    if pubkey.is_empty() {
        return Ok(AppUpdateInfo {
            status: "unconfigured".to_string(),
            current_version,
            available_version: None,
            notes: None,
            releases_url: GITHUB_RELEASES_URL.to_string(),
        });
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use tauri_plugin_updater::UpdaterExt;

        let endpoint = UPDATER_ENDPOINT_URL.parse().map_err(|e| {
            AppError::workspace(format!("URL de mise à jour invalide : {e}"))
        })?;
        let builder = app
            .updater_builder()
            .pubkey(pubkey)
            .endpoints(vec![endpoint])
            .map_err(|e| AppError::workspace(format!("Configuration de mise à jour invalide : {e}")))?;

        let updater = builder
            .build()
            .map_err(|e| AppError::workspace(format!("Initialisation du module de mise à jour impossible : {e}")))?;

        match updater.check().await {
            Ok(Some(update)) => Ok(AppUpdateInfo {
                status: "available".to_string(),
                current_version,
                available_version: Some(update.version),
                notes: update.body,
                releases_url: GITHUB_RELEASES_URL.to_string(),
            }),
            Ok(None) => Ok(AppUpdateInfo {
                status: "upToDate".to_string(),
                current_version,
                available_version: None,
                notes: None,
                releases_url: GITHUB_RELEASES_URL.to_string(),
            }),
            Err(_) => Ok(AppUpdateInfo {
                status: "offline".to_string(),
                current_version,
                available_version: None,
                notes: None,
                releases_url: GITHUB_RELEASES_URL.to_string(),
            }),
        }
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, state);
        Ok(AppUpdateInfo {
            status: "unconfigured".to_string(),
            current_version,
            available_version: None,
            notes: None,
            releases_url: GITHUB_RELEASES_URL.to_string(),
        })
    }
}

/// Download and cryptographically verify (Ed25519) the latest desktop app update in the
/// background without interrupting the user or Docker containers, caching the verified
/// installer in memory for instant one-click restart application.
#[tauri::command]
pub async fn download_app_update(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<AppUpdateInfo, AppError> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use crate::state::PendingAppUpdate;
        use tauri_plugin_updater::UpdaterExt;

        {
            let cached = state.pending_app_update.lock().await;
            if let Some(pending) = cached.as_ref() {
                return Ok(AppUpdateInfo {
                    status: "ready".to_string(),
                    current_version,
                    available_version: Some(pending.version.clone()),
                    notes: pending.notes.clone(),
                    releases_url: GITHUB_RELEASES_URL.to_string(),
                });
            }
        }

        let pubkey = effective_updater_pubkey();
        if pubkey.is_empty() {
            return Ok(AppUpdateInfo {
                status: "unconfigured".to_string(),
                current_version,
                available_version: None,
                notes: None,
                releases_url: GITHUB_RELEASES_URL.to_string(),
            });
        }

        let endpoint = UPDATER_ENDPOINT_URL.parse().map_err(|e| {
            AppError::workspace(format!("URL de mise à jour invalide : {e}"))
        })?;
        let updater = app
            .updater_builder()
            .pubkey(pubkey)
            .endpoints(vec![endpoint])
            .map_err(|e| AppError::workspace(format!("Configuration updater invalide : {e}")))?
            .build()
            .map_err(|e| AppError::workspace(format!("Initialisation updater impossible : {e}")))?;

        let Some(update) = updater.check().await.map_err(|e| {
            AppError::workspace(format!(
                "Impossible de vérifier la mise à jour sur GitHub : {e}"
            ))
        })?
        else {
            return Ok(AppUpdateInfo {
                status: "upToDate".to_string(),
                current_version,
                available_version: None,
                notes: None,
                releases_url: GITHUB_RELEASES_URL.to_string(),
            });
        };

        let version = update.version.clone();
        let notes = update.body.clone();
        let app_clone = app.clone();
        let version_clone = version.clone();
        let mut downloaded_total: u64 = 0;

        let _ = app.emit(
            APP_UPDATE_PROGRESS_EVENT_NAME,
            AppUpdateProgressEvent {
                version: version.clone(),
                percent: 5,
                stage: "downloading".to_string(),
            },
        );

        let bytes = update
            .download(
                move |chunk_length, total| {
                    downloaded_total = downloaded_total.saturating_add(chunk_length as u64);
                    let pct = total
                        .filter(|&t| t > 0)
                        .map(|t| ((downloaded_total as f64 / t as f64) * 95.0).clamp(5.0, 95.0) as u8)
                        .unwrap_or(50);
                    let _ = app_clone.emit(
                        APP_UPDATE_PROGRESS_EVENT_NAME,
                        AppUpdateProgressEvent {
                            version: version_clone.clone(),
                            percent: pct,
                            stage: "downloading".to_string(),
                        },
                    );
                },
                || {},
            )
            .await
            .map_err(|e| {
                AppError::workspace(format!(
                    "Échec du téléchargement ou de la vérification cryptographique de la mise à jour : {e}"
                ))
            })?;

        *state.pending_app_update.lock().await = Some(PendingAppUpdate {
            version: version.clone(),
            notes: notes.clone(),
            update,
            bytes,
        });

        let _ = app.emit(
            APP_UPDATE_PROGRESS_EVENT_NAME,
            AppUpdateProgressEvent {
                version: version.clone(),
                percent: 100,
                stage: "ready".to_string(),
            },
        );

        Ok(AppUpdateInfo {
            status: "ready".to_string(),
            current_version,
            available_version: Some(version),
            notes,
            releases_url: GITHUB_RELEASES_URL.to_string(),
        })
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, state);
        Ok(AppUpdateInfo {
            status: "unconfigured".to_string(),
            current_version,
            available_version: None,
            notes: None,
            releases_url: GITHUB_RELEASES_URL.to_string(),
        })
    }
}

/// Apply an already downloaded & Ed25519-verified update and restart ONLY the desktop app.
/// Acquires the operation lock so no Docker operation can start or run concurrently.
#[tauri::command]
pub async fn apply_downloaded_app_update(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<(), AppError> {
    let _guard = state
        .try_begin_operation("app-update", "Installation de la mise à jour de l'application")
        .await?;

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let pending = state.pending_app_update.lock().await.take();
        let Some(pending) = pending else {
            let err = AppError::validation("Aucune mise à jour prête à être installée.");
            state.finish_operation(Some(err.clone())).await;
            return Err(err);
        };

        let _ = app.emit(
            APP_UPDATE_PROGRESS_EVENT_NAME,
            AppUpdateProgressEvent {
                version: pending.version.clone(),
                percent: 100,
                stage: "installing".to_string(),
            },
        );

        if let Err(e) = pending.update.install(pending.bytes) {
            let err = AppError::workspace(format!(
                "Échec de l'installation de la mise à jour : {e}"
            ));
            state.finish_operation(Some(err.clone())).await;
            return Err(err);
        }

        state.finish_operation(None).await;
        app.restart();
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = app;
        state.finish_operation(None).await;
        Ok(())
    }
}

/// Download (if not already cached), cryptographically verify (Ed25519), install the desktop
/// update, and restart the app. Never stops running Docker containers.
#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<(), AppError> {
    let pubkey = effective_updater_pubkey();
    if pubkey.is_empty() {
        return Err(AppError::validation(
            "La mise à jour automatique n'est pas configurée dans cette compilation. Téléchargez la nouvelle version depuis GitHub Releases.",
        ));
    }

    let _guard = state
        .try_begin_operation("app-update", "Mise à jour de l'application de bureau")
        .await?;

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let result: Result<bool, AppError> = async {
            // Reuse already downloaded & verified package if present
            if let Some(pending) = state.pending_app_update.lock().await.take() {
                pending.update.install(pending.bytes).map_err(|e| {
                    AppError::workspace(format!(
                        "Échec de l'installation de la mise à jour : {e}"
                    ))
                })?;
                return Ok(true);
            }

            use tauri_plugin_updater::UpdaterExt;

            let endpoint = UPDATER_ENDPOINT_URL.parse().map_err(|e| {
                AppError::workspace(format!("URL de mise à jour invalide : {e}"))
            })?;
            let updater = app
                .updater_builder()
                .pubkey(pubkey)
                .endpoints(vec![endpoint])
                .map_err(|e| AppError::workspace(format!("Configuration updater invalide : {e}")))?
                .build()
                .map_err(|e| AppError::workspace(format!("Initialisation updater impossible : {e}")))?;

            let Some(update) = updater.check().await.map_err(|e| {
                AppError::workspace(format!(
                    "Impossible de vérifier la mise à jour sur GitHub : {e}"
                ))
            })?
            else {
                return Ok(false);
            };

            let app_clone = app.clone();
            let mut downloaded_total: u64 = 0;
            update
                .download_and_install(
                    move |chunk_length, total| {
                        downloaded_total = downloaded_total.saturating_add(chunk_length as u64);
                        let pct = total
                            .filter(|&t| t > 0)
                            .map(|t| ((downloaded_total as f64 / t as f64) * 90.0).min(95.0) as u8)
                            .unwrap_or(50);
                        emit_progress(
                            &app_clone,
                            ProgressEvent {
                                operation: "app-update".to_string(),
                                step_index: 3,
                                total_steps: 5,
                                percent: pct,
                                label: "Téléchargement et vérification cryptographique de la mise à jour…"
                                    .to_string(),
                                detail_line: None,
                            },
                        );
                    },
                    || {},
                )
                .await
                .map_err(|e| {
                    AppError::workspace(format!(
                        "Échec du téléchargement ou de la vérification de la mise à jour : {e}"
                    ))
                })?;

            Ok(true)
        }
        .await;

        match result {
            Ok(should_restart) => {
                state.finish_operation(None).await;
                if should_restart {
                    app.restart();
                }
                Ok(())
            }
            Err(err) => {
                state.finish_operation(Some(err.clone())).await;
                Err(err)
            }
        }
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = app;
        state.finish_operation(None).await;
        Ok(())
    }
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
        .try_begin_operation("rebuild", "Retour arrière de l'environnement serveur")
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

    let canon_ws = fs::canonicalize(&ws).map_err(|e| {
        AppError::workspace(format!("Dossier d'installation inaccessible : {e}"))
    })?;
    let canon_backup = fs::canonicalize(&backup_dir).ok();
    let canon_target = fs::canonicalize(&target).map_err(|e| {
        AppError::workspace(format!("Le dossier demandé est introuvable : {e}"))
    })?;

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

#[cfg(test)]
mod tests {
    use super::{
        effective_updater_pubkey, is_unknown_code_option_error, is_unknown_file_option_error,
        normalize_reset_confirmation, validate_external_url,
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
        assert_eq!(normalize_reset_confirmation("  réinitialiser "), "REINITIALISER");
        assert_eq!(normalize_reset_confirmation("RÉINITIALISER"), "REINITIALISER");
        assert_ne!(normalize_reset_confirmation("RESET"), "REINITIALISER");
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
