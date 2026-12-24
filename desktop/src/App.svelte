<script lang="ts">
  import { onMount } from "svelte";
  import logoUrl from "./assets/logo.svg";
  import {
    applyDownloadedAppUpdate,
    checkAppUpdate,
    downloadAppUpdate,
    getAppVersion,
    getDashboardSnapshot,
    launchDockerWithConsent,
    onAppClosing,
    onAppUpdateProgress,
    resetWorkspaceSelection,
  } from "./lib/api";
  import {
    normalizeAppError,
    type AppError,
    type AppUpdateInfo,
    type AppUpdateProgressEvent,
    type DashboardSnapshot,
  } from "./lib/types";
  import Backups from "./components/Backups.svelte";
  import Dashboard from "./components/Dashboard.svelte";
  import ErrorCard from "./components/ErrorCard.svelte";
  import Logs from "./components/Logs.svelte";
  import Reset from "./components/Reset.svelte";
  import Settings, { type SettingsSection } from "./components/Settings.svelte";
  import Update from "./components/Update.svelte";
  import Wizard from "./components/Wizard.svelte";

  type ActiveTab = "dashboard" | "update" | "backups" | "logs" | "settings" | "reset";

  let snapshot = $state<DashboardSnapshot | null>(null);
  let loading = $state(true);
  let initError = $state<AppError | null>(null);
  let activeTab = $state<ActiveTab>("dashboard");
  let settingsSection = $state<SettingsSection>("network");
  let appVersion = $state("");
  let availableUpdate = $state<AppUpdateInfo | null>(null);
  let updateProgress = $state<AppUpdateProgressEvent | null>(null);
  let updateDismissed = $state(false);
  let applyingUpdate = $state(false);
  let autoInstallSeconds = $state<number | null>(null);
  let countdownTimer: number | null = null;

  // Docker auto-start with consent & novice exit closing state
  let closingMessage = $state<string | null>(null);
  let dockerPromptDismissed = $state(false);
  let rememberDockerConsent = $state(false);
  let autoStartingDocker = $state(false);
  let dockerStartError = $state<string | null>(null);
  let attemptedAutoStartOnBoot = false;

  const showWizard = $derived(
    snapshot !== null && (snapshot.lifecycle === "unconfigured" || !snapshot.workspace?.isValidStack),
  );

  const dockerClosedAndLaunchable = $derived(
    Boolean(
      snapshot &&
        snapshot.docker.dockerFound &&
        !snapshot.docker.daemonRunning &&
        snapshot.docker.canLaunchDesktop,
    ),
  );

  function cancelAutoInstallCountdown() {
    if (countdownTimer !== null) {
      window.clearInterval(countdownTimer);
      countdownTimer = null;
    }
    autoInstallSeconds = null;
  }

  function dismissUpdateBanner() {
    cancelAutoInstallCountdown();
    updateDismissed = true;
  }

  async function applyReadyUpdateNow() {
    if (applyingUpdate) return;
    cancelAutoInstallCountdown();
    applyingUpdate = true;
    try {
      await applyDownloadedAppUpdate();
    } catch {
      applyingUpdate = false;
      updateDismissed = true;
    }
  }

  function startAutoInstallCountdown() {
    cancelAutoInstallCountdown();
    if (updateDismissed || snapshot?.activeOperation !== null) return;
    autoInstallSeconds = 8;
    countdownTimer = window.setInterval(() => {
      if (updateDismissed || snapshot?.activeOperation !== null || applyingUpdate) {
        cancelAutoInstallCountdown();
        return;
      }
      if (autoInstallSeconds === null) {
        cancelAutoInstallCountdown();
        return;
      }
      if (autoInstallSeconds <= 1) {
        cancelAutoInstallCountdown();
        applyReadyUpdateNow();
      } else {
        autoInstallSeconds -= 1;
      }
    }, 1000);
  }

  async function startDockerAndPoll(remember: boolean) {
    if (autoStartingDocker) return;
    autoStartingDocker = true;
    dockerStartError = null;
    try {
      await launchDockerWithConsent(remember);
      for (let i = 0; i < 20; i++) {
        await new Promise((r) => setTimeout(r, 2000));
        await refreshSnapshot();
        if (snapshot?.docker.daemonRunning) {
          dockerPromptDismissed = false;
          break;
        }
      }
    } catch (e) {
      dockerStartError = normalizeAppError(e).message;
    } finally {
      autoStartingDocker = false;
    }
  }

  async function runBackgroundAutoUpdateCheck() {
    if (snapshot?.settings.ianseoAutoUpdate === false) return;
    try {
      const info = await checkAppUpdate();
      if (info.status === "ready") {
        availableUpdate = info;
        if (snapshot?.autoUpdateApp !== false) {
          startAutoInstallCountdown();
        }
        return;
      }
      if (info.status !== "available") return;
      availableUpdate = info;

      if (snapshot?.autoUpdateApp !== false) {
        const ready = await downloadAppUpdate();
        if (ready.status === "ready") {
          availableUpdate = ready;
          startAutoInstallCountdown();
        }
      }
    } catch {
      // Never block or disturb the user if offline or GitHub is unreachable
      updateProgress = null;
    }
  }

  async function refreshSnapshot() {
    try {
      snapshot = await getDashboardSnapshot();
      initError = null;
      if (snapshot.activeOperation !== null && countdownTimer !== null) {
        cancelAutoInstallCountdown();
      }
      if (
        !attemptedAutoStartOnBoot &&
        snapshot.autoStartDockerConsent &&
        snapshot.docker.dockerFound &&
        !snapshot.docker.daemonRunning &&
        snapshot.docker.canLaunchDesktop
      ) {
        attemptedAutoStartOnBoot = true;
        startDockerAndPoll(true);
      }
    } catch (e) {
      initError = normalizeAppError(e);
    } finally {
      loading = false;
    }
  }

  async function handleSwitchWorkspace() {
    await resetWorkspaceSelection();
    activeTab = "dashboard";
    await refreshSnapshot();
  }

  function openSecuritySettings() {
    settingsSection = "database";
    activeTab = "settings";
  }

  onMount(() => {
    let unlistenUpdate: (() => void) | undefined;
    let unlistenClosing: (() => void) | undefined;

    onAppUpdateProgress((ev) => {
      updateProgress = ev;
    }).then((fn) => {
      unlistenUpdate = fn;
    });

    onAppClosing((msg) => {
      closingMessage = msg;
    }).then((fn) => {
      unlistenClosing = fn;
    });

    getAppVersion()
      .then((v) => (appVersion = v))
      .catch(() => {});

    refreshSnapshot().then(() => {
      runBackgroundAutoUpdateCheck();
    });

    const timer = window.setInterval(() => {
      if (!document.hidden && snapshot && !showWizard && snapshot.activeOperation === null) {
        refreshSnapshot();
      }
    }, 3000);

    return () => {
      window.clearInterval(timer);
      cancelAutoInstallCountdown();
      if (unlistenUpdate) unlistenUpdate();
      if (unlistenClosing) unlistenClosing();
    };
  });
</script>

<div class="app-shell">
  <header class="topbar">
    <div class="topbar__brand">
      <img src={logoUrl} alt="Logo Ianseo Docker" class="topbar__logo" />
      <div>
        <div class="topbar__title">Ianseo Docker</div>
        <div class="topbar__subtitle">Gestion simplifiée de vos compétitions de tir à l’arc</div>
      </div>
    </div>

    <div style="display: flex; align-items: center; gap: 12px;">
      {#if updateProgress?.stage === "downloading"}
        <span class="badge badge--busy">
          <span class="badge__dot"></span>
          Téléchargement v{updateProgress.version}… {updateProgress.percent} %
        </span>
      {:else if availableUpdate?.status === "ready" && availableUpdate.availableVersion}
        <button
          type="button"
          class="badge badge--busy"
          style="border: none; cursor: pointer;"
          disabled={applyingUpdate}
          onclick={applyReadyUpdateNow}
        >
          <span class="badge__dot"></span>
          {applyingUpdate
            ? "Installation…"
            : `Installer v${availableUpdate.availableVersion}`}
        </button>
      {:else if availableUpdate?.status === "available" && availableUpdate.availableVersion}
        <button
          type="button"
          class="badge badge--busy"
          style="border: none; cursor: pointer;"
          onclick={() => {
            if (!showWizard) activeTab = "update";
          }}
        >
          <span class="badge__dot"></span>
          Mise à jour v{availableUpdate.availableVersion} disponible
        </button>
      {/if}
      {#if snapshot?.workspace && !showWizard}
        <span class="field__hint mono">{snapshot.workspace.composeProjectName}</span>
      {/if}
      {#if appVersion}
        <span class="field__hint mono">v{appVersion}</span>
      {/if}
    </div>
  </header>

  {#if closingMessage}
    <div
      class="card"
      style="margin: 12px 24px 0; padding: 14px 16px; border-color: var(--primary); background: var(--surface);"
      role="status"
    >
      <strong>{closingMessage}</strong>
      <span class="field__hint" style="margin-left: 8px;">
        La fenêtre se fermera automatiquement dans quelques secondes (mode novice).
      </span>
    </div>
  {/if}

  {#if dockerClosedAndLaunchable && !dockerPromptDismissed && !closingMessage}
    <div
      class="card"
      style="margin: 12px 24px 0; padding: 14px 16px; border-color: var(--warning); background: var(--surface);"
      role="status"
    >
      {#if autoStartingDocker}
        <div style="display: flex; align-items: center; gap: 10px;">
          <span class="badge badge--busy"><span class="badge__dot"></span>Démarrage de Docker…</span>
          <span>
            Ouverture de Docker en cours — la détection est automatique, patientez quelques
            instants.
          </span>
        </div>
      {:else}
        <div
          style="display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; flex-wrap: wrap;"
        >
          <div style="flex: 1; min-width: 260px;">
            <strong>Docker n’est pas ouvert</strong>
            <p class="field__hint" style="margin: 4px 0 8px;">
              Ianseo a besoin que Docker soit actif pour fonctionner. Autorisez-vous Ianseo Docker à
              l’ouvrir automatiquement pour vous ?
            </p>
            <label class="checkbox-row">
              <input type="checkbox" bind:checked={rememberDockerConsent} />
              <span>
                Toujours démarrer automatiquement Docker à l’ouverture d’Ianseo Docker
              </span>
            </label>
            {#if dockerStartError}
              <p class="field__hint" style="color: var(--danger); margin-top: 6px;">
                {dockerStartError}
              </p>
            {/if}
          </div>
          <div class="actions-row" style="margin: 0; align-self: center;">
            <button
              type="button"
              class="btn btn-primary"
              onclick={() => startDockerAndPoll(rememberDockerConsent)}
            >
              Démarrer Docker maintenant
            </button>
            <button
              type="button"
              class="btn btn-secondary"
              onclick={() => (dockerPromptDismissed = true)}
            >
              Pas maintenant
            </button>
          </div>
        </div>
      {/if}
    </div>
  {/if}

  {#if availableUpdate?.status === "ready" && availableUpdate.availableVersion && !updateDismissed}
    <div
      class="card"
      style="margin: 12px 24px 0; padding: 12px 16px; display: flex; align-items: center; justify-content: space-between; gap: 12px; border-color: var(--primary); background: var(--surface);"
      role="status"
    >
      <div>
        <strong>Mise à jour v{availableUpdate.availableVersion} prête</strong>
        <span class="field__hint" style="margin-left: 8px;">
          {#if applyingUpdate}
            Installation et redémarrage de l’application en cours (Ianseo reste actif)…
          {:else if autoInstallSeconds !== null}
            Redémarrage automatique dans {autoInstallSeconds} s — vos conteneurs Ianseo restent actifs.
          {:else}
            Téléchargée et vérifiée cryptographiquement — vos conteneurs Ianseo restent actifs.
          {/if}
        </span>
      </div>
      <div class="actions-row" style="margin: 0;">
        <button
          type="button"
          class="btn btn-primary"
          style="padding: 6px 12px; font-size: 0.85rem;"
          disabled={applyingUpdate || snapshot?.activeOperation !== null}
          onclick={applyReadyUpdateNow}
        >
          {applyingUpdate ? "Installation…" : "Installer maintenant"}
        </button>
        <button
          type="button"
          class="btn btn-secondary"
          style="padding: 6px 12px; font-size: 0.85rem;"
          disabled={applyingUpdate}
          onclick={dismissUpdateBanner}
        >
          Plus tard
        </button>
      </div>
    </div>
  {/if}

  {#if snapshot && !showWizard}
    <nav class="nav-tabs" aria-label="Sections de l'application">
      <button
        type="button"
        class={["nav-tab", activeTab === "dashboard" && "nav-tab--active"]}
        onclick={() => (activeTab = "dashboard")}
      >
        Tableau de bord
      </button>
      <button
        type="button"
        class={["nav-tab", activeTab === "update" && "nav-tab--active"]}
        onclick={() => (activeTab = "update")}
      >
        Mise à jour
      </button>
      <button
        type="button"
        class={["nav-tab", activeTab === "backups" && "nav-tab--active"]}
        onclick={() => (activeTab = "backups")}
      >
        Sauvegardes
      </button>
      <button
        type="button"
        class={["nav-tab", activeTab === "logs" && "nav-tab--active"]}
        onclick={() => (activeTab = "logs")}
      >
        Journaux
      </button>
      <button
        type="button"
        class={["nav-tab", activeTab === "settings" && "nav-tab--active"]}
        onclick={() => (activeTab = "settings")}
      >
        Réglages
      </button>
      <button
        type="button"
        class={[
          "nav-tab",
          "nav-tab--danger",
          activeTab === "reset" && "nav-tab--danger-active",
        ]}
        onclick={() => (activeTab = "reset")}
      >
        Réinitialisation
      </button>
    </nav>
  {/if}

  <main class="main-container">
    {#if loading}
      <div class="card" style="text-align: center; padding: 48px 24px;">
        <p style="font-weight: 600;">Chargement de votre environnement Ianseo…</p>
      </div>
    {:else if initError}
      <ErrorCard error={initError} onRetry={refreshSnapshot} />
    {:else if snapshot && showWizard}
      <Wizard
        onComplete={(nextSnap) => {
          snapshot = nextSnap;
          activeTab = "dashboard";
        }}
      />
    {:else if snapshot}
      {#if activeTab === "dashboard"}
        <Dashboard
          {snapshot}
          onRefresh={refreshSnapshot}
          onSwitchWorkspace={handleSwitchWorkspace}
          onOpenLogs={() => (activeTab = "logs")}
          onOpenSecuritySettings={openSecuritySettings}
        />
      {:else if activeTab === "update"}
        <Update
          {snapshot}
          onUpdated={(next) => (snapshot = next)}
          onOpenLogs={() => (activeTab = "logs")}
        />
      {:else if activeTab === "backups"}
        <Backups
          {snapshot}
          onSnapshotUpdated={(next) => (snapshot = next)}
          onOpenLogs={() => (activeTab = "logs")}
        />
      {:else if activeTab === "logs"}
        <Logs {snapshot} />
      {:else if activeTab === "settings"}
        <Settings
          {snapshot}
          initialSection={settingsSection}
          onUpdated={(next) => (snapshot = next)}
          onOpenLogs={() => (activeTab = "logs")}
        />
      {:else if activeTab === "reset"}
        <Reset
          {snapshot}
          onResetComplete={(next) => (snapshot = next)}
          onOpenLogs={() => (activeTab = "logs")}
        />
      {/if}
    {/if}
  </main>
</div>
