import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import type {
  DashboardSnapshot,
  DockerDiagnostics,
  EnvSettings,
  GeneratedPasswords,
  PortCheckResult,
  ProgressEvent,
  WorkspaceInspection,
} from "./types";

export const PROGRESS_EVENT_NAME = "stack-progress";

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

export async function onStackProgress(
  handler: (event: ProgressEvent) => void,
): Promise<UnlistenFn> {
  return listen<ProgressEvent>(PROGRESS_EVENT_NAME, (ev) => handler(ev.payload));
}

export async function pickFolder(title: string): Promise<string | null> {
  const selected = await open({
    directory: true,
    multiple: false,
    title,
  });
  return typeof selected === "string" ? selected : null;
}

export async function openExternalUrl(url: string): Promise<void> {
  await openUrl(url);
}

export async function openLocalFolder(path: string): Promise<void> {
  await openPath(path);
}
