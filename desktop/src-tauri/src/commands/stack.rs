use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::backup::archive_active_competitions_for_reset;
use crate::commands::{
    build_dashboard_snapshot, emit_progress, ensure_docker_ready, resolve_workspace_path,
};
use crate::config::{load_settings_from_workspace, save_settings_to_workspace};
use crate::docker::{
    check_docker, check_ianseo_release_reachable, get_compose_services, locate_docker_binary,
    remove_named_volume, run_compose_streaming, run_compose_watching_web_logs,
    run_ianseo_backup_cmd, run_mysqldump_to_file, ComposeRunOptions, ProgressEvent, SqlDumpOptions,
};
use crate::errors::AppError;
use crate::network::{check_port, find_first_free_port};
use crate::state::{AppRuntimeState, DashboardSnapshot, OperationKind};
use crate::workspace::{
    deploy_embedded_stack, preferences_file_path, resolve_backup_dir,
    resolve_compose_project_name, save_preferences_to,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetOutcome {
    pub snapshot: DashboardSnapshot,
    pub safety_backup_note: Option<String>,
    pub archived_competitions_dir: Option<String>,
}

async fn run_start_stack_locked(
    app: &AppHandle,
    state: &AppRuntimeState,
    override_port: Option<u16>,
) -> Result<(), AppError> {
    let ws = resolve_workspace_path(state).await?;
    let docker_bin = ensure_docker_ready(state).await?;
    let (mut settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
    if let Some(port) = override_port {
        settings.web_port = port;
        save_settings_to_workspace(&ws, &settings).map_err(AppError::workspace)?;
    }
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
        app,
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

#[tauri::command]
pub async fn start_stack(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation(OperationKind::Build, "Démarrage d'Ianseo")
        .await?;

    match run_start_stack_locked(&app, &state, None).await {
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
/// Acquires the operation lock BEFORE mutating `.env` to avoid concurrent `.env` races.
#[tauri::command]
pub async fn apply_port_fix(
    new_port: u16,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation(
            OperationKind::Build,
            "Changement de port et démarrage d'Ianseo",
        )
        .await?;

    match run_start_stack_locked(&app, &state, Some(new_port)).await {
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
        .try_begin_operation(OperationKind::Stop, "Arrêt d'Ianseo et sauvegarde finale")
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
        .try_begin_operation(OperationKind::Restart, "Redémarrage d'Ianseo")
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

/// Toggle offline/frozen mode (`IANSEO_AUTO_UPDATE=0` vs `1`), saving `.env` and applying
/// immediately if containers are running.
#[tauri::command]
pub async fn toggle_offline_mode(
    offline: bool,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation(OperationKind::Settings, "Modification du mode hors-ligne")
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
        .try_begin_operation(
            OperationKind::Update,
            "Mise à jour d'Ianseo vers la dernière version",
        )
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (original_settings, _) =
            load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = original_settings.secret_values();

        // Mandatory pre-update safety export if web is currently running
        let svcs = get_compose_services(&docker_bin, &ws)
            .await
            .unwrap_or_default();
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
        .try_begin_operation(
            OperationKind::Build,
            "Mise à jour de l'environnement serveur",
        )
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
            *state.workspace_hash_cache.write().await = None;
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
        .try_begin_operation(
            OperationKind::Update,
            "Installation de la version d'Ianseo choisie",
        )
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let docker_bin = ensure_docker_ready(&state).await?;
        let (mut settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
        let secrets = settings.secret_values();
        let project_name = resolve_compose_project_name(&ws);

        let svcs = get_compose_services(&docker_bin, &ws)
            .await
            .unwrap_or_default();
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

        // Clear any stale pinned SHA-256 when switching to a different archive version
        if settings.ianseo_version != trimmed_ver {
            settings.ianseo_zip_sha256.clear();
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
        .try_begin_operation(OperationKind::Reset, "Réinitialisation du serveur Ianseo")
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
            let svcs = get_compose_services(&docker_bin, &ws)
                .await
                .unwrap_or_default();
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
