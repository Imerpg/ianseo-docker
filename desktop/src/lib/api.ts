import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  AppUpdateInfo,
  AppUpdateProgressEvent,
  BackupOverview,
  CustomModuleInfo,
  DashboardSnapshot,
  DockerDiagnostics,
  DockerInstallOutcome,
  EnvSettings,
  GeneratedPasswords,
  LogEntry,
  PortCheckResult,
  ProgressEvent,
  ResetMode,
  ResetOutcome,
  SqlExportResult,
  StackBackupEntry,
  UninstallCapabilities,
  UninstallOutcome,
  WorkspaceInspection,
} from "./types";

export const PROGRESS_EVENT_NAME = "stack-progress";
export const LOG_EVENT_NAME = "log-entry";
export const APP_UPDATE_PROGRESS_EVENT_NAME = "app-update-progress";
export const APP_CLOSING_EVENT_NAME = "app-closing";
export const APP_CLOSE_REQUESTED_EVENT_NAME = "app-close-requested";

export async function getDefaultWorkspaceDir(): Promise<string> {
  return invoke<string>("get_default_workspace_dir");
}

export async function inspectWorkspaceDir(path: string): Promise<WorkspaceInspection> {
  return invoke<WorkspaceInspection>("inspect_workspace_dir", { path });
}

export async function checkDockerStatus(): Promise<DockerDiagnostics> {
  return invoke<DockerDiagnostics>("check_docker_status");
}

export async function launchDockerDesktop(): Promise<void> {
  return invoke<void>("launch_docker");
}

export async function launchDockerWithConsent(
  rememberConsent: boolean,
): Promise<DockerDiagnostics> {
  return invoke<DockerDiagnostics>("launch_docker_with_consent", { rememberConsent });
}

export async function setDockerLifecyclePrefs(
  autoStartDockerConsent: boolean,
  stopDockerOnExit: boolean,
): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("set_docker_lifecycle_prefs", {
    autoStartDockerConsent,
    stopDockerOnExit,
  });
}

export async function onAppClosing(handler: (message: string) => void): Promise<UnlistenFn> {
  return listen<string>(APP_CLOSING_EVENT_NAME, (ev) => handler(ev.payload));
}

export async function onAppCloseRequested(handler: () => void): Promise<UnlistenFn> {
  return listen(APP_CLOSE_REQUESTED_EVENT_NAME, () => handler());
}

export async function closeAppNow(stopStackAndDocker: boolean): Promise<void> {
  return invoke<void>("close_app_now", { stopStackAndDocker });
}

export async function installDockerAutomatically(
  approved: boolean,
): Promise<DockerInstallOutcome> {
  return invoke<DockerInstallOutcome>("install_docker_automatically", { approved });
}

export async function fixDockerLinuxPermissions(
  approved: boolean,
): Promise<DockerInstallOutcome> {
  return invoke<DockerInstallOutcome>("fix_docker_linux_permissions", { approved });
}

export async function checkPortAvailability(
  bindAddress: string,
  port: number,
): Promise<PortCheckResult> {
  return invoke<PortCheckResult>("check_port_availability", { bindAddress, port });
}

export async function recommendPort(bindAddress: string): Promise<number> {
  return invoke<number>("recommend_port", { bindAddress });
}

export async function generatePasswords(): Promise<GeneratedPasswords> {
  return invoke<GeneratedPasswords>("generate_passwords");
}

export async function revealDatabasePasswords(): Promise<GeneratedPasswords> {
  return invoke<GeneratedPasswords>("reveal_database_passwords");
}

export async function getDashboardSnapshot(): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("get_dashboard_snapshot");
}

export async function setupNewWorkspace(
  targetDir: string,
  settings: EnvSettings,
): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("setup_new_workspace", {
    input: { targetDir, settings },
  });
}

export async function adoptWorkspace(path: string): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("adopt_workspace", { path });
}

export async function resetWorkspaceSelection(): Promise<void> {
  return invoke<void>("reset_workspace_selection");
}

export async function startStack(): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("start_stack");
}

export async function stopStack(): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("stop_stack");
}

export async function restartStack(): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("restart_stack");
}

export async function applyPortFix(newPort: number): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("apply_port_fix", { newPort });
}

export async function restoreEnvBackup(): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("restore_env_backup");
}

export async function getCustomModulesCatalog(): Promise<CustomModuleInfo[]> {
  return invoke<CustomModuleInfo[]>("get_custom_modules_catalog");
}

export async function saveEnvSettings(
  settings: EnvSettings,
  applyNow: boolean,
): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("save_env_settings", { settings, applyNow });
}

export async function rotateDatabasePasswords(
  newMysqlPassword: string,
  newRootPassword: string,
): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("rotate_database_passwords", {
    newMysqlPassword,
    newRootPassword,
  });
}

export async function startLogStream(): Promise<void> {
  return invoke<void>("start_log_stream");
}

export async function stopLogStream(): Promise<void> {
  return invoke<void>("stop_log_stream");
}

export async function getBufferedLogs(): Promise<LogEntry[]> {
  return invoke<LogEntry[]>("get_buffered_logs");
}

export async function clearBufferedLogs(): Promise<void> {
  return invoke<void>("clear_buffered_logs");
}

export async function exportDiagnosticReport(
  targetPath: string,
  serviceFilter: string | null,
  minLevel: string | null,
  search: string | null,
): Promise<string> {
  return invoke<string>("export_diagnostic_report", {
    targetPath,
    serviceFilter,
    minLevel,
    search,
  });
}

export async function toggleOfflineMode(offline: boolean): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("toggle_offline_mode", { offline });
}

export async function updateIanseoNow(force: boolean): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("update_ianseo_now", { force });
}

export async function rebuildServerStack(syncBundledFiles: boolean): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("rebuild_server_stack", { syncBundledFiles });
}

export async function reinstallIanseoVersion(
  version: string,
  freezeVersion: boolean,
): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("reinstall_ianseo_version", { version, freezeVersion });
}

export async function getBackupOverview(): Promise<BackupOverview> {
  return invoke<BackupOverview>("get_backup_overview");
}

export async function runCompetitionExport(
  force: boolean,
  code?: string,
): Promise<BackupOverview> {
  return invoke<BackupOverview>("run_competition_export", { force, code: code ?? null });
}

export async function importCompetitionFile(sourcePath: string): Promise<BackupOverview> {
  return invoke<BackupOverview>("import_competition_file", { sourcePath });
}

export async function restoreCompetitionSnapshot(
  category: string,
  fileName: string,
): Promise<BackupOverview> {
  return invoke<BackupOverview>("restore_competition_snapshot", { category, fileName });
}

export async function purgeArchivedBackups(): Promise<BackupOverview> {
  return invoke<BackupOverview>("purge_archived_backups");
}

export async function exportSqlDump(targetPath: string): Promise<SqlExportResult> {
  return invoke<SqlExportResult>("export_sql_dump", { targetPath });
}

export async function restoreSqlDump(sourcePath: string): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("restore_sql_dump", { sourcePath });
}

export async function resetStack(
  mode: ResetMode,
  backupBefore: boolean,
  confirmationText: string,
): Promise<ResetOutcome> {
  return invoke<ResetOutcome>("reset_stack", { mode, backupBefore, confirmationText });
}

export async function getUninstallCapabilities(): Promise<UninstallCapabilities> {
  return invoke<UninstallCapabilities>("get_uninstall_capabilities");
}

export async function uninstallIanseoEnvironment(
  backupBefore: boolean,
  removeDockerAndDeps: boolean,
  confirmationText: string,
): Promise<UninstallOutcome> {
  return invoke<UninstallOutcome>("uninstall_ianseo_environment", {
    backupBefore,
    removeDockerAndDeps,
    confirmationText,
  });
}

export async function launchAppUninstaller(): Promise<void> {
  return invoke<void>("launch_app_uninstaller");
}

export async function getAppVersion(): Promise<string> {
  return invoke<string>("get_app_version");
}

export async function checkAppUpdate(): Promise<AppUpdateInfo> {
  return invoke<AppUpdateInfo>("check_app_update");
}

export async function downloadAppUpdate(): Promise<AppUpdateInfo> {
  return invoke<AppUpdateInfo>("download_app_update");
}

export async function applyDownloadedAppUpdate(): Promise<void> {
  return invoke<void>("apply_downloaded_app_update");
}

export async function installAppUpdate(): Promise<void> {
  return invoke<void>("install_app_update");
}

export async function setAutoUpdateEnabled(enabled: boolean): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("set_auto_update_enabled", { enabled });
}

export async function getStackBackups(): Promise<StackBackupEntry[]> {
  return invoke<StackBackupEntry[]>("get_stack_backups");
}

export async function rollbackServerStack(backupName: string): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("rollback_server_stack", { backupName });
}

export async function onStackProgress(
  handler: (event: ProgressEvent) => void,
): Promise<UnlistenFn> {
  return listen<ProgressEvent>(PROGRESS_EVENT_NAME, (ev) => handler(ev.payload));
}

export async function onAppUpdateProgress(
  handler: (event: AppUpdateProgressEvent) => void,
): Promise<UnlistenFn> {
  return listen<AppUpdateProgressEvent>(APP_UPDATE_PROGRESS_EVENT_NAME, (ev) =>
    handler(ev.payload),
  );
}

export async function onLogEntry(handler: (entry: LogEntry) => void): Promise<UnlistenFn> {
  return listen<LogEntry>(LOG_EVENT_NAME, (ev) => handler(ev.payload));
}

export async function pickFolder(title: string): Promise<string | null> {
  const selected = await open({
    directory: true,
    multiple: false,
    title,
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickIanseoFile(): Promise<string | null> {
  const selected = await open({
    directory: false,
    multiple: false,
    title: "Sélectionner un fichier de compétition (.ianseo)",
    filters: [{ name: "Compétition Ianseo", extensions: ["ianseo"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickSqlOpenFile(): Promise<string | null> {
  const selected = await open({
    directory: false,
    multiple: false,
    title: "Sélectionner une sauvegarde SQL complète (.sql)",
    filters: [{ name: "Sauvegarde SQL", extensions: ["sql"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickSqlSavePath(defaultName: string): Promise<string | null> {
  const selected = await save({
    title: "Enregistrer la sauvegarde complète de la base (.sql)",
    defaultPath: defaultName,
    filters: [{ name: "Sauvegarde SQL", extensions: ["sql"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickSaveDiagnosticPath(defaultName: string): Promise<string | null> {
  const selected = await save({
    title: "Exporter le rapport de diagnostic",
    defaultPath: defaultName,
    filters: [{ name: "Fichier texte", extensions: ["txt", "log"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function openExternalUrl(url: string): Promise<void> {
  try {
    await invoke<void>("open_external_url", { url });
  } catch {
    await openUrl(url);
  }
}

export async function openLocalFolder(path: string): Promise<void> {
  await invoke<void>("open_workspace_folder", { path });
}
