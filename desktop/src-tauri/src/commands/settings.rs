use serde::{Deserialize, Serialize};
use std::fs;
use tauri::{AppHandle, State};

use crate::commands::{
    build_dashboard_snapshot, emit_progress, ensure_docker_ready, resolve_workspace_path,
};
use crate::config::{
    custom_modules_catalog, generate_strong_password, load_settings_from_workspace,
    save_settings_to_workspace, validate_password_value, write_env_atomic, CustomModuleInfo,
    EnvSettings, DEFAULT_PASSWORD_LEN,
};
use crate::docker::{
    check_docker, cleanup_custom_modules, execute_mysql_password_rotation, get_compose_services,
    has_existing_db_volume, locate_docker_binary, remove_ianseo_config_inc, run_compose_streaming,
    ComposeRunOptions, MysqlRotationOptions, ProgressEvent,
};
use crate::errors::AppError;
use crate::network::{check_port, find_first_free_port};
use crate::state::{AppRuntimeState, DashboardSnapshot, OperationKind};
use crate::workspace::resolve_compose_project_name;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedPasswords {
    pub mysql_password: String,
    pub mysql_root_password: String,
}

#[tauri::command]
pub fn generate_passwords() -> GeneratedPasswords {
    GeneratedPasswords {
        mysql_password: generate_strong_password(DEFAULT_PASSWORD_LEN),
        mysql_root_password: generate_strong_password(DEFAULT_PASSWORD_LEN),
    }
}

/// Reveal the current MySQL credentials from `.env` ONLY on explicit user action (show/copy),
/// keeping routine `DashboardSnapshot` payloads redacted.
#[tauri::command]
pub async fn reveal_database_passwords(
    state: State<'_, AppRuntimeState>,
) -> Result<GeneratedPasswords, AppError> {
    let ws = resolve_workspace_path(&state).await?;
    let (settings, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;
    Ok(GeneratedPasswords {
        mysql_password: settings.mysql_password,
        mysql_root_password: settings.mysql_root_password,
    })
}

#[tauri::command]
pub fn get_custom_modules_catalog() -> Vec<CustomModuleInfo> {
    custom_modules_catalog()
}

/// One-click remediation when `.env` credentials were changed out of sync with MySQL.
#[tauri::command]
pub async fn restore_env_backup(
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation(OperationKind::Settings, "Restauration de la configuration .env")
        .await?;

    let result: Result<(), AppError> = async {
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

/// Save `.env` settings losslessly and optionally apply them immediately via `docker compose up -d`.
/// Protects MySQL credentials once `db_volume` exists, preserves redacted secrets, and cleans up
/// `Modules/Custom` when changing or disabling `IANSEO_MODULES`.
#[tauri::command]
pub async fn save_env_settings(
    mut settings: EnvSettings,
    apply_now: bool,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<DashboardSnapshot, AppError> {
    let _guard = state
        .try_begin_operation(OperationKind::Settings, "Enregistrement des réglages")
        .await?;

    let result: Result<(), AppError> = async {
        let ws = resolve_workspace_path(&state).await?;
        let (current, _) = load_settings_from_workspace(&ws).map_err(AppError::workspace)?;

        // Re-hydrate any unchanged secrets sent back as MASKED_SECRET before validating or comparing.
        settings.resolve_masked_secrets(&current);
        settings.validate().map_err(AppError::validation)?;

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
                                label: "Nettoyage des anciens modules complémentaires…"
                                    .to_string(),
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
    validate_password_value(
        "Le nouveau mot de passe applicatif MySQL",
        &new_mysql_password,
    )
    .map_err(AppError::validation)?;
    validate_password_value(
        "Le nouveau mot de passe administrateur MySQL",
        &new_root_password,
    )
    .map_err(AppError::validation)?;

    let _guard = state
        .try_begin_operation(
            OperationKind::RotatePasswords,
            "Changement sécurisé des mots de passe",
        )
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
