export type ErrorKind =
  | "dockerMissing"
  | "dockerStopped"
  | "composeV2Missing"
  | "linuxDockerPermission"
  | "portInUse"
  | "portPermissionDenied"
  | "buildFailed"
  | "networkOffline"
  | "diskFull"
  | "mysqlAccessDenied"
  | "containerUnhealthy"
  | "backupVersionConflict"
  | "operationInProgress"
  | "validation"
  | "workspace"
  | "unknown";

export type RemediationKind =
  | "installDocker"
  | "startDockerDesktop"
  | "installComposeV2"
  | "fixLinuxDockerGroup"
  | "switchPort"
  | "retry"
  | "enableOfflineMode"
  | "openLogs"
  | "restoreEnvBackup"
  | "none";

export interface AppError {
  kind: ErrorKind;
  title: string;
  message: string;
  suggestion: string | null;
  remediation: RemediationKind;
  suggestedPort: number | null;
  technicalDetails: string | null;
}

export interface CustomModuleInfo {
  id: string;
  label: string;
  description: string;
  readmeUrl: string;
}

export type LogLevel = "info" | "ok" | "warn" | "error" | "other";

export interface LogEntry {
  id: number;
  timestamp: string | null;
  service: string;
  level: LogLevel;
  context: string | null;
  message: string;
  raw: string;
}

/** Sentinel returned by the Rust backend for redacted secret fields in DashboardSnapshot. */
export const MASKED_SECRET = "__IANSEO_SECRET_MASKED__";

export interface EnvSettings {
  ianseoVersion: string;
  ianseoZipSha256: string;
  webPort: number;
  webBindAddress: string;
  mysqlDatabase: string;
  mysqlUser: string;
  mysqlPassword: string;
  mysqlRootPassword: string;
  dbHost: string;
  mysqlSslSkip: boolean;
  ianseoAutoUpdate: boolean;
  ianseoUrl: string;
  ianseoUpdateUser: string;
  ianseoUpdatePass: string;
  ianseoUpdateForce: boolean;
  ianseoModules: string;
  ianseoModulesLang: string;
  ianseoUiOverlay: boolean;
  ianseoBackupEnabled: boolean;
  ianseoBackupDir: string;
  ianseoBackupInterval: number;
  ianseoBackupPictures: boolean;
  ianseoBackupKeep: number;
  ianseoAutoImport: boolean;
  ianseoImportOverwrite: boolean;
}

export interface SecurityWarnings {
  usesDefaultMysqlPassword: boolean;
  usesDefaultRootPassword: boolean;
  exposedOnLan: boolean;
  highRisk: boolean;
}

export interface DockerDiagnostics {
  dockerFound: boolean;
  dockerPath: string | null;
  daemonRunning: boolean;
  dockerVersion: string | null;
  composeV2Available: boolean;
  composeVersion: string | null;
  os: "windows" | "macos" | "linux";
  canLaunchDesktop: boolean;
  canAutoInstall: boolean;
  error: AppError | null;
}

export interface DockerInstallOutcome {
  diagnostics: DockerDiagnostics;
  rebootRecommended: boolean;
  message: string;
}

export interface ServiceStatus {
  service: string;
  containerName: string;
  state: string;
  health: string;
  statusText: string;
}

export interface ProgressEvent {
  operation: string;
  stepIndex: number;
  totalSteps: number;
  percent: number;
  label: string;
  detailLine: string | null;
}

export interface WorkspaceInspection {
  path: string;
  exists: boolean;
  isValidStack: boolean;
  hasEnv: boolean;
  isGitRepo: boolean;
  composeProjectName: string;
  backupCompetitionCount: number;
  stackUpdateAvailable: boolean;
}

export interface PortCheckResult {
  port: number;
  available: boolean;
  permissionDenied: boolean;
  suggestedPort: number;
}

export interface LanAddress {
  interfaceName: string;
  ip: string;
  url: string;
}

export type StackLifecycleState =
  | "unconfigured"
  | "dockerUnavailable"
  | "stopped"
  | "building"
  | "starting"
  | "updating"
  | "healthy"
  | "degraded"
  | "error";

export interface ActiveOperation {
  kind: string;
  label: string;
}

export interface DashboardSnapshot {
  lifecycle: StackLifecycleState;
  activeOperation: ActiveOperation | null;
  workspace: WorkspaceInspection | null;
  settings: EnvSettings;
  securityWarnings: SecurityWarnings;
  docker: DockerDiagnostics;
  services: ServiceStatus[];
  hasExistingDbVolume: boolean;
  localUrl: string;
  lanAddresses: LanAddress[];
  backupDir: string;
  lastError: AppError | null;
  autoUpdateApp: boolean;
  autoStartDockerConsent: boolean;
  stopDockerOnExit: boolean;
}

export interface GeneratedPasswords {
  mysqlPassword: string;
  mysqlRootPassword: string;
}

export interface CompetitionSyncRow {
  code: string;
  state: string;
  fileName: string;
  sizeDisplay: string;
}

export interface BackupStatusSummary {
  picturesEnabled: boolean | null;
  historyKeep: number | null;
  historyCount: number | null;
  archivedCount: number | null;
  overwriteEnabled: boolean | null;
  competitions: CompetitionSyncRow[];
}

export interface LocalBackupFile {
  fileName: string;
  fullPath: string;
  sizeBytes: number;
  modifiedAt: string;
  category: string;
}

export interface BackupOverview {
  backupRoot: string;
  containerRunning: boolean;
  liveStatus: BackupStatusSummary | null;
  competitions: LocalBackupFile[];
  history: LocalBackupFile[];
  archived: LocalBackupFile[];
  sqlBackups: LocalBackupFile[];
  notice: string | null;
}

export interface SqlExportResult {
  path: string;
  sizeBytes: number;
}

export type ResetMode = "technical" | "full";

export interface ResetOutcome {
  snapshot: DashboardSnapshot;
  safetyBackupNote: string | null;
  archivedCompetitionsDir: string | null;
}

export interface UninstallCapabilities {
  os: "windows" | "macos" | "linux";
  canAutoUninstallDocker: boolean;
  hasWindowsUninstaller: boolean;
  isWsl: boolean;
}

export interface UninstallOutcome {
  snapshot: DashboardSnapshot;
  stackRemoved: boolean;
  dockerRemoved: boolean;
  safetyBackupNote: string | null;
  preservedBackupDir: string | null;
  launcherUninstallerAvailable: boolean;
  nextSteps: string;
  warnings: string[];
}

export interface AppUpdateInfo {
  status: "available" | "ready" | "upToDate" | "offline" | "unconfigured" | string;
  currentVersion: string;
  availableVersion: string | null;
  notes: string | null;
  releasesUrl: string;
}

export interface AppUpdateProgressEvent {
  version: string;
  percent: number;
  stage: "downloading" | "ready" | "installing" | string;
}

export interface StackBackupEntry {
  name: string;
  path: string;
  fileCount: number;
}

export function normalizeAppError(err: unknown): AppError {
  if (err && typeof err === "object" && "title" in err && "message" in err) {
    return err as AppError;
  }
  const msg = typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
  return {
    kind: "unknown",
    title: "Une erreur est survenue",
    message: msg,
    suggestion: null,
    remediation: "retry",
    suggestedPort: null,
    technicalDetails: msg,
  };
}
