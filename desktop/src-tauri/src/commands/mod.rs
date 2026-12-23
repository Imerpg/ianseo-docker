use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State};

use crate::config::{
    custom_modules_catalog, generate_strong_password, load_settings_from_workspace,
    save_settings_to_workspace, validate_password_value, write_env_atomic, CustomModuleInfo,
    EnvSettings, DEFAULT_PASSWORD_LEN,
};
use crate::docker::{
    check_docker, cleanup_custom_modules, execute_mysql_password_rotation, get_compose_services,
    has_existing_db_volume, launch_docker_desktop, locate_docker_binary, remove_ianseo_config_inc,
    run_compose_streaming, ComposeRunOptions, DockerDiagnostics, MysqlRotationOptions,
    ProgressEvent,
};
use crate::errors::AppError;
use crate::logs::{build_diagnostic_report, DiagnosticContext, LogEntry, LOG_EVENT_NAME};
use crate::network::{
    check_port, detect_lan_addresses, find_first_free_port, format_ianseo_url,
    recommend_initial_port, PortCheckResult,
};
use crate::state::{compute_lifecycle_state, AppRuntimeState, DashboardSnapshot};
use crate::workspace::{
    default_workspace_dir, deploy_embedded_stack, inspect_workspace, preferences_file_path,
    resolve_compose_project_name, save_preferences_to, validate_existing_workspace,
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
    let embedded_ref = if state.embedded_stack_dir.is_dir() {
        Some(state.embedded_stack_dir.as_path())
    } else {
        None
    };

    let workspace = workspace_path
        .as_deref()
        .map(|p| inspect_workspace(p, embedded_ref));

    let settings = workspace_path
        .as_deref()
        .and_then(|p| load_settings_from_workspace(p).ok())
        .map(|(s, _)| s)
        .unwrap_or_default();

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
        local_url,
        lan_addresses,
        last_error: effective_error,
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
                    if web_running && modules_changed && current.ianseo_modules != "none" {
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
        updated.mysql_password = new_mysql_password;
        updated.mysql_root_password = new_root_password;
        save_settings_to_workspace(&ws, &updated).map_err(AppError::workspace)?;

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
