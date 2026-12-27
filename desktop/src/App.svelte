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
  import {
    clearToastHistory,
    dismissToast,
    getToastHistory,
    getToasts,
    getUnreadHistoryCount,
    markHistoryRead,
    recordNotification,
  } from "./lib/toasts.svelte";

  type ActiveTab = "dashboard" | "backups" | "update" | "app" | "advanced" | "settings";
  type ThemeChoice = "system" | "light" | "dark";

  const THEME_STORAGE_KEY = "ianseo-docker-theme";

  const primaryNav: { id: "dashboard" | "backups" | "update"; label: string; icon: IconName }[] = [
    { id: "dashboard", label: "Accueil", icon: "home" },
    { id: "backups", label: "Sauvegardes", icon: "archive" },
    { id: "update", label: "Mise à jour", icon: "update" },
  ];

  const settingsSubNav: { id: SettingsSection; label: string }[] = [
    { id: "network", label: "Accès réseau" },
    { id: "backups", label: "Sauvegarde auto" },
    { id: "modules", label: "Modules tiers" },
    { id: "database", label: "Base de données" },
  ];

  const advancedSubNav: { id: AdvancedSection; label: string; danger?: boolean }[] = [
    { id: "server", label: "Version & serveur" },
    { id: "sql", label: "Base SQL" },
    { id: "logs", label: "Journaux" },
    { id: "system", label: "Paramètres système" },
    { id: "reset", label: "Réinitialisation", danger: true },
  ];

  let snapshot = $state<DashboardSnapshot | null>(null);
  let loading = $state(true);
  let initError = $state<AppError | null>(null);
  let activeTab = $state<ActiveTab>("dashboard");
  let settingsSection = $state<SettingsSection>("network");
  let advancedSection = $state<AdvancedSection>("server");
  let settingsMenuOpen = $state(false);
  let advancedMenuOpen = $state(false);
  let appVersion = $state("");

  // Desktop app update state & footer popup
  let availableUpdate = $state<AppUpdateInfo | null>(null);
  let updateProgress = $state<AppUpdateProgressEvent | null>(null);
  let updateDismissed = $state(false);
  let applyingUpdate = $state(false);
  let appInfoPopupVisible = $state(false);

  // Global bottom-right progress & live console popup
  let globalProgress = $state<ProgressEvent | null>(null);
  let globalDetailLines = $state<string[]>([]);
  let globalDoneMessage = $state<string | null>(null);
  let toastAutoHideTimer: number | null = null;
  let securityWarningDismissed = $state(false);

  // Single-button theme cycler with popup label
  let theme = $state<ThemeChoice>("system");
  let themePopupVisible = $state(false);
  let themePopupTimer: number | null = null;

  // Notification / popup history drawer
  let showHistoryModal = $state(false);
  let historyPopupVisible = $state(false);
  let expandedHistoryIds = $state<number[]>([]);
  const recordedSystemPopups = new Set<string>();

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

  const lifecycleStatus = $derived.by(
    (): { label: string; tone: "healthy" | "busy" | "error" | "stopped" } => {
      switch (snapshot?.lifecycle) {
        case "healthy":
          return { label: "En ligne", tone: "healthy" };
        case "building":
        case "starting":
        case "updating":
        case "degraded":
          return { label: "En cours…", tone: "busy" };
        case "dockerUnavailable":
        case "error":
          return { label: "Erreur", tone: "error" };
        default:
          return { label: "Arrêté", tone: "stopped" };
      }
    },
  );

  const wifiActive = $derived(Boolean(snapshot?.securityWarnings.exposedOnLan));
  const toastHistory = $derived(getToastHistory());
  const unreadHistoryCount = $derived(getUnreadHistoryCount());

  const themeMeta = $derived.by((): { icon: IconName; label: string } => {
    if (theme === "light") return { icon: "sun", label: "Thème : Clair" };
    if (theme === "dark") return { icon: "moon", label: "Thème : Sombre" };
    return { icon: "monitor", label: "Thème : Automatique" };
  });

  $effect(() => {
    if (dockerClosedAndLaunchable && !closingMessage && !recordedSystemPopups.has("docker-closed")) {
      recordedSystemPopups.add("docker-closed");
      recordNotification({
        tone: "warning",
        title: "Le moteur Docker n’est pas ouvert",
        message: "Ouvrez Docker pour démarrer Ianseo.",
      });
    }
    if (snapshot?.securityWarnings.highRisk && !recordedSystemPopups.has("security-default-pwd")) {
      recordedSystemPopups.add("security-default-pwd");
      recordNotification({
        tone: "warning",
        title: "Mots de passe par défaut sur le réseau",
        message: "Personnalisez-les avant une compétition sur Wi-Fi partagé.",
      });
    }
    if (
      availableUpdate?.status === "ready" &&
      availableUpdate.availableVersion &&
      !recordedSystemPopups.has(`app-update:${availableUpdate.availableVersion}`)
    ) {
      recordedSystemPopups.add(`app-update:${availableUpdate.availableVersion}`);
      recordNotification({
        tone: "info",
        title: `Mise à jour v${availableUpdate.availableVersion} prête`,
        message: "Vos compétitions restent actives.",
      });
    }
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

  function openHistoryModal() {
    showHistoryModal = true;
    markHistoryRead();
  }

  function toggleHistoryDetails(id: number) {
    if (expandedHistoryIds.includes(id)) {
      expandedHistoryIds = expandedHistoryIds.filter((item) => item !== id);
    } else {
      expandedHistoryIds = [...expandedHistoryIds, id];
    }
  }

  function formatHistoryTimestamp(ts: number): string {
    const date = new Date(ts);
    const now = new Date();
    const isSameDay =
      date.getFullYear() === now.getFullYear() &&
      date.getMonth() === now.getMonth() &&
      date.getDate() === now.getDate();
    const timePart = new Intl.DateTimeFormat("fr-FR", {
      hour: "2-digit",
      minute: "2-digit",
    }).format(date);
    if (isSameDay) return timePart;
    const dayPart = new Intl.DateTimeFormat("fr-FR", {
      day: "numeric",
      month: "short",
    }).format(date);
    return `${dayPart} à ${timePart}`;
  }

  let refreshInFlight = false;

  function notifyOperationDone(message: string) {
    globalDoneMessage = message;
    globalProgress = null;
    recordNotification({
      tone: "success",
      message,
      details: globalDetailLines.length > 0 ? [...globalDetailLines] : undefined,
    });
    if (showHistoryModal) {
      markHistoryRead();
    }
    refreshSnapshot();
    if (toastAutoHideTimer !== null) window.clearTimeout(toastAutoHideTimer);
    toastAutoHideTimer = window.setTimeout(() => {
      if (snapshot?.activeOperation === null) {
        globalDoneMessage = null;
      }
      toastAutoHideTimer = null;
    }, 5000);
  }

  function openSettingsSection(section: SettingsSection) {
    settingsSection = section;
    settingsMenuOpen = true;
    activeTab = "settings";
  }

  function openAdvancedSection(section: AdvancedSection) {
    advancedSection = section;
    advancedMenuOpen = true;
    activeTab = "advanced";
  }

  function toggleSettingsMenu() {
    settingsMenuOpen = !settingsMenuOpen;
    if (settingsMenuOpen && activeTab !== "settings") {
      activeTab = "settings";
    }
  }

  function toggleAdvancedMenu() {
    advancedMenuOpen = !advancedMenuOpen;
    if (advancedMenuOpen && activeTab !== "advanced") {
      activeTab = "advanced";
    }
  }

  function handleGlobalKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      if (showHistoryModal) {
        showHistoryModal = false;
      } else if (showCloseModal && !closingBusy) {
        showCloseModal = false;
      }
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
    if (refreshInFlight) return;
    refreshInFlight = true;
    try {
      const next = await getDashboardSnapshot();
      snapshot = next;
      if (next.activeOperation === null) {
        globalProgress = null;
      }
      initError = null;
      if (
        !attemptedAutoStartOnBoot &&
        next.autoStartDockerConsent &&
        next.docker.dockerFound &&
        !next.docker.daemonRunning &&
        next.docker.canLaunchDesktop
      ) {
        attemptedAutoStartOnBoot = true;
        startDockerAndPoll(true);
      }
    } catch (e) {
      initError = normalizeAppError(e);
    } finally {
      loading = false;
      refreshInFlight = false;
    }
  }

  async function handleSwitchWorkspace() {
    await resetWorkspaceSelection();
    activeTab = "dashboard";
    await refreshSnapshot();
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
        const hasTs =
          /^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}/.test(ev.detailLine) ||
          /^\[?\d{2}:\d{2}:\d{2}\]?\s/.test(ev.detailLine);
        const entry = hasTs
          ? ev.detailLine
          : `${new Date().toTimeString().slice(0, 8)} ${ev.detailLine}`;
        globalDetailLines = [...globalDetailLines.slice(-149), entry];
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

    let pollTick = 0;
    const timer = window.setInterval(() => {
      if (document.hidden || !snapshot || showWizard) return;
      pollTick += 1;
      // Poll every 2.5s while an operation is active so completion is detected promptly,
      // and every 7.5s when idle.
      if (snapshot.activeOperation !== null || pollTick % 3 === 0) {
        refreshSnapshot();
      }
    }, 2500);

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

        <div class="sidebar__status" aria-label="État du serveur">
          <span class="status-dot-item">
            <span class={["status-dot", `status-dot--${lifecycleStatus.tone}`]}></span>
            <span>{lifecycleStatus.label}</span>
          </span>
          <button
            type="button"
            class="status-dot-item status-dot-item--link"
            title={wifiActive
              ? "Accès Wi-Fi actif — ouvrir les réglages réseau"
              : "Accès local uniquement — ouvrir les réglages réseau"}
            onclick={() => openSettingsSection("network")}
          >
            <span class={["status-dot", wifiActive ? "status-dot--healthy" : "status-dot--stopped"]}></span>
            <span>{wifiActive ? "Wi-Fi actif" : "Local"}</span>
          </button>
        </div>

        <nav class="nav-rail" aria-label="Sections">
          <!-- Pages principales simples -->
          {#each primaryNav as tab}
            <button
              type="button"
              aria-current={activeTab === tab.id ? "page" : undefined}
              class={["nav-item", activeTab === tab.id && "nav-item--active"]}
              onclick={() => (activeTab = tab.id)}
            >
              <Icon name={tab.icon} size={17} />
              <span>{tab.label}</span>
            </button>
          {/each}

          <hr class="nav-divider" />

          <!-- Menu Réglages (dépliable dans la sidebar) -->
          <button
            type="button"
            aria-expanded={settingsMenuOpen}
            class={["nav-item", activeTab === "settings" && !settingsMenuOpen && "nav-item--active"]}
            onclick={toggleSettingsMenu}
          >
            <Icon name="settings" size={17} />
            <span>Réglages</span>
            <span class="nav-item__chevron">
              <Icon name={settingsMenuOpen ? "chevron-up" : "chevron-down"} size={15} />
            </span>
          </button>

          {#if settingsMenuOpen}
            <div class="nav-sublist" role="group" aria-label="Sous-sections Réglages">
              {#each settingsSubNav as sub}
                <button
                  type="button"
                  aria-current={activeTab === "settings" && settingsSection === sub.id ? "page" : undefined}
                  class={[
                    "nav-subitem",
                    activeTab === "settings" && settingsSection === sub.id && "nav-subitem--active",
                  ]}
                  onclick={() => openSettingsSection(sub.id)}
                >
                  <span>{sub.label}</span>
                </button>
              {/each}
            </div>
          {/if}

          <!-- Menu Avancé (icône burger, dépliable dans la sidebar, bords arrondis identiques) -->
          <button
            type="button"
            aria-expanded={advancedMenuOpen}
            class={["nav-item", activeTab === "advanced" && !advancedMenuOpen && "nav-item--active"]}
            onclick={toggleAdvancedMenu}
          >
            <Icon name="menu" size={17} />
            <span>Avancé</span>
            <span class="nav-item__chevron">
              <Icon name={advancedMenuOpen ? "chevron-up" : "chevron-down"} size={15} />
            </span>
          </button>

          {#if advancedMenuOpen}
            <div class="nav-sublist" role="group" aria-label="Sous-sections Avancé">
              {#each advancedSubNav as sub}
                <button
                  type="button"
                  aria-current={activeTab === "advanced" && advancedSection === sub.id ? "page" : undefined}
                  class={[
                    "nav-subitem",
                    sub.danger && "nav-subitem--danger",
                    activeTab === "advanced" &&
                      advancedSection === sub.id &&
                      (sub.danger ? "nav-subitem--danger-active" : "nav-subitem--active"),
                  ]}
                  onclick={() => openAdvancedSection(sub.id)}
                >
                  <span>{sub.label}</span>
                </button>
              {/each}
            </div>
          {/if}
        </nav>

        <!-- Pied de sidebar : Thème + Historique à gauche, Version + icône (!) « Plus sur l'app » à droite -->
        <div class="sidebar__footer">
          <div class="sidebar__footer-actions">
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

            <div class="theme-btn-wrap">
              <button
                type="button"
                class={[
                  "icon-btn",
                  showHistoryModal ? "icon-btn--active" : "icon-btn--ghost",
                ]}
                style="position: relative;"
                aria-label="Historique des notifications"
                aria-haspopup="dialog"
                aria-expanded={showHistoryModal}
                onclick={openHistoryModal}
                onmouseenter={() => (historyPopupVisible = true)}
                onmouseleave={() => (historyPopupVisible = false)}
                onfocus={() => (historyPopupVisible = true)}
                onblur={() => (historyPopupVisible = false)}
              >
                <Icon name="bell" size={18} />
                {#if unreadHistoryCount > 0}
                  <span
                    class="icon-btn__badge"
                    aria-label={`${unreadHistoryCount} nouvelle(s) notification(s)`}
                  ></span>
                {/if}
              </button>
              {#if historyPopupVisible}
                <span class="theme-popup" role="tooltip">Historique des notifications</span>
              {/if}
            </div>
          </div>

          <div class="sidebar__version-group">
            {#if appVersion}
              <span class="field__hint mono tabular" style="font-size: 0.76rem;">v{appVersion}</span>
            {/if}

            <div class="theme-btn-wrap">
              <button
                type="button"
                class={[
                  "icon-btn",
                  activeTab === "app" ? "icon-btn--active" : "icon-btn--ghost",
                ]}
                style="position: relative;"
                aria-label="Plus sur l’app"
                aria-current={activeTab === "app" ? "page" : undefined}
                onclick={() => (activeTab = "app")}
                onmouseenter={() => (appInfoPopupVisible = true)}
                onmouseleave={() => (appInfoPopupVisible = false)}
                onfocus={() => (appInfoPopupVisible = true)}
                onblur={() => (appInfoPopupVisible = false)}
              >
                <Icon name="alert-circle" size={18} />
                {#if hasAppUpdateBadge}
                  <span class="icon-btn__badge" aria-label="Mise à jour disponible"></span>
                {/if}
              </button>

              {#if appInfoPopupVisible}
                <span class="theme-popup theme-popup--right" role="tooltip">
                  {hasAppUpdateBadge ? "Mise à jour — Plus sur l’app" : "Plus sur l’app"}
                </span>
              {/if}
            </div>
          </div>
        </div>
      </aside>

      <div class="content-pane">
        <main class="main-container">
          {#if activeTab === "dashboard"}
            <Dashboard
              {snapshot}
              onRefresh={refreshSnapshot}
              onOpenLogs={() => openAdvancedSection("logs")}
              onOpenNetworkSettings={() => openSettingsSection("network")}
              onOpenSecuritySettings={() => openSettingsSection("database")}
              onNotifyDone={notifyOperationDone}
            />
          {:else if activeTab === "backups"}
            <Backups
              {snapshot}
              onUpdated={(next) => (snapshot = next)}
              onRefresh={refreshSnapshot}
              onOpenLogs={() => openAdvancedSection("logs")}
              onNotifyDone={notifyOperationDone}
            />
          {:else if activeTab === "update"}
            <Update
              {snapshot}
              onUpdated={(next) => (snapshot = next)}
              onOpenLogs={() => openAdvancedSection("logs")}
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
              section={advancedSection}
              onSelectSection={(sec) => openAdvancedSection(sec)}
              onUpdated={(next) => (snapshot = next)}
              onNotifyDone={notifyOperationDone}
            />
          {:else if activeTab === "settings"}
            <Settings
              {snapshot}
              section={settingsSection}
              onUpdated={(next) => (snapshot = next)}
              onSwitchWorkspace={handleSwitchWorkspace}
              onOpenLogs={() => openAdvancedSection("logs")}
              onNotifyDone={notifyOperationDone}
            />
          {/if}
        </main>
      </div>
    </div>

    <div class="toast-stack" aria-label="Notifications">
      {#if closingMessage}
        <aside class="toast toast--info" role="status" aria-live="polite">
          <div class="toast__row">
            <div class="toast__content">
              <span class="toast__dot"></span>
              <div class="toast__text">
                <span class="toast__title">{closingMessage}</span>
              </div>
            </div>
          </div>
        </aside>
      {/if}

      {#if dockerClosedAndLaunchable && !dockerPromptDismissed && !closingMessage}
        <aside class="toast toast--warning" role="status" aria-live="polite">
          <div class="toast__row">
            <div class="toast__content">
              <span class="toast__dot"></span>
              <div class="toast__text">
                {#if autoStartingDocker}
                  <span class="toast__title">Ouverture du moteur Docker…</span>
                  <span class="toast__msg">Patientez un instant.</span>
                {:else}
                  <span class="toast__title">Le moteur Docker n’est pas ouvert</span>
                  <label class="checkbox-row" style="margin-top: 5px; font-size: 0.8rem;">
                    <input type="checkbox" bind:checked={rememberDockerConsent} />
                    <span>L’ouvrir automatiquement au lancement</span>
                  </label>
                  {#if dockerStartError}
                    <div style="color: var(--danger-ink); margin-top: 4px; font-weight: 600;">
                      {dockerStartError}
                    </div>
                  {/if}
                {/if}
              </div>
            </div>
            {#if !autoStartingDocker}
              <button
                type="button"
                class="icon-btn icon-btn--xs"
                aria-label="Fermer la notification"
                title="Plus tard"
                onclick={() => (dockerPromptDismissed = true)}
              >
                <Icon name="x" size={14} />
              </button>
            {/if}
          </div>
          {#if !autoStartingDocker}
            <div class="toast__actions">
              <button
                type="button"
                class="btn btn-primary btn--sm"
                onclick={() => startDockerAndPoll(rememberDockerConsent)}
              >
                Ouvrir maintenant
              </button>
            </div>
          {/if}
        </aside>
      {/if}

      {#if snapshot.securityWarnings.highRisk && !securityWarningDismissed}
        <aside class="toast toast--warning" role="alert">
          <div class="toast__row">
            <div class="toast__content">
              <span class="toast__dot"></span>
              <div class="toast__text">
                <span class="toast__title">Mots de passe par défaut sur le réseau</span>
                <span class="toast__msg">Personnalisez-les avant une compétition sur Wi-Fi partagé.</span>
              </div>
            </div>
            <button
              type="button"
              class="icon-btn icon-btn--xs"
              aria-label="Fermer l’alerte sécurité"
              title="Masquer"
              onclick={() => (securityWarningDismissed = true)}
            >
              <Icon name="x" size={14} />
            </button>
          </div>
          <div class="toast__actions">
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              onclick={() => {
                securityWarningDismissed = true;
                openSettingsSection("database");
              }}
            >
              Sécuriser maintenant
            </button>
          </div>
        </aside>
      {/if}

      {#if updateProgress?.stage === "downloading"}
        <aside class="toast toast--info" role="status" aria-live="polite">
          <div class="toast__row">
            <div class="toast__content">
              <span class="toast__dot"></span>
              <div class="toast__text">
                <span class="toast__title">Mise à jour v{updateProgress.version} ({updateProgress.percent} %)</span>
                <span class="toast__msg">Téléchargement en arrière-plan — Ianseo reste actif.</span>
              </div>
            </div>
          </div>
        </aside>
      {/if}

      {#if availableUpdate?.status === "ready" && availableUpdate.availableVersion && !updateDismissed}
        <aside class="toast toast--info" role="status" aria-live="polite">
          <div class="toast__row">
            <div class="toast__content">
              <span class="toast__dot"></span>
              <div class="toast__text">
                <span class="toast__title">Mise à jour v{availableUpdate.availableVersion} prête</span>
                <span class="toast__msg">Vos compétitions restent actives.</span>
              </div>
            </div>
            <button
              type="button"
              class="icon-btn icon-btn--xs"
              aria-label="Fermer la notification de mise à jour"
              title="Plus tard"
              disabled={applyingUpdate}
              onclick={() => (updateDismissed = true)}
            >
              <Icon name="x" size={14} />
            </button>
          </div>
          <div class="toast__actions">
            <button
              type="button"
              class="btn btn-primary btn--sm"
              disabled={applyingUpdate || snapshot.activeOperation !== null}
              onclick={applyReadyUpdateNow}
            >
              {applyingUpdate ? "Installation…" : "Redémarrer"}
            </button>
          </div>
        </aside>
      {/if}

      {#each getToasts() as toast (toast.id)}
        <aside
          class={["toast", `toast--${toast.tone}`]}
          role={toast.tone === "warning" ? "alert" : "status"}
          aria-live="polite"
        >
          <div class="toast__row">
            <div class="toast__content">
              <span class="toast__dot"></span>
              <div class="toast__text">
                {#if toast.title}
                  <span class="toast__title">{toast.title}</span>
                {/if}
                <span class={toast.title ? "toast__msg" : "toast__title"}>{toast.message}</span>
              </div>
            </div>
            <button
              type="button"
              class="icon-btn icon-btn--xs"
              aria-label="Fermer la notification"
              title="Fermer"
              onclick={() => dismissToast(toast.id)}
            >
              <Icon name="x" size={14} />
            </button>
          </div>
          {#if toast.actionLabel && toast.onAction}
            <div class="toast__actions">
              <button
                type="button"
                class="btn btn-secondary btn--sm"
                onclick={() => {
                  toast.onAction?.();
                  dismissToast(toast.id);
                }}
              >
                {toast.actionLabel}
              </button>
            </div>
          {/if}
        </aside>
      {/each}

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
    </div>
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

{#if showHistoryModal}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="modal-backdrop"
    onclick={(e) => {
      if (e.target === e.currentTarget) showHistoryModal = false;
    }}
  >
    <div
      class="modal-dialog modal-dialog--wide"
      role="dialog"
      aria-modal="true"
      aria-labelledby="history-modal-title"
    >
      <div class="modal-header">
        <div class="title-row">
          <Icon name="bell" size={18} />
          <h2 id="history-modal-title" style="font-size: 1.15rem;">Historique des notifications</h2>
        </div>
        <div class="actions-row">
          {#if toastHistory.length > 0}
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              onclick={() => {
                clearToastHistory();
                expandedHistoryIds = [];
              }}
            >
              <Icon name="trash" size={14} />
              <span>Effacer</span>
            </button>
          {/if}
          <button
            type="button"
            class="icon-btn icon-btn--sm icon-btn--ghost"
            aria-label="Fermer"
            onclick={() => (showHistoryModal = false)}
          >
            <Icon name="x" size={17} />
          </button>
        </div>
      </div>

      {#if toastHistory.length === 0}
        <p class="field__hint" style="padding: 18px 0; text-align: center;">
          Aucune notification enregistrée pour le moment.
        </p>
      {:else}
        <div class="history-list">
          {#each toastHistory as entry (entry.id)}
            <div class="history-item">
              <div class="history-item__row">
                <span class={["status-dot", `status-dot--${entry.tone === "success" ? "healthy" : entry.tone === "warning" ? "busy" : "info"}`]}></span>
                <div class="history-item__body">
                  {#if entry.title}
                    <div class="history-item__title">{entry.title}</div>
                  {/if}
                  <div class={entry.title ? "history-item__msg" : "history-item__title"}>
                    {entry.message}
                  </div>
                </div>
                <span class="history-item__time tabular">{formatHistoryTimestamp(entry.timestamp)}</span>
              </div>

              {#if entry.details && entry.details.length > 0}
                <div class="history-item__details-wrap">
                  <button
                    type="button"
                    class="btn-link"
                    style="padding: 2px 0; font-size: 0.78rem;"
                    onclick={() => toggleHistoryDetails(entry.id)}
                  >
                    <Icon name="terminal" size={13} />
                    <span>
                      {expandedHistoryIds.includes(entry.id)
                        ? "Masquer la console"
                        : `Voir les détails (${entry.details.length})`}
                    </span>
                  </button>
                  {#if expandedHistoryIds.includes(entry.id)}
                    <pre class="op-toast__console">{entry.details.join("\n")}</pre>
                  {/if}
                </div>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
{/if}
