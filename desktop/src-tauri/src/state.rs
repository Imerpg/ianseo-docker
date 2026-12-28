use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};

use crate::config::{EnvSettings, SecurityWarnings};
use crate::docker::{CachedDockerStatic, DockerDiagnostics, ServiceStatus};
use crate::errors::AppError;
use crate::logs::{LogBuffer, LogStreamManager};
use crate::network::LanAddress;
use crate::workspace::{AppPreferences, StackHashCacheEntry, WorkspaceInspection};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum StackLifecycleState {
    Unconfigured,
    DockerUnavailable,
    Stopped,
    Building,
    Starting,
    Updating,
    Healthy,
    Degraded,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum OperationKind {
    Build,
    Start,
    Stop,
    Restart,
    Update,
    Settings,
    BackupExport,
    BackupImport,
    BackupRestore,
    BackupPurge,
    SqlExport,
    SqlRestore,
    Reset,
    RotatePasswords,
    AppUpdate,
    DockerInstall,
    SwitchWorkspace,
    Uninstall,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveOperation {
    pub kind: OperationKind,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardSnapshot {
    pub lifecycle: StackLifecycleState,
    pub active_operation: Option<ActiveOperation>,
    pub workspace: Option<WorkspaceInspection>,
    pub settings: EnvSettings,
    pub security_warnings: SecurityWarnings,
    pub docker: DockerDiagnostics,
    pub services: Vec<ServiceStatus>,
    pub has_existing_db_volume: bool,
    pub backup_dir: String,
    pub local_url: String,
    pub lan_addresses: Vec<LanAddress>,
    pub last_error: Option<AppError>,
    pub auto_update_app: bool,
    pub auto_start_docker_consent: bool,
    pub stop_docker_on_exit: bool,
}

/// Derive the unified lifecycle state from Docker health, active operations, and Compose services.
pub fn compute_lifecycle_state(
    has_workspace: bool,
    docker: &DockerDiagnostics,
    active_op: Option<&ActiveOperation>,
    services: &[ServiceStatus],
    has_error: bool,
) -> StackLifecycleState {
    if !has_workspace {
        return StackLifecycleState::Unconfigured;
    }
    if !docker.docker_found || !docker.daemon_running || !docker.compose_v2_available {
        return StackLifecycleState::DockerUnavailable;
    }
    if let Some(op) = active_op {
        match op.kind {
            OperationKind::Build => return StackLifecycleState::Building,
            OperationKind::Update => return StackLifecycleState::Updating,
            OperationKind::BackupExport
            | OperationKind::BackupImport
            | OperationKind::BackupRestore
            | OperationKind::BackupPurge
            | OperationKind::SqlExport
            | OperationKind::SqlRestore => {
                // Background data operation: keep reflecting real container health so the
                // dashboard does not flip a running server back to "Préparation d'Ianseo…".
            }
            OperationKind::Start
            | OperationKind::Stop
            | OperationKind::Restart
            | OperationKind::Settings
            | OperationKind::Reset
            | OperationKind::RotatePasswords
            | OperationKind::AppUpdate
            | OperationKind::DockerInstall
            | OperationKind::SwitchWorkspace
            | OperationKind::Uninstall => return StackLifecycleState::Starting,
        }
    }

    let web = services.iter().find(|s| s.service == "web");
    let db = services.iter().find(|s| s.service == "db");

    match (web, db) {
        (None, None) => {
            if has_error {
                StackLifecycleState::Error
            } else {
                StackLifecycleState::Stopped
            }
        }
        (Some(w), Some(d))
            if w.state == "running"
                && d.state == "running"
                && w.health == "healthy"
                && d.health == "healthy" =>
        {
            StackLifecycleState::Healthy
        }
        (Some(w), Some(d))
            if w.state == "running"
                && d.state == "running"
                && (w.health == "starting"
                    || d.health == "starting"
                    || w.health.is_empty()
                    || d.health.is_empty()) =>
        {
            StackLifecycleState::Starting
        }
        _ => {
            let any_running = services.iter().any(|s| s.state == "running");
            let any_unhealthy = services.iter().any(|s| s.health == "unhealthy");
            if any_unhealthy {
                StackLifecycleState::Error
            } else if any_running {
                StackLifecycleState::Degraded
            } else if has_error {
                StackLifecycleState::Error
            } else {
                StackLifecycleState::Stopped
            }
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub struct PendingAppUpdate {
    pub version: String,
    pub notes: Option<String>,
    pub update: tauri_plugin_updater::Update,
    pub bytes: Vec<u8>,
}

pub struct AppRuntimeState {
    pub preferences: RwLock<AppPreferences>,
    pub embedded_stack_dir: PathBuf,
    pub embedded_stack_hash: Option<String>,
    pub active_operation: RwLock<Option<ActiveOperation>>,
    pub last_error: RwLock<Option<AppError>>,
    /// Serializes all mutating lifecycle operations (`start`, `stop`, `restart`, etc.).
    pub operation_lock: Arc<Mutex<()>>,
    pub log_buffer: Arc<RwLock<LogBuffer>>,
    pub log_stream: LogStreamManager,
    pub docker_static_cache: RwLock<Option<CachedDockerStatic>>,
    pub workspace_hash_cache: RwLock<Option<StackHashCacheEntry>>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub pending_app_update: Mutex<Option<PendingAppUpdate>>,
    /// Guard so the close-window shutdown hook runs at most once.
    pub is_closing: Arc<AtomicBool>,
}

impl AppRuntimeState {
    pub fn new(preferences: AppPreferences, embedded_stack_dir: PathBuf) -> Self {
        let embedded_stack_hash = if embedded_stack_dir.is_dir() {
            crate::workspace::compute_stack_hash(&embedded_stack_dir).ok()
        } else {
            None
        };
        Self {
            preferences: RwLock::new(preferences),
            embedded_stack_dir,
            embedded_stack_hash,
            active_operation: RwLock::new(None),
            last_error: RwLock::new(None),
            operation_lock: Arc::new(Mutex::new(())),
            log_buffer: Arc::new(RwLock::new(LogBuffer::default())),
            log_stream: LogStreamManager::default(),
            docker_static_cache: RwLock::new(None),
            workspace_hash_cache: RwLock::new(None),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            pending_app_update: Mutex::new(None),
            is_closing: Arc::new(AtomicBool::new(false)),
        }
    }

    pub async fn try_begin_operation(
        &self,
        kind: OperationKind,
        label: &str,
    ) -> Result<tokio::sync::OwnedMutexGuard<()>, AppError> {
        let guard = match self.operation_lock.clone().try_lock_owned() {
            Ok(g) => g,
            Err(_) => {
                let current = self
                    .active_operation
                    .read()
                    .await
                    .as_ref()
                    .map(|op| op.label.clone())
                    .unwrap_or_else(|| "opération système".to_string());
                return Err(AppError::operation_in_progress(&current));
            }
        };

        *self.active_operation.write().await = Some(ActiveOperation {
            kind,
            label: label.to_string(),
        });
        *self.last_error.write().await = None;
        Ok(guard)
    }

    pub async fn finish_operation(&self, err: Option<AppError>) {
        *self.active_operation.write().await = None;
        *self.last_error.write().await = err;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn healthy_docker() -> DockerDiagnostics {
        DockerDiagnostics {
            docker_found: true,
            docker_path: Some("/usr/bin/docker".to_string()),
            daemon_running: true,
            docker_version: Some("27.0".to_string()),
            compose_v2_available: true,
            compose_version: Some("2.29".to_string()),
            os: "linux".to_string(),
            can_launch_desktop: false,
            can_auto_install: true,
            error: None,
        }
    }

    fn svc(service: &str, state: &str, health: &str) -> ServiceStatus {
        ServiceStatus {
            service: service.to_string(),
            container_name: format!("ianseo-{service}-1"),
            state: state.to_string(),
            health: health.to_string(),
            status_text: state.to_string(),
        }
    }

    #[test]
    fn lifecycle_transitions_cover_all_states() {
        let ok_docker = healthy_docker();

        assert_eq!(
            compute_lifecycle_state(false, &ok_docker, None, &[], false),
            StackLifecycleState::Unconfigured
        );

        let mut bad_docker = ok_docker.clone();
        bad_docker.daemon_running = false;
        assert_eq!(
            compute_lifecycle_state(true, &bad_docker, None, &[], false),
            StackLifecycleState::DockerUnavailable
        );

        assert_eq!(
            compute_lifecycle_state(true, &ok_docker, None, &[], false),
            StackLifecycleState::Stopped
        );

        let starting = vec![svc("db", "running", "healthy"), svc("web", "running", "starting")];
        assert_eq!(
            compute_lifecycle_state(true, &ok_docker, None, &starting, false),
            StackLifecycleState::Starting
        );

        let healthy = vec![svc("db", "running", "healthy"), svc("web", "running", "healthy")];
        assert_eq!(
            compute_lifecycle_state(true, &ok_docker, None, &healthy, false),
            StackLifecycleState::Healthy
        );

        for kind in [
            OperationKind::BackupExport,
            OperationKind::BackupImport,
            OperationKind::BackupRestore,
            OperationKind::BackupPurge,
            OperationKind::SqlExport,
            OperationKind::SqlRestore,
        ] {
            let op = ActiveOperation {
                kind,
                label: "Opération de données".to_string(),
            };
            assert_eq!(
                compute_lifecycle_state(true, &ok_docker, Some(&op), &healthy, false),
                StackLifecycleState::Healthy
            );
        }

        let build_op = ActiveOperation {
            kind: OperationKind::Build,
            label: "Reconstruction".to_string(),
        };
        assert_eq!(
            compute_lifecycle_state(true, &ok_docker, Some(&build_op), &healthy, false),
            StackLifecycleState::Building
        );

        let unhealthy = vec![svc("db", "running", "healthy"), svc("web", "running", "unhealthy")];
        assert_eq!(
            compute_lifecycle_state(true, &ok_docker, None, &unhealthy, false),
            StackLifecycleState::Error
        );
    }

    #[tokio::test]
    async fn operation_lock_blocks_concurrent_actions() {
        let state = AppRuntimeState::new(AppPreferences::default(), PathBuf::from("."));
        let guard = state
            .try_begin_operation(OperationKind::Start, "Démarrage d'Ianseo")
            .await
            .unwrap();
        let err = state
            .try_begin_operation(OperationKind::Stop, "Arrêt d'Ianseo")
            .await
            .unwrap_err();
        assert_eq!(err.kind, crate::errors::ErrorKind::OperationInProgress);

        drop(guard);
        state.finish_operation(None).await;
        assert!(state
            .try_begin_operation(OperationKind::Stop, "Arrêt")
            .await
            .is_ok());
    }
}
