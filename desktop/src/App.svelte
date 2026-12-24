<script lang="ts">
  import { onMount } from "svelte";
  import logoUrl from "./assets/logo.svg";
  import {
    applyDownloadedAppUpdate,
    checkAppUpdate,
    closeAppNow,
    downloadAppUpdate,
    getAppVersion,
    getDashboardSnapshot,
    launchDockerWithConsent,
    onAppCloseRequested,
    onAppClosing,
    onAppUpdateProgress,
    onStackProgress,
    resetWorkspaceSelection,
  } from "./lib/api";
  import {
    normalizeAppError,
    type AppError,
    type AppUpdateInfo,
    type AppUpdateProgressEvent,
    type DashboardSnapshot,
    type ProgressEvent,
  } from "./lib/types";
  import Advanced, { type AdvancedSection } from "./components/Advanced.svelte";
  import AppUpdate from "./components/AppUpdate.svelte";
  import Backups from "./components/Backups.svelte";
  import Dashboard from "./components/Dashboard.svelte";
  import ErrorCard from "./components/ErrorCard.svelte";
  import Icon, { type IconName } from "./components/Icon.svelte";
  import OperationToast from "./components/OperationToast.svelte";
  import Settings, { type SettingsSection } from "./components/Settings.svelte";
  import Update from "./components/Update.svelte";
  import Wizard from "./components/Wizard.svelte";

  type ActiveTab = "dashboard" | "backups" | "update" | "app" | "advanced" | "settings";
  type ThemeChoice = "system" | "light" | "dark";

  const THEME_STORAGE_KEY = "ianseo-docker-theme";

  const mainNav: { id: ActiveTab; label: string; icon: IconName; spaced?: boolean }[] = [
    { id: "dashboard", label: "Accueil", icon: "home" },
    { id: "backups", label: "Sauvegardes", icon: "archive" },
    { id: "update", label: "Mise à jour", icon: "update" },
    { id: "app", label: "Application", icon: "app" },
    { id: "advanced", label: "Avancé", icon: "sliders", spaced: true },
  ];

  let snapshot = $state<DashboardSnapshot | null>(null);
  let loading = $state(true);
  let initError = $state<AppError | null>(null);
  let activeTab = $state<ActiveTab>("dashboard");
  let settingsSection = $state<SettingsSection>("network");
  let advancedSection = $state<AdvancedSection>("server");
  let appVersion = $state("");

  // Desktop app update state
  let availableUpdate = $state<AppUpdateInfo | null>(null);
  let updateProgress = $state<AppUpdateProgressEvent | null>(null);
  let updateDismissed = $state(false);
  let applyingUpdate = $state(false);

  // Global bottom-right progress & live console popup
  let globalProgress = $state<ProgressEvent | null>(null);
  let globalDetailLines = $state<string[]>([]);
  let globalDoneMessage = $state<string | null>(null);
  let toastAutoHideTimer: number | null = null;

  // Single-button theme cycler with brief popup label
  let theme = $state<ThemeChoice>("system");
  let themePopupVisible = $state(false);
  let themePopupTimer: number | null = null;

  // Docker start consent & safe exit modal
  let closingMessage = $state<string | null>(null);
  let showCloseModal = $state(false);
  let closingBusy = $state(false);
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

  const hasAppUpdateBadge = $derived(
    availableUpdate?.status === "ready" || availableUpdate?.status === "available",
  );

  const themeMeta = $derived.by((): { icon: IconName; label: string } => {
    if (theme === "light") return { icon: "sun", label: "Thème : Clair" };
    if (theme === "dark") return { icon: "moon", label: "Thème : Sombre" };
    return { icon: "monitor", label: "Thème : Automatique" };
  });

  function applyTheme(choice: ThemeChoice) {
    theme = choice;
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, choice);
    } catch {
      // Ignore storage errors
    }
    const root = document.documentElement;
    if (choice === "system") {
      root.removeAttribute("data-theme");
    } else {
      root.setAttribute("data-theme", choice);
    }
  }

  function cycleTheme() {
    const order: ThemeChoice[] = ["system", "light", "dark"];
    const next = order[(order.indexOf(theme) + 1) % order.length];
    applyTheme(next);
    themePopupVisible = true;
    if (themePopupTimer !== null) window.clearTimeout(themePopupTimer);
    themePopupTimer = window.setTimeout(() => {
      themePopupVisible = false;
      themePopupTimer = null;
    }, 1800);
  }

  function notifyOperationDone(message: string) {
    globalDoneMessage = message;
    if (toastAutoHideTimer !== null) window.clearTimeout(toastAutoHideTimer);
    toastAutoHideTimer = window.setTimeout(() => {
      if (snapshot?.activeOperation === null) {
        globalDoneMessage = null;
      }
      toastAutoHideTimer = null;
    }, 5000);
  }

  function handleNavKeydown(event: KeyboardEvent, index: number) {
    let nextIndex: number | null = null;
    if (event.key === "ArrowDown" || event.key === "ArrowRight") {
      nextIndex = (index + 1) % mainNav.length;
    } else if (event.key === "ArrowUp" || event.key === "ArrowLeft") {
      nextIndex = (index - 1 + mainNav.length) % mainNav.length;
    } else if (event.key === "Home") {
      nextIndex = 0;
    } else if (event.key === "End") {
      nextIndex = mainNav.length - 1;
    }
    if (nextIndex !== null) {
      event.preventDefault();
      const target = mainNav[nextIndex];
      activeTab = target.id;
      document.getElementById(`tab-${target.id}`)?.focus();
    }
  }

  function handleGlobalKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && showCloseModal && !closingBusy) {
      showCloseModal = false;
    }
  }

  async function applyReadyUpdateNow() {
    if (applyingUpdate) return;
    applyingUpdate = true;
    try {
      await applyDownloadedAppUpdate();
    } catch {
      applyingUpdate = false;
      updateDismissed = true;
    }
  }

  async function handleConfirmClose(stopStackAndDocker: boolean) {
    if (closingBusy) return;
    closingBusy = true;
    showCloseModal = false;
    try {
      await closeAppNow(stopStackAndDocker);
    } catch {
      closingBusy = false;
    }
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
        return;
      }
      if (info.status !== "available") return;
      availableUpdate = info;

      if (snapshot?.autoUpdateApp !== false) {
        const ready = await downloadAppUpdate();
        if (ready.status === "ready") {
          availableUpdate = ready;
        }
      }
    } catch {
      updateProgress = null;
    }
  }

  async function refreshSnapshot() {
    try {
      snapshot = await getDashboardSnapshot();
      initError = null;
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

  function openSettingsSection(section: SettingsSection) {
    settingsSection = section;
    activeTab = "settings";
  }

  function openAdvancedLogs() {
    advancedSection = "logs";
    activeTab = "advanced";
  }

  onMount(() => {
    try {
      const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
      if (saved === "light" || saved === "dark" || saved === "system") {
        applyTheme(saved);
      }
    } catch {
      // Keep system default
    }

    let unlistenUpdate: (() => void) | undefined;
    let unlistenClosing: (() => void) | undefined;
    let unlistenCloseReq: (() => void) | undefined;
    let unlistenProgress: (() => void) | undefined;
    let lastOpName = "";

    onStackProgress((ev) => {
      if (ev.operation !== lastOpName) {
        globalDetailLines = [];
        globalDoneMessage = null;
        lastOpName = ev.operation;
      }
      globalProgress = ev;
      if (ev.detailLine) {
        globalDetailLines = [...globalDetailLines.slice(-149), ev.detailLine];
      }
    }).then((fn) => {
      unlistenProgress = fn;
    });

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

    onAppCloseRequested(() => {
      showCloseModal = true;
    }).then((fn) => {
      unlistenCloseReq = fn;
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
    }, 8000);

    return () => {
      window.clearInterval(timer);
      if (themePopupTimer !== null) window.clearTimeout(themePopupTimer);
      if (toastAutoHideTimer !== null) window.clearTimeout(toastAutoHideTimer);
      unlistenProgress?.();
      unlistenUpdate?.();
      unlistenClosing?.();
      unlistenCloseReq?.();
    };
  });
</script>

<svelte:window onkeydown={handleGlobalKeydown} />

<div class="app-shell">
  {#if snapshot && !showWizard}
    <div class="app-layout">
      <aside class="sidebar" aria-label="Navigation principale">
        <div class="sidebar__brand">
          <div class="sidebar__logo-frame">
            <img src={logoUrl} alt="Logo Ianseo Docker" class="sidebar__logo" />
          </div>
          <span class="sidebar__brand-name">Ianseo Docker</span>
        </div>

        <nav aria-label="Sections" style="flex: 1; display: flex; flex-direction: column;">
          <div class="nav-rail" role="tablist" aria-orientation="vertical">
            {#each mainNav as tab, idx}
              <button
                id={`tab-${tab.id}`}
                type="button"
                role="tab"
                aria-selected={activeTab === tab.id}
                aria-controls="main-panel"
                tabindex={activeTab === tab.id ? 0 : -1}
                class={[
                  "nav-item",
                  activeTab === tab.id && "nav-item--active",
                  tab.spaced && "nav-item--spaced",
                ]}
                onclick={() => (activeTab = tab.id)}
                onkeydown={(e) => handleNavKeydown(e, idx)}
              >
                <Icon name={tab.icon} size={17} />
                <span>{tab.label}</span>
                {#if tab.id === "app" && hasAppUpdateBadge}
                  <span class="nav-item__dot" aria-label="Mise à jour disponible"></span>
                {/if}
              </button>
            {/each}
          </div>
        </nav>

        <!-- Pied de sidebar : roue crantée Réglages + bouton Thème unifié -->
        <div class="sidebar__footer">
          <div class="sidebar__footer-actions">
            <button
              type="button"
              class={["icon-btn", activeTab === "settings" ? "icon-btn--active" : "icon-btn--ghost"]}
              aria-label="Réglages"
              aria-pressed={activeTab === "settings"}
              title="Réglages"
              onclick={() => (activeTab = "settings")}
            >
              <Icon name="settings" size={18} />
            </button>

            <div class="theme-btn-wrap">
              <button
                type="button"
                class="icon-btn icon-btn--ghost"
                aria-label={`${themeMeta.label} — cliquer pour changer`}
                title={`${themeMeta.label} (cliquer pour changer)`}
                onclick={cycleTheme}
                onmouseenter={() => (themePopupVisible = true)}
                onmouseleave={() => {
                  if (themePopupTimer === null) themePopupVisible = false;
                }}
              >
                <Icon name={themeMeta.icon} size={18} />
              </button>
              {#if themePopupVisible}
                <span class="theme-popup" role="status">{themeMeta.label}</span>
              {/if}
            </div>
          </div>

          {#if appVersion}
            <button
              type="button"
              class="btn-link mono tabular"
              style="font-size: 0.76rem; color: var(--text-muted);"
              title="Voir les informations de l'application"
              onclick={() => (activeTab = "app")}
            >
              v{appVersion}
            </button>
          {/if}
        </div>
      </aside>

      <div class="content-pane">
        {#if closingMessage || (dockerClosedAndLaunchable && !dockerPromptDismissed) || updateProgress?.stage === "downloading" || (availableUpdate?.status === "ready" && availableUpdate.availableVersion && !updateDismissed)}
          <div class="banners-stack">
            {#if closingMessage}
              <div class="alert-info" role="status">
                <strong>{closingMessage}</strong>
              </div>
            {/if}

            {#if dockerClosedAndLaunchable && !dockerPromptDismissed && !closingMessage}
              <div class="alert-warning" role="status">
                {#if autoStartingDocker}
                  <div style="display: flex; align-items: center; gap: 10px; flex-wrap: wrap;">
                    <span class="badge badge--busy"><span class="badge__dot"></span>Démarrage…</span>
                    <span>Ouverture du moteur en cours, patientez un instant.</span>
                  </div>
                {:else}
                  <div style="display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap;">
                    <div>
                      <strong>Le moteur de démarrage n’est pas ouvert</strong>
                      <label class="checkbox-row" style="margin-top: 6px; font-size: 0.84rem;">
                        <input type="checkbox" bind:checked={rememberDockerConsent} />
                        <span>L’ouvrir automatiquement au lancement</span>
                      </label>
                      {#if dockerStartError}
                        <p style="color: var(--danger-ink); margin-top: 4px; font-weight: 600;">
                          {dockerStartError}
                        </p>
                      {/if}
                    </div>
                    <div class="actions-row">
                      <button
                        type="button"
                        class="btn btn-primary btn--sm"
                        onclick={() => startDockerAndPoll(rememberDockerConsent)}
                      >
                        Ouvrir maintenant
                      </button>
                      <button
                        type="button"
                        class="btn btn-secondary btn--sm"
                        onclick={() => (dockerPromptDismissed = true)}
                      >
                        Plus tard
                      </button>
                    </div>
                  </div>
                {/if}
              </div>
            {/if}

            {#if updateProgress?.stage === "downloading"}
              <div class="alert-info" role="status">
                Téléchargement de l’application v{updateProgress.version} ({updateProgress.percent} %) — Ianseo reste actif.
              </div>
            {/if}

            {#if availableUpdate?.status === "ready" && availableUpdate.availableVersion && !updateDismissed}
              <div
                class="alert-info"
                style="display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap;"
                role="status"
              >
                <span>
                  <strong>Mise à jour v{availableUpdate.availableVersion} prête</strong> — vos compétitions restent actives.
                </span>
                <div class="actions-row">
                  <button
                    type="button"
                    class="btn btn-primary btn--sm"
                    disabled={applyingUpdate || snapshot.activeOperation !== null}
                    onclick={applyReadyUpdateNow}
                  >
                    {applyingUpdate ? "Installation…" : "Redémarrer"}
                  </button>
                  <button
                    type="button"
                    class="btn btn-secondary btn--sm"
                    disabled={applyingUpdate}
                    onclick={() => (updateDismissed = true)}
                  >
                    Plus tard
                  </button>
                </div>
              </div>
            {/if}
          </div>
        {/if}

        <main class="main-container">
          <div id="main-panel" role="tabpanel" aria-labelledby={`tab-${activeTab}`}>
            {#if activeTab === "dashboard"}
              <Dashboard
                {snapshot}
                onRefresh={refreshSnapshot}
                onOpenLogs={openAdvancedLogs}
                onOpenNetworkSettings={() => openSettingsSection("network")}
                onOpenSecuritySettings={() => openSettingsSection("database")}
                onNotifyDone={notifyOperationDone}
              />
            {:else if activeTab === "backups"}
              <Backups
                {snapshot}
                onOpenLogs={openAdvancedLogs}
                onNotifyDone={notifyOperationDone}
              />
            {:else if activeTab === "update"}
              <Update
                {snapshot}
                onUpdated={(next) => (snapshot = next)}
                onOpenLogs={openAdvancedLogs}
                onNotifyDone={notifyOperationDone}
              />
            {:else if activeTab === "app"}
              <AppUpdate
                {snapshot}
                {appVersion}
                initialUpdate={availableUpdate}
                onUpdated={(next) => (snapshot = next)}
                onUpdateInfoChanged={(info) => (availableUpdate = info)}
              />
            {:else if activeTab === "advanced"}
              <Advanced
                {snapshot}
                initialSection={advancedSection}
                onUpdated={(next) => (snapshot = next)}
                onNotifyDone={notifyOperationDone}
              />
            {:else if activeTab === "settings"}
              <Settings
                {snapshot}
                initialSection={settingsSection}
                onUpdated={(next) => (snapshot = next)}
                onSwitchWorkspace={handleSwitchWorkspace}
                onOpenLogs={openAdvancedLogs}
                onNotifyDone={notifyOperationDone}
              />
            {/if}
          </div>
        </main>
      </div>
    </div>

    <OperationToast
      activeOperation={snapshot.activeOperation}
      progress={globalProgress}
      detailLines={globalDetailLines}
      doneMessage={globalDoneMessage}
      onDismiss={() => {
        globalDoneMessage = null;
        globalProgress = null;
      }}
    />
  {:else}
    <header class="topbar">
      <div class="topbar__brand">
        <div class="sidebar__logo-frame" style="padding: 3px 8px;">
          <img src={logoUrl} alt="Logo Ianseo Docker" class="topbar__logo" />
        </div>
        <strong style="font-size: 1.05rem;">Ianseo Docker</strong>
      </div>

      <div class="actions-row">
        <div class="theme-btn-wrap">
          <button
            type="button"
            class="icon-btn icon-btn--ghost"
            aria-label={`${themeMeta.label} — cliquer pour changer`}
            title={`${themeMeta.label} (cliquer pour changer)`}
            onclick={cycleTheme}
          >
            <Icon name={themeMeta.icon} size={18} />
          </button>
        </div>
        {#if appVersion}
          <span class="field__hint mono tabular">v{appVersion}</span>
        {/if}
      </div>
    </header>

    <main class="main-container">
      {#if loading}
        <div class="card" style="text-align: center; padding: 48px 24px;">
          <p style="font-weight: 600;">Chargement d’Ianseo…</p>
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
      {/if}
    </main>
  {/if}
</div>

{#if showCloseModal}
  <div class="modal-backdrop" role="presentation">
    <div
      class="modal-dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="close-modal-title"
    >
      <div class="modal-header">
        <h2 id="close-modal-title" style="font-size: 1.15rem;">Ianseo est encore ouvert</h2>
      </div>
      <p>
        Si des arbitres ou marqueurs utilisent encore des tablettes, laissez Ianseo actif en
        arrière-plan.
      </p>
      <div class="modal-footer" style="flex-direction: column; align-items: stretch;">
        <button
          type="button"
          class="btn btn-primary"
          disabled={closingBusy}
          onclick={() => handleConfirmClose(false)}
        >
          Laisser Ianseo actif en arrière-plan (recommandé)
        </button>
        <button
          type="button"
          class="btn btn-danger-outline"
          disabled={closingBusy}
          onclick={() => handleConfirmClose(true)}
        >
          Sauvegarder et arrêter Ianseo
        </button>
        <button
          type="button"
          class="btn btn-secondary"
          disabled={closingBusy}
          onclick={() => (showCloseModal = false)}
        >
          Annuler
        </button>
      </div>
    </div>
  </div>
{/if}
