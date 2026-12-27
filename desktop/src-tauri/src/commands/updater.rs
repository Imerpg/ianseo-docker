use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::commands::{build_dashboard_snapshot, emit_progress};
use crate::docker::ProgressEvent;
use crate::errors::AppError;
use crate::state::{AppRuntimeState, DashboardSnapshot, OperationKind};
use crate::workspace::{preferences_file_path, save_preferences_to};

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

        let endpoint = UPDATER_ENDPOINT_URL
            .parse()
            .map_err(|e| AppError::workspace(format!("URL de mise à jour invalide : {e}")))?;
        let builder = app
            .updater_builder()
            .pubkey(pubkey)
            .endpoints(vec![endpoint])
            .map_err(|e| {
                AppError::workspace(format!("Configuration de mise à jour invalide : {e}"))
            })?;

        let updater = builder.build().map_err(|e| {
            AppError::workspace(format!(
                "Initialisation du module de mise à jour impossible : {e}"
            ))
        })?;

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

        let endpoint = UPDATER_ENDPOINT_URL
            .parse()
            .map_err(|e| AppError::workspace(format!("URL de mise à jour invalide : {e}")))?;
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
                        .map(|t| {
                            ((downloaded_total as f64 / t as f64) * 95.0).clamp(5.0, 95.0) as u8
                        })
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
        .try_begin_operation(
            OperationKind::AppUpdate,
            "Installation de la mise à jour de l'application",
        )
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
        .try_begin_operation(
            OperationKind::AppUpdate,
            "Mise à jour de l'application de bureau",
        )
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

            let endpoint = UPDATER_ENDPOINT_URL
                .parse()
                .map_err(|e| AppError::workspace(format!("URL de mise à jour invalide : {e}")))?;
            let updater = app
                .updater_builder()
                .pubkey(pubkey)
                .endpoints(vec![endpoint])
                .map_err(|e| AppError::workspace(format!("Configuration updater invalide : {e}")))?
                .build()
                .map_err(|e| {
                    AppError::workspace(format!("Initialisation updater impossible : {e}"))
                })?;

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
