use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::backup::{
    archive_active_competitions_with_prefix, parse_ianseo_backup_status,
    parse_ianseo_backup_status_json, purge_archived_and_safety_dumps, restore_local_backup_file,
    scan_local_backups, stage_ianseo_file_for_import, validate_sql_restore_file, BackupOverview,
};
use crate::commands::{
    build_dashboard_snapshot, emit_progress, ensure_docker_ready, resolve_workspace_path,
};
use crate::config::{load_settings_from_workspace, validate_user_file_path};
use crate::docker::{
    check_docker, get_compose_services, locate_docker_binary, run_compose_streaming,
    run_ianseo_backup_cmd, run_mysql_restore_from_file, run_mysqldump_to_file, ComposeRunOptions,
    ProgressEvent, SqlDumpOptions, SqlRestoreOptions,
};
use crate::errors::AppError;
use crate::network::find_first_free_port;
use crate::state::{AppRuntimeState, DashboardSnapshot, OperationKind};
use crate::workspace::resolve_backup_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SqlExportResult {
    pub path: String,
    pub size_bytes: u64,
}

pub(crate) fn is_unknown_file_option_error(err: &AppError) -> bool {
    err.technical_details
        .as_deref()
        .map(|d| {
            let lower = d.to_ascii_lowercase();
            lower.contains("unknown option") && lower.contains("--file=")
        })
        .unwrap_or(false)
}

pub(crate) fn is_unknown_code_option_error(err: &AppError) -> bool {
    err.technical_details
        .as_deref()
        .map(|d| {
            let lower = d.to_ascii_lowercase();
            lower.contains("unknown option") && lower.contains("--code=")
        })
        .unwrap_or(false)
}

fn is_unknown_json_option_error(err: &AppError) -> bool {
    err.technical_details
        .as_deref()
        .map(|d| {
            let lower = d.to_ascii_lowercase();
            lower.contains("unknown option") && lower.contains("--json")
        })
        .unwrap_or(false)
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
            // Prefer structured JSON (`status --json`) and fall back gracefully to tabular `status`
            // on containers built before `--json` was added.
            let status_res =
                match run_ianseo_backup_cmd(&bin, &ws, &["status", "--json"], &secrets).await {
                    Ok(out) => Ok(out),
                    Err(err) if is_unknown_json_option_error(&err) => {
                        run_ianseo_backup_cmd(&bin, &ws, &["status"], &secrets).await
                    }
                    Err(err) => Err(err),
                };

            match status_res {
                Ok(outcome) if outcome.lock_busy => {
                    effective_notice = Some(
                        "Une sauvegarde automatique est actuellement en cours en arrière-plan. Réessayez dans quelques secondes."
                            .to_string(),
                    );
                }
                Ok(outcome) => {
                    live_status = Some(
                        parse_ianseo_backup_status_json(&outcome.output)
                            .unwrap_or_else(|| parse_ianseo_backup_status(&outcome.output)),
                    );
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
    let _guard = state
        .try_begin_operation(OperationKind::BackupExport, &op_label)
        .await?;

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

#[tauri::command]
pub async fn import_competition_file(
    source_path: String,
    state: State<'_, AppRuntimeState>,
) -> Result<BackupOverview, AppError> {
    let source = validate_user_file_path(&source_path, &["ianseo"], "Archive compétition")
        .map_err(AppError::validation)?;

    let _guard = state
        .try_begin_operation(
            OperationKind::BackupImport,
            "Import d'une compétition (.ianseo)",
        )
        .await?;

    let result: Result<String, AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let staged = stage_ianseo_file_for_import(&ws, &source).map_err(AppError::validation)?;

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
        .try_begin_operation(OperationKind::BackupRestore, "Restauration de la sauvegarde")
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
        .try_begin_operation(
            OperationKind::BackupPurge,
            "Nettoyage de l'historique, des archives et anciens dumps",
        )
        .await?;

    let result: Result<String, AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let removed = purge_archived_and_safety_dumps(&ws).map_err(AppError::workspace)?;
        if removed == 0 {
            Ok("Aucun historique, archive ni ancien dump de sécurité à nettoyer.".to_string())
        } else {
            Ok(format!(
                "{removed} fichier(s) d'historique, d'archive et ancien(s) dump(s) supprimé(s). Les compétitions actives ont été conservées."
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
    let target = validate_user_file_path(&target_path, &["sql"], "Sauvegarde SQL")
        .map_err(AppError::validation)?;

    let _guard = state
        .try_begin_operation(
            OperationKind::SqlExport,
            "Sauvegarde complète de la base MySQL",
        )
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
            path: target.display().to_string(),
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
    let src = validate_user_file_path(&source_path, &["sql"], "Restauration SQL")
        .map_err(AppError::validation)?;
    validate_sql_restore_file(&src).map_err(AppError::validation)?;

    let _guard = state
        .try_begin_operation(
            OperationKind::SqlRestore,
            "Restauration complète de la base MySQL",
        )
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
