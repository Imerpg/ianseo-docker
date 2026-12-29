use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{build_dashboard_snapshot, emit_progress, resolve_workspace_path};
use crate::config::load_settings_from_workspace;
use crate::docker::{
    check_docker, detect_uninstall_capabilities, find_windows_app_uninstaller,
    fix_linux_docker_permissions, get_compose_services, install_and_start_docker,
    launch_docker_desktop, locate_docker_binary, run_compose_streaming, run_ianseo_backup_cmd,
    run_mysqldump_to_file, shutdown_managed_docker_on_exit, uninstall_docker_and_dependencies,
    ComposeRunOptions, DockerDiagnostics, DockerInstallOutcome, ProgressEvent, SqlDumpOptions,
    UninstallCapabilities,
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
pub async fn launch_docker(state: State<'_, AppRuntimeState>) -> Result<(), AppError> {
    let custom = state.preferences.read().await.custom_docker_path.clone();
    launch_docker_desktop(custom.as_deref()).await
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
    let custom = state.preferences.read().await.custom_docker_path.clone();
    launch_docker_desktop(custom.as_deref()).await?;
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallOutcome {
    pub snapshot: DashboardSnapshot,
    pub stack_removed: bool,
    pub docker_removed: bool,
    pub safety_backup_note: Option<String>,
    pub preserved_backup_dir: Option<String>,
    pub launcher_uninstaller_available: bool,
    pub next_steps: String,
    pub warnings: Vec<String>,
}

pub fn normalize_uninstall_confirmation(input: &str) -> String {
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

fn resolve_bundled_windows_uninstall_script(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(res_dir) = app.path().resource_dir() {
        let candidate = res_dir
            .join("resources")
            .join("scripts")
            .join("uninstall-docker.ps1");
        if candidate.is_file() {
            return Some(candidate);
        }
        let direct = res_dir.join("scripts").join("uninstall-docker.ps1");
        if direct.is_file() {
            return Some(direct);
        }
    }
    let dev_candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("scripts")
        .join("uninstall-docker.ps1");
    if dev_candidate.is_file() {
        return Some(dev_candidate);
    }
    None
}

fn uninstall_next_steps_message(
    docker_removed: bool,
    has_windows_uninstaller: bool,
) -> String {
    if cfg!(target_os = "windows") {
        if has_windows_uninstaller {
            if docker_removed {
                "La stack Ianseo et Docker Desktop ont été supprimés (vos sauvegardes dans backups/ sont conservées). Cliquez sur « Lancer le désinstalleur Windows » pour retirer le launcher Ianseo Docker.".to_string()
            } else {
                "Les conteneurs, volumes et images Ianseo ont été supprimés (Docker et backups/ sont conservés). Cliquez sur « Lancer le désinstalleur Windows » pour retirer le launcher Ianseo Docker.".to_string()
            }
        } else {
            "Nettoyage terminé (vos sauvegardes dans backups/ sont conservées). Vous pouvez maintenant désinstaller le launcher depuis Paramètres Windows → Applications.".to_string()
        }
    } else if cfg!(target_os = "macos") {
        if docker_removed {
            "La stack Ianseo a été supprimée et Docker Desktop fermé (backups/ conservé). Déplacez Ianseo Docker.app (et Docker.app si souhaité) vers la Corbeille.".to_string()
        } else {
            "Les conteneurs, volumes et images Ianseo ont été supprimés (Docker et backups/ sont conservés). Déplacez Ianseo Docker.app vers la Corbeille pour finir la désinstallation.".to_string()
        }
    } else if docker_removed {
        "La stack Ianseo, Docker Engine et ses dépendances ont été supprimés (vos sauvegardes dans backups/ sont conservées). Pour retirer le paquet du launcher : sudo apt remove ianseo-docker-desktop (ou supprimez votre fichier .AppImage).".to_string()
    } else {
        "Les conteneurs, volumes et images Ianseo ont été supprimés (Docker et backups/ sont conservés). Pour retirer le paquet du launcher : sudo apt remove ianseo-docker-desktop (ou supprimez votre fichier .AppImage).".to_string()
    }
}

#[tauri::command]
pub fn get_uninstall_capabilities() -> UninstallCapabilities {
    detect_uninstall_capabilities()
}

/// Cleanly remove Ianseo Docker containers/volumes/images and optionally uninstall Docker and
/// all its dependencies (Windows Docker Desktop + WSL Docker distros, or Linux Docker Engine
/// packages + `/var/lib/docker`), while ALWAYS preserving the user's `backups/` folder.
#[tauri::command]
pub async fn uninstall_ianseo_environment(
    backup_before: bool,
    remove_docker_and_deps: bool,
    confirmation_text: String,
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<UninstallOutcome, AppError> {
    if normalize_uninstall_confirmation(&confirmation_text) != "DESINSTALLER" {
        return Err(AppError::validation(
            "Confirmation refusée : saisissez le mot DÉSINSTALLER (avec ou sans accent).",
        ));
    }

    let _guard = state
        .try_begin_operation(
            OperationKind::Uninstall,
            if remove_docker_and_deps {
                "Désinstallation d'Ianseo, de Docker et des dépendances"
            } else {
                "Nettoyage de l'environnement Ianseo"
            },
        )
        .await?;

    struct WorkResult {
        stack_removed: bool,
        docker_removed: bool,
        safety_backup_note: Option<String>,
        preserved_backup_dir: Option<String>,
        warnings: Vec<String>,
    }

    let result: Result<WorkResult, AppError> = async {
        let prefs = state.preferences.read().await.clone();
        let ws_path = prefs.workspace_path.as_deref().map(PathBuf::from);
        let preserved_backup_dir = ws_path
            .as_deref()
            .map(|p| resolve_backup_dir(p).display().to_string());

        let mut warnings = Vec::new();
        let mut safety_note: Option<String> = None;
        let mut stack_removed = false;

        let docker_diag = check_docker(prefs.custom_docker_path.as_deref()).await;
        let docker_bin = locate_docker_binary(prefs.custom_docker_path.as_deref());

        if let (Some(ws), Some(bin)) = (ws_path.as_deref(), docker_bin.as_deref()) {
            if ws.join("docker-compose.yml").is_file()
                && docker_diag.daemon_running
                && docker_diag.compose_v2_available
            {
                let settings = load_settings_from_workspace(ws)
                    .map(|(s, _)| s)
                    .unwrap_or_default();
                let secrets = settings.secret_values();

                if backup_before {
                    emit_progress(
                        &app,
                        ProgressEvent {
                            operation: "uninstall".to_string(),
                            step_index: 1,
                            total_steps: 4,
                            percent: 15,
                            label: "Sauvegarde de sécurité avant désinstallation…".to_string(),
                            detail_line: None,
                        },
                    );
                    let svcs = get_compose_services(bin, ws).await.unwrap_or_default();
                    let web_running = svcs
                        .iter()
                        .any(|s| s.service == "web" && s.state == "running");
                    let db_running = svcs
                        .iter()
                        .any(|s| s.service == "db" && s.state == "running");

                    let mut parts = Vec::new();
                    if web_running {
                        let outcome = run_ianseo_backup_cmd(
                            bin,
                            ws,
                            &["export", "--reason=pre-uninstall"],
                            &secrets,
                        )
                        .await
                        .map_err(|err| {
                            AppError::workspace(format!(
                                "Désinstallation annulée : la sauvegarde préalable des compétitions a échoué ({}).",
                                err.message
                            ))
                        })?;
                        if outcome.lock_busy {
                            return Err(AppError::validation(
                                "Désinstallation annulée : une sauvegarde automatique est déjà en cours. Patientez quelques secondes puis réessayez.",
                            ));
                        }
                        parts.push("compétitions (.ianseo) exportées".to_string());
                    }
                    if db_running {
                        let sql_path = resolve_backup_dir(ws).join(format!(
                            "pre-uninstall-{}.sql",
                            Utc::now().format("%Y%m%d-%H%M%S")
                        ));
                        run_mysqldump_to_file(SqlDumpOptions {
                            docker_bin: bin,
                            workspace_dir: ws,
                            mysql_root_password: &settings.mysql_root_password,
                            mysql_database: &settings.mysql_database,
                            target_path: &sql_path,
                            secrets: &secrets,
                        })
                        .await
                        .map_err(|err| {
                            AppError::workspace(format!(
                                "Désinstallation annulée : la sauvegarde SQL préalable a échoué ({}).",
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
                        operation: "uninstall".to_string(),
                        step_index: 2,
                        total_steps: 4,
                        percent: 38,
                        label: "Suppression des conteneurs, volumes et images Docker d'Ianseo…"
                            .to_string(),
                        detail_line: None,
                    },
                );

                let app_down = app.clone();
                match run_compose_streaming(
                    ComposeRunOptions {
                        docker_bin: bin,
                        workspace_dir: ws,
                        args: &["down", "-v", "--rmi", "all", "--remove-orphans"],
                        operation: "uninstall",
                        configured_port: Some(settings.web_port),
                        fallback_port: None,
                        secrets: &secrets,
                    },
                    move |ev| emit_progress(&app_down, ev),
                )
                .await
                {
                    Ok(_) => {
                        stack_removed = true;
                    }
                    Err(err) => {
                        if remove_docker_and_deps {
                            warnings.push(format!(
                                "Nettoyage Docker Compose partiel ({}) — poursuite de la suppression complète de Docker.",
                                err.message
                            ));
                        } else {
                            return Err(err);
                        }
                    }
                }
            } else if !docker_diag.docker_found {
                warnings.push("Docker n'est pas installé sur cet ordinateur.".to_string());
            } else if !docker_diag.daemon_running {
                warnings.push(
                    "Le moteur Docker n'était pas démarré : les conteneurs Ianseo n'ont pas pu être arrêtés individuellement."
                        .to_string(),
                );
            }
        }

        let mut docker_removed = false;
        if remove_docker_and_deps {
            let script_path = resolve_bundled_windows_uninstall_script(&app);
            let app_docker = app.clone();
            let extra_warnings = uninstall_docker_and_dependencies(
                ws_path.as_deref(),
                script_path.as_deref(),
                move |ev| emit_progress(&app_docker, ev),
            )
            .await?;
            warnings.extend(extra_warnings);
            docker_removed = !cfg!(target_os = "macos");
        } else {
            emit_progress(
                &app,
                ProgressEvent {
                    operation: "uninstall".to_string(),
                    step_index: 4,
                    total_steps: 4,
                    percent: 100,
                    label: "Nettoyage de l'environnement Ianseo terminé.".to_string(),
                    detail_line: None,
                },
            );
        }

        Ok(WorkResult {
            stack_removed,
            docker_removed,
            safety_backup_note: safety_note,
            preserved_backup_dir,
            warnings,
        })
    }
    .await;

    *state.docker_static_cache.write().await = None;

    match result {
        Ok(work) => {
            state.finish_operation(None).await;
            let has_win_uninstaller = find_windows_app_uninstaller().is_some();
            let next_steps =
                uninstall_next_steps_message(work.docker_removed, has_win_uninstaller);
            Ok(UninstallOutcome {
                snapshot: build_dashboard_snapshot(&state).await,
                stack_removed: work.stack_removed,
                docker_removed: work.docker_removed,
                safety_backup_note: work.safety_backup_note,
                preserved_backup_dir: work.preserved_backup_dir,
                launcher_uninstaller_available: has_win_uninstaller,
                next_steps,
                warnings: work.warnings,
            })
        }
        Err(err) => {
            state.finish_operation(Some(err.clone())).await;
            Err(err)
        }
    }
}

/// Launch the Windows NSIS uninstaller (`uninstall.exe`) and exit the app cleanly so Windows can
/// remove the launcher binary without a "file in use" dialog.
#[tauri::command]
pub async fn launch_app_uninstaller(
    app: AppHandle,
    state: State<'_, AppRuntimeState>,
) -> Result<(), AppError> {
    #[cfg(target_os = "windows")]
    {
        let uninstaller = find_windows_app_uninstaller().ok_or_else(|| {
            AppError::workspace(
                "Le désinstalleur Windows (uninstall.exe) est introuvable à côté de l'application. Désinstallez Ianseo Docker depuis Paramètres Windows → Applications.",
            )
        })?;
        std::process::Command::new(&uninstaller)
            .spawn()
            .map_err(|e| {
                AppError::workspace(format!(
                    "Impossible de lancer le désinstalleur Windows : {e}"
                ))
            })?;
        state.is_closing.store(true, Ordering::SeqCst);
        app.exit(0);
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, state);
        Err(AppError::validation(
            "Le désinstalleur automatique du launcher n'est disponible que sur Windows. Sur Linux, exécutez « sudo apt remove ianseo-docker-desktop » (ou supprimez le fichier .AppImage).",
        ))
    }
}

