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
  import ActivityCenter from "./components/ActivityCenter.svelte";
  import Advanced, { type AdvancedSection } from "./components/Advanced.svelte";
  import AppUpdate from "./components/AppUpdate.svelte";
  import Backups from "./components/Backups.svelte";
  import Dashboard from "./components/Dashboard.svelte";
  import ErrorCard from "./components/ErrorCard.svelte";
  import Icon, { type IconName } from "./components/Icon.svelte";
  import Settings, { type SettingsSection } from "./components/Settings.svelte";
  import Update from "./components/Update.svelte";
  import Wizard from "./components/Wizard.svelte";
  import { dismissToast, getToasts, pushToast, recordNotification, type ToastTone } from "./lib/toasts.svelte";
  import { focusTrap } from "./lib/focusTrap";
  import { prefixTimestamp } from "./lib/format";

  type ActiveTab = "dashboard" | "backups" | "update" | "app" | "advanced" | "settings";
  type ThemeChoice = "system" | "light" | "dark";

  const THEME_STORAGE_KEY = "ianseo-docker-theme";

  const primaryNav: { id: "dashboard" | "backups" | "update"; label: string; icon: IconName }[] = [
    { id: "dashboard", label: "Accueil", icon: "home" },
    { id: "backups", label: "Sauvegardes", icon: "archive" },
    { id: "update", label: "Mise à jour", icon: "update" },
  ];

  const settingsSubNav: { id: SettingsSection; label: string; icon: IconName }[] = [
    { id: "network", label: "Accès réseau", icon: "wifi" },
    { id: "backups", label: "Sauvegarde auto", icon: "clock" },
    { id: "modules", label: "Modules tiers", icon: "puzzle" },
    { id: "database", label: "Base de données", icon: "database" },
  ];

  const advancedSubNav: { id: AdvancedSection; label: string; icon: IconName; danger?: boolean }[] = [
    { id: "server", label: "Version & serveur", icon: "server" },
    { id: "sql", label: "Base SQL", icon: "file-text" },
    { id: "logs", label: "Journaux", icon: "terminal" },
    { id: "system", label: "Paramètres système", icon: "sliders" },
    { id: "reset", label: "Réinitialisation", icon: "restart", danger: true },
    { id: "uninstall", label: "Désinstallation", icon: "trash", danger: true },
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

  // Live operation progress & ActivityCenter handle
  let globalProgress = $state<ProgressEvent | null>(null);
  let globalDetailLines = $state<string[]>([]);
  let securityWarningDismissed = $state(false);
  let activityCenterRef = $state<{ openOn: (target?: number | "live" | null) => void } | null>(null);

  // Single-button theme cycler with popup label
  let theme = $state<ThemeChoice>("system");
  let themePopupVisible = $state(false);
  let themePopupTimer: number | null = null;

  // System popups deduplication for ActivityCenter history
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

  let refreshInFlight = false;

  function toastIcon(tone: ToastTone): IconName {
    if (tone === "success") return "check-circle";
    if (tone === "warning") return "alert";
    return "info";
  }

  function notifyOperationDone(message: string) {
    const details = globalDetailLines.length > 0 ? [...globalDetailLines] : undefined;
    globalProgress = null;
    pushToast({
      tone: "success",
      message,
      details,
      actionLabel: details ? "Voir" : undefined,
      onAction: details ? (id) => activityCenterRef?.openOn(id) : undefined,
    });
    refreshSnapshot();
  }

  function openSettingsSection(section: SettingsSection) {
    settingsSection = section;
    settingsMenuOpen = true;
    advancedMenuOpen = false;
    activeTab = "settings";
  }

  function openAdvancedSection(section: AdvancedSection) {
    advancedSection = section;
    advancedMenuOpen = true;
    settingsMenuOpen = false;
    activeTab = "advanced";
  }

  function toggleSettingsMenu() {
    settingsMenuOpen = !settingsMenuOpen;
    if (settingsMenuOpen) {
      advancedMenuOpen = false;
      if (activeTab !== "settings") {
        activeTab = "settings";
      }
    }
  }

  function toggleAdvancedMenu() {
    advancedMenuOpen = !advancedMenuOpen;
    if (advancedMenuOpen) {
      settingsMenuOpen = false;
      if (activeTab !== "advanced") {
        activeTab = "advanced";
      }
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
    } catch (e) {
      applyingUpdate = false;
      pushToast({
        tone: "warning",
        title: "Installation impossible",
        message: normalizeAppError(e).message,
      });
    }
  }

  async function handleConfirmClose(stopStackAndDocker: boolean) {
    if (closingBusy) return;
    closingBusy = true;
    showCloseModal = false;
    try {
      await closeAppNow(stopStackAndDocker);
    } catch (e) {
      closingBusy = false;
      pushToast({
        tone: "warning",
        title: "Fermeture interrompue",
        message: normalizeAppError(e).message,
      });
    }
  }

  async function startDockerAndPoll(remember: boolean) {
    if (autoStartingDocker) return;
    autoStartingDocker = true;
    dockerStartError = null;
    try {
      await launchDockerWithConsent(remember);
      let ready = false;
      for (let i = 0; i < 45; i++) {
        await new Promise((r) => setTimeout(r, 2000));
        await refreshSnapshot();
        if (snapshot?.docker.daemonRunning) {
          dockerPromptDismissed = false;
          ready = true;
          break;
        }
      }
      if (ready) {
        pushToast({
          tone: "success",
          message: "Docker est démarré ! Vous pouvez maintenant démarrer Ianseo.",
        });
      }
    } catch (e) {
      dockerStartError = normalizeAppError(e).message;
    } finally {
      autoStartingDocker = false;
    }
  }

  async function runBackgroundAutoUpdateCheck() {
    if (snapshot?.autoUpdateApp === false) return;
    try {
      const info = await checkAppUpdate();
      if (info.status === "ready") {
        availableUpdate = info;
        return;
      }
      if (info.status !== "available") return;
      availableUpdate = info;

      const ready = await downloadAppUpdate();
      if (ready.status === "ready") {
        availableUpdate = ready;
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
        lastOpName = ev.operation;
      }
      globalProgress = ev;
      if (ev.detailLine) {
        globalDetailLines = [...globalDetailLines.slice(-149), prefixTimestamp(ev.detailLine)];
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
      // and every 12.5s when idle.
      if (snapshot.activeOperation !== null || pollTick % 5 === 0) {
        refreshSnapshot();
      }
    }, 2500);

    return () => {
      window.clearInterval(timer);
      if (themePopupTimer !== null) window.clearTimeout(themePopupTimer);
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
                  <Icon name={sub.icon} size={14} />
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
                  <Icon name={sub.icon} size={14} />
                  <span>{sub.label}</span>
                </button>
              {/each}
            </div>
          {/if}
        </nav>

        <!-- Centre d'activité style Arcane -->
        <ActivityCenter
          bind:this={activityCenterRef}
          activeOperation={snapshot.activeOperation}
          progress={globalProgress}
          detailLines={globalDetailLines}
        />

        <!-- Pied de sidebar : Thème à gauche, Version + icône (!) « Plus sur l'app » à droite -->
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
              progress={globalProgress}
              onRefresh={refreshSnapshot}
              onOpenLogs={() => openAdvancedSection("logs")}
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
        <div class="sonner-toast sonner-toast--info" role="status" aria-live="polite">
          <span class="activity-glyph activity-glyph--info">
            <Icon name="info" size={14} />
          </span>
          <div class="sonner-toast__body">
            <span class="sonner-toast__title">{closingMessage}</span>
          </div>
        </div>
      {/if}

      {#if dockerClosedAndLaunchable && !dockerPromptDismissed && !closingMessage}
        <div class="sonner-toast sonner-toast--warning sonner-toast--rich" role="status" aria-live="polite">
          <div class="sonner-toast__top">
            <span class="activity-glyph activity-glyph--warning">
              <Icon name="alert" size={14} />
            </span>
            <div class="sonner-toast__body">
              {#if autoStartingDocker}
                <span class="sonner-toast__title">Lancement de Docker…</span>
                <span class="sonner-toast__desc">Patientez un instant.</span>
              {:else}
                <span class="sonner-toast__title">Moteur Docker fermé</span>
                <label class="checkbox-row" style="margin-top: 4px; font-size: 0.78rem;">
                  <input type="checkbox" bind:checked={rememberDockerConsent} />
                  <span>L’ouvrir automatiquement</span>
                </label>
                {#if dockerStartError}
                  <span class="sonner-toast__desc" style="color: var(--danger-ink); font-weight: 600;">
                    {dockerStartError}
                  </span>
                {/if}
              {/if}
            </div>
            {#if !autoStartingDocker}
              <button
                type="button"
                class="sonner-toast__close"
                aria-label="Fermer la notification"
                title="Plus tard"
                onclick={() => (dockerPromptDismissed = true)}
              >
                <Icon name="x" size={13} />
              </button>
            {/if}
          </div>
          {#if !autoStartingDocker}
            <div class="sonner-toast__footer">
              <button
                type="button"
                class="sonner-toast__btn sonner-toast__btn--primary"
                onclick={() => startDockerAndPoll(rememberDockerConsent)}
              >
                Lancer Docker
              </button>
            </div>
          {/if}
        </div>
      {/if}

      {#if snapshot.securityWarnings.highRisk && !securityWarningDismissed}
        <div class="sonner-toast sonner-toast--warning" role="alert">
          <span class="activity-glyph activity-glyph--warning">
            <Icon name="lock" size={14} />
          </span>
          <div class="sonner-toast__body">
            <span class="sonner-toast__title">Mots de passe par défaut</span>
            <span class="sonner-toast__desc">À personnaliser avant un Wi-Fi partagé.</span>
          </div>
          <button
            type="button"
            class="sonner-toast__btn"
            onclick={() => {
              securityWarningDismissed = true;
              openSettingsSection("database");
            }}
          >
            Sécuriser
          </button>
          <button
            type="button"
            class="sonner-toast__close"
            aria-label="Fermer l’alerte sécurité"
            title="Masquer"
            onclick={() => (securityWarningDismissed = true)}
          >
            <Icon name="x" size={13} />
          </button>
        </div>
      {/if}

      {#if updateProgress?.stage === "downloading"}
        <div class="sonner-toast sonner-toast--info sonner-toast--progress" role="status" aria-live="polite">
          <span class="activity-glyph activity-glyph--running">
            <Icon name="download" size={14} />
          </span>
          <div class="sonner-toast__body">
            <span class="sonner-toast__title">Mise à jour v{updateProgress.version}</span>
            <span class="sonner-toast__desc">Téléchargement en arrière-plan…</span>
          </div>
          <span class="sonner-toast__pct tabular">{updateProgress.percent} %</span>
          <div class="sonner-toast__bar">
            <div class="sonner-toast__bar-fill" style="width: {updateProgress.percent}%;"></div>
          </div>
        </div>
      {/if}

      {#if availableUpdate?.status === "ready" && availableUpdate.availableVersion && !updateDismissed}
        <div class="sonner-toast sonner-toast--info" role="status" aria-live="polite">
          <span class="activity-glyph activity-glyph--info">
            <Icon name="update" size={14} />
          </span>
          <div class="sonner-toast__body">
            <span class="sonner-toast__title">Mise à jour v{availableUpdate.availableVersion} prête</span>
            <span class="sonner-toast__desc">Vos compétitions restent actives.</span>
          </div>
          <button
            type="button"
            class="sonner-toast__btn sonner-toast__btn--primary"
            disabled={applyingUpdate || snapshot.activeOperation !== null}
            onclick={applyReadyUpdateNow}
          >
            {applyingUpdate ? "…" : "Redémarrer"}
          </button>
          <button
            type="button"
            class="sonner-toast__close"
            aria-label="Fermer la notification de mise à jour"
            title="Plus tard"
            disabled={applyingUpdate}
            onclick={() => (updateDismissed = true)}
          >
            <Icon name="x" size={13} />
          </button>
        </div>
      {/if}

      {#each getToasts() as toast (toast.id)}
        <div
          class={["sonner-toast", `sonner-toast--${toast.tone}`]}
          role={toast.tone === "warning" ? "alert" : "status"}
          aria-live="polite"
        >
          <span class={["activity-glyph", `activity-glyph--${toast.tone}`]}>
            <Icon name={toastIcon(toast.tone)} size={14} />
          </span>
          <div class="sonner-toast__body">
            {#if toast.title}
              <span class="sonner-toast__title">{toast.title}</span>
              <span class="sonner-toast__desc">{toast.message}</span>
            {:else}
              <span class="sonner-toast__title">{toast.message}</span>
            {/if}
          </div>
          {#if toast.actionLabel && toast.onAction}
            <button
              type="button"
              class="sonner-toast__btn"
              onclick={() => {
                toast.onAction?.(toast.id);
                dismissToast(toast.id);
              }}
            >
              {toast.actionLabel}
            </button>
          {/if}
          <button
            type="button"
            class="sonner-toast__close"
            aria-label="Fermer la notification"
            title="Fermer"
            onclick={() => dismissToast(toast.id)}
          >
            <Icon name="x" size={13} />
          </button>
        </div>
      {/each}

      {#if snapshot.activeOperation}
        <button
          type="button"
          class="sonner-toast sonner-toast--info sonner-toast--progress sonner-toast--clickable"
          aria-label="Voir l’opération en cours dans le centre d’activité"
          onclick={() => activityCenterRef?.openOn("live")}
        >
          <span class="activity-glyph activity-glyph--running">
            <Icon name="activity" size={14} />
          </span>
          <span class="sonner-toast__body">
            <span class="sonner-toast__title">
              {globalProgress?.label ?? snapshot.activeOperation.label}
            </span>
          </span>
          {#if globalProgress}
            <span class="sonner-toast__pct tabular">{globalProgress.percent} %</span>
          {/if}
          <span class="sonner-toast__bar" aria-hidden="true">
            {#if globalProgress}
              <span class="sonner-toast__bar-fill" style="width: {globalProgress.percent}%;"></span>
            {:else}
              <span class="sonner-toast__bar-fill sonner-toast__bar-fill--indeterminate"></span>
            {/if}
          </span>
        </button>
      {/if}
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
          <h1 style="font-size: 1.25rem; margin-bottom: 6px;">Ianseo Docker</h1>
          <p style="font-weight: 600;">Chargement d’Ianseo…</p>
        </div>
      {:else if initError}
        <h1 class="sr-only">Ianseo Docker — Erreur d’initialisation</h1>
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
      {@attach focusTrap}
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
