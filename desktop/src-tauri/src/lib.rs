pub mod backup;
pub mod commands;
pub mod config;
pub mod docker;
pub mod errors;
pub mod logs;
pub mod network;
pub mod state;
pub mod workspace;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{Emitter, Manager};

use crate::state::AppRuntimeState;
use crate::workspace::{load_preferences_from, preferences_file_path};

fn resolve_embedded_stack_dir(app: &tauri::App) -> PathBuf {
    if let Ok(res_dir) = app.path().resource_dir() {
        let candidate = res_dir.join("resources").join("stack");
        if candidate.is_dir() {
            return candidate;
        }
        let direct = res_dir.join("stack");
        if direct.is_dir() {
            return direct;
        }
    }
    // Development fallback when running via `cargo tauri dev`
    let manifest_stack = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("stack");
    if manifest_stack.is_dir() {
        return manifest_stack;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = {
        let mut updater_builder = tauri_plugin_updater::Builder::new();
        if let Some(pubkey) = option_env!("TAURI_UPDATER_PUBKEY").map(str::trim).filter(|k| !k.is_empty()) {
            updater_builder = updater_builder.pubkey(pubkey);
        }
        builder
            .plugin(tauri_plugin_process::init())
            .plugin(updater_builder.build())
    };

    builder
        .setup(|app| {
            let prefs = load_preferences_from(&preferences_file_path());
            let embedded_dir = resolve_embedded_stack_dir(app);
            app.manage(AppRuntimeState::new(prefs, embedded_dir));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app_handle = window.app_handle().clone();
                let state = app_handle.state::<AppRuntimeState>();
                if state.is_closing.load(Ordering::SeqCst) {
                    return;
                }

                let prefs_snapshot = state.preferences.try_read().ok().map(|p| p.clone());
                let should_auto_stop = prefs_snapshot
                    .as_ref()
                    .map(|p| p.stop_docker_on_exit)
                    .unwrap_or(false);
                let custom_path = prefs_snapshot
                    .as_ref()
                    .and_then(|p| p.custom_docker_path.clone());
                let ws_path = prefs_snapshot
                    .as_ref()
                    .and_then(|p| p.workspace_path.as_deref())
                    .map(PathBuf::from);

                if should_auto_stop && !state.is_closing.swap(true, Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = app_handle.emit(
                        "app-closing",
                        "Sauvegarde finale et arrêt sécurisé d'Ianseo en cours…",
                    );
                    tauri::async_runtime::spawn(async move {
                        let _ = tokio::time::timeout(
                            std::time::Duration::from_secs(45),
                            crate::docker::shutdown_managed_docker_on_exit(
                                custom_path.as_deref(),
                                ws_path.as_deref(),
                            ),
                        )
                        .await;
                        app_handle.exit(0);
                    });
                } else if let Some(ws) = ws_path {
                    // Check asynchronously whether Ianseo is currently running so we can ask
                    // the user cleanly instead of silently stopping or surprising them.
                    api.prevent_close();
                    tauri::async_runtime::spawn(async move {
                        let running = if let Some(bin) =
                            crate::docker::locate_docker_binary(custom_path.as_deref())
                        {
                            crate::docker::get_compose_services(&bin, &ws)
                                .await
                                .map(|svcs| svcs.iter().any(|s| s.state == "running"))
                                .unwrap_or(false)
                        } else {
                            false
                        };
                        if running {
                            let _ = app_handle.emit("app-close-requested", true);
                        } else {
                            let st = app_handle.state::<AppRuntimeState>();
                            st.is_closing.store(true, Ordering::SeqCst);
                            app_handle.exit(0);
                        }
                    });
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_default_workspace_dir,
            commands::inspect_workspace_dir,
            commands::check_docker_status,
            commands::launch_docker,
            commands::launch_docker_with_consent,
            commands::set_docker_lifecycle_prefs,
            commands::close_app_now,
            commands::install_docker_automatically,
            commands::fix_docker_linux_permissions,
            commands::check_port_availability,
            commands::recommend_port,
            commands::generate_passwords,
            commands::reveal_database_passwords,
            commands::get_dashboard_snapshot,
            commands::setup_new_workspace,
            commands::adopt_workspace,
            commands::reset_workspace_selection,
            commands::start_stack,
            commands::stop_stack,
            commands::restart_stack,
            commands::apply_port_fix,
            commands::restore_env_backup,
            commands::get_custom_modules_catalog,
            commands::save_env_settings,
            commands::rotate_database_passwords,
            commands::start_log_stream,
            commands::stop_log_stream,
            commands::get_buffered_logs,
            commands::clear_buffered_logs,
            commands::export_diagnostic_report,
            commands::toggle_offline_mode,
            commands::update_ianseo_now,
            commands::rebuild_server_stack,
            commands::reinstall_ianseo_version,
            commands::get_backup_overview,
            commands::run_competition_export,
            commands::import_competition_file,
            commands::restore_competition_snapshot,
            commands::purge_archived_backups,
            commands::export_sql_dump,
            commands::restore_sql_dump,
            commands::reset_stack,
            commands::get_app_version,
            commands::check_app_update,
            commands::download_app_update,
            commands::apply_downloaded_app_update,
            commands::install_app_update,
            commands::set_auto_update_enabled,
            commands::get_stack_backups,
            commands::rollback_server_stack,
            commands::open_external_url,
            commands::open_workspace_folder,
            commands::get_uninstall_capabilities,
            commands::uninstall_ianseo_environment,
            commands::launch_app_uninstaller,
        ])
        .run(tauri::generate_context!())
        .expect("erreur lors du lancement de l'application Ianseo Docker");
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use std::path::Path;

    #[test]
    fn tauri_conf_contains_valid_updater_plugin_config() {
        let raw = include_str!("../tauri.conf.json");
        let parsed: serde_json::Value =
            serde_json::from_str(raw).expect("tauri.conf.json must be valid JSON");
        let updater_val = parsed
            .pointer("/plugins/updater")
            .cloned()
            .expect("plugins.updater must be present in tauri.conf.json");
        let cfg: tauri_plugin_updater::Config = serde_json::from_value(updater_val)
            .expect("plugins.updater must deserialize into tauri_plugin_updater::Config");
        assert!(
            !cfg.endpoints.is_empty(),
            "plugins.updater.endpoints should configure the GitHub Releases manifest URL"
        );
        assert!(
            !cfg.pubkey.trim().is_empty(),
            "plugins.updater.pubkey must be embedded in tauri.conf.json so signed updates work in all builds"
        );
    }

    #[test]
    fn tauri_conf_wires_windows_nsis_uninstall_hooks_and_script() {
        let raw = include_str!("../tauri.conf.json");
        let parsed: serde_json::Value =
            serde_json::from_str(raw).expect("tauri.conf.json must be valid JSON");
        let hooks = parsed
            .pointer("/bundle/windows/nsis/installerHooks")
            .and_then(|v| v.as_str())
            .expect("bundle.windows.nsis.installerHooks must be configured");
        assert_eq!(hooks, "./windows/hooks.nsh");

        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(
            manifest_dir.join("windows/hooks.nsh").is_file(),
            "NSIS hooks file must exist on disk"
        );
        assert!(
            manifest_dir
                .join("resources/scripts/uninstall-docker.ps1")
                .is_file(),
            "Windows Docker uninstall PowerShell script must exist on disk"
        );

        let resources = parsed
            .pointer("/bundle/resources")
            .and_then(|v| v.as_array())
            .expect("bundle.resources array must exist");
        assert!(
            resources
                .iter()
                .any(|r| r.as_str() == Some("resources/scripts/uninstall-docker.ps1")),
            "bundle.resources must include resources/scripts/uninstall-docker.ps1"
        );
    }

    #[test]
    fn default_capability_includes_opener_default_url_scope() {
        let raw = include_str!("../capabilities/default.json");
        let parsed: serde_json::Value =
            serde_json::from_str(raw).expect("capabilities/default.json must be valid JSON");
        let perms = parsed
            .get("permissions")
            .and_then(|v| v.as_array())
            .expect("permissions array must exist");
        assert!(
            perms.iter().any(|p| p.as_str() == Some("opener:default")),
            "capabilities/default.json must include opener:default so http/https links work"
        );
    }
}
