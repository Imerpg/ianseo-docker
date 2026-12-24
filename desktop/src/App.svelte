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
    openExternalUrl,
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

  type ActiveTab = "dashboard" | "backups" | "update" | "logs" | "settings" | "reset";
  type ThemeChoice = "system" | "light" | "dark";

  const THEME_STORAGE_KEY = "ianseo-docker-theme";

  const navTabs: { id: ActiveTab; label: string; danger?: boolean }[] = [
    { id: "dashboard", label: "Tableau de bord" },
    { id: "backups", label: "Sauvegardes" },
    { id: "update", label: "Mises à jour" },
    { id: "logs", label: "Journaux" },
    { id: "settings", label: "Réglages" },
    { id: "reset", label: "Réinitialisation", danger: true },
  ];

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

  // Theme preference (persisted locally, 100% offline)
  let theme = $state<ThemeChoice>("system");

  // Docker auto-start with consent & safe exit confirmation modal
  let closingMessage = $state<string | null>(null);
  let showCloseModal = $state(false);
  let closingBusy = $state(false);
  let showAboutModal = $state(false);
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

  function applyTheme(choice: ThemeChoice) {
    theme = choice;
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, choice);
    } catch {
      // Ignore storage failures in restricted contexts
    }
    const root = document.documentElement;
    if (choice === "system") {
      root.removeAttribute("data-theme");
    } else {
      root.setAttribute("data-theme", choice);
    }
  }

  function handleNavKeydown(event: KeyboardEvent, index: number) {
    let nextIndex: number | null = null;
    if (event.key === "ArrowDown" || event.key === "ArrowRight") {
      nextIndex = (index + 1) % navTabs.length;
    } else if (event.key === "ArrowUp" || event.key === "ArrowLeft") {
      nextIndex = (index - 1 + navTabs.length) % navTabs.length;
    } else if (event.key === "Home") {
      nextIndex = 0;
    } else if (event.key === "End") {
      nextIndex = navTabs.length - 1;
    }
    if (nextIndex !== null) {
      event.preventDefault();
      const target = navTabs[nextIndex];
      activeTab = target.id;
      const el = document.getElementById(`tab-${target.id}`);
      el?.focus();
    }
  }

  function handleGlobalKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      if (showCloseModal && !closingBusy) {
        showCloseModal = false;
      } else if (showAboutModal) {
        showAboutModal = false;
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
      // Never block or disturb the user when offline or GitHub is unreachable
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

  function openSecuritySettings() {
    settingsSection = "database";
    activeTab = "settings";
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
          <img src={logoUrl} alt="Cible Ianseo Docker" class="sidebar__logo" />
          <div>
            <div class="sidebar__title">Ianseo Docker</div>
            <div class="sidebar__subtitle">Poste de greffe</div>
          </div>
        </div>

        <nav aria-label="Sections de l'application" style="flex: 1; display: flex; flex-direction: column;">
          <div class="nav-rail" role="tablist" aria-orientation="vertical">
            {#each navTabs as tab, idx}
              <button
                id={`tab-${tab.id}`}
                type="button"
                role="tab"
                aria-selected={activeTab === tab.id}
                aria-controls="main-panel"
                tabindex={activeTab === tab.id ? 0 : -1}
                class={[
                  "nav-item",
                  activeTab === tab.id && !tab.danger && "nav-item--active",
                  tab.danger && "nav-item--danger",
                  tab.danger && activeTab === tab.id && "nav-item--danger-active",
                ]}
                onclick={() => (activeTab = tab.id)}
                onkeydown={(e) => handleNavKeydown(e, idx)}
              >
                <span>{tab.label}</span>
                {#if tab.id === "update" && (availableUpdate?.status === "ready" || availableUpdate?.status === "available" || snapshot.workspace?.stackUpdateAvailable)}
                  <span class="nav-item__pill">Nouveau</span>
                {/if}
              </button>
            {/each}
          </div>
        </nav>

        <div class="sidebar__footer">
          <div class="theme-switch" role="group" aria-label="Apparence">
            <button
              type="button"
              class={["theme-switch__btn", theme === "light" && "theme-switch__btn--active"]}
              aria-pressed={theme === "light"}
              onclick={() => applyTheme("light")}
            >
              Clair
            </button>
            <button
              type="button"
              class={["theme-switch__btn", theme === "dark" && "theme-switch__btn--active"]}
              aria-pressed={theme === "dark"}
              onclick={() => applyTheme("dark")}
            >
              Sombre
            </button>
            <button
              type="button"
              class={["theme-switch__btn", theme === "system" && "theme-switch__btn--active"]}
              aria-pressed={theme === "system"}
              onclick={() => applyTheme("system")}
            >
              Auto
            </button>
          </div>

          <div class="sidebar__meta">
            {#if appVersion}
              <span class="mono tabular">v{appVersion}</span>
            {/if}
            <button
              type="button"
              class="btn-link"
              style="padding: 2px 4px; font-size: 0.78rem;"
              onclick={() => (showAboutModal = true)}
            >
              À propos (GPL-3.0)
            </button>
          </div>
        </div>
      </aside>

      <div class="content-pane">
        {#if closingMessage || (dockerClosedAndLaunchable && !dockerPromptDismissed) || updateProgress?.stage === "downloading" || (availableUpdate?.status === "ready" && availableUpdate.availableVersion && !updateDismissed)}
          <div class="banners-stack">
            {#if closingMessage}
              <div class="alert-info" role="status">
                <strong>{closingMessage}</strong>
                <span style="margin-left: 6px;">La fenêtre se fermera dès que l’arrêt sera terminé.</span>
              </div>
            {/if}

            {#if dockerClosedAndLaunchable && !dockerPromptDismissed && !closingMessage}
              <div class="alert-warning" role="status">
                {#if autoStartingDocker}
                  <div style="display: flex; align-items: center; gap: 10px; flex-wrap: wrap;">
                    <span class="badge badge--busy"><span class="badge__dot"></span>Démarrage de Docker…</span>
                    <span>Ouverture de Docker en cours — la détection est automatique.</span>
                  </div>
                {:else}
                  <div style="display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; flex-wrap: wrap;">
                    <div style="flex: 1; min-width: 240px;">
                      <strong>Docker n’est pas démarré</strong>
                      <p style="margin: 4px 0 8px;">
                        Ianseo a besoin que Docker soit actif. Voulez-vous ouvrir Docker maintenant ?
                      </p>
                      <label class="checkbox-row">
                        <input type="checkbox" bind:checked={rememberDockerConsent} />
                        <span>Démarrer automatiquement Docker à chaque ouverture d’Ianseo Docker</span>
                      </label>
                      {#if dockerStartError}
                        <p style="color: var(--danger-ink); margin-top: 6px; font-weight: 600;">
                          {dockerStartError}
                        </p>
                      {/if}
                    </div>
                    <div class="actions-row" style="align-self: center;">
                      <button
                        type="button"
                        class="btn btn-primary"
                        onclick={() => startDockerAndPoll(rememberDockerConsent)}
                      >
                        Démarrer Docker
                      </button>
                      <button
                        type="button"
                        class="btn btn-secondary"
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
                Téléchargement de la mise à jour v{updateProgress.version} en arrière-plan ({updateProgress.percent} %) — vos compétitions restent actives.
              </div>
            {/if}

            {#if availableUpdate?.status === "ready" && availableUpdate.availableVersion && !updateDismissed}
              <div
                class="alert-info"
                style="display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap;"
                role="status"
              >
                <div>
                  <strong>Mise à jour v{availableUpdate.availableVersion} prête</strong>
                  <span style="margin-left: 8px;">
                    {#if applyingUpdate}
                      Installation et redémarrage de l’application en cours (Ianseo reste actif)…
                    {:else}
                      Vérifiée cryptographiquement. Le redémarrage ne coupe pas vos compétitions en cours.
                    {/if}
                  </span>
                </div>
                <div class="actions-row">
                  <button
                    type="button"
                    class="btn btn-primary btn--sm"
                    disabled={applyingUpdate || snapshot.activeOperation !== null}
                    onclick={applyReadyUpdateNow}
                  >
                    {applyingUpdate ? "Installation…" : "Redémarrer l’application"}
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
          </div>
        </main>
      </div>
    </div>
  {:else}
    <header class="topbar">
      <div class="topbar__brand">
        <img src={logoUrl} alt="Cible Ianseo Docker" class="topbar__logo" />
        <div>
          <div class="topbar__title">Ianseo Docker</div>
          <div class="topbar__subtitle">Poste de greffe pour vos compétitions de tir à l’arc</div>
        </div>
      </div>

      <div class="actions-row">
        <div class="theme-switch" role="group" aria-label="Apparence" style="min-width: 150px;">
          <button
            type="button"
            class={["theme-switch__btn", theme === "light" && "theme-switch__btn--active"]}
            aria-pressed={theme === "light"}
            onclick={() => applyTheme("light")}
          >
            Clair
          </button>
          <button
            type="button"
            class={["theme-switch__btn", theme === "dark" && "theme-switch__btn--active"]}
            aria-pressed={theme === "dark"}
            onclick={() => applyTheme("dark")}
          >
            Sombre
          </button>
          <button
            type="button"
            class={["theme-switch__btn", theme === "system" && "theme-switch__btn--active"]}
            aria-pressed={theme === "system"}
            onclick={() => applyTheme("system")}
          >
            Auto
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
        <h2 id="close-modal-title" style="font-size: 1.25rem;">Ianseo est en cours d’exécution</h2>
      </div>
      <p>
        Vos compétitions sont actuellement accessibles sur le serveur. Que souhaitez-vous faire en
        fermant cette fenêtre ?
      </p>
      <p class="field__hint">
        Si des arbitres ou marqueurs saisissent encore des volées sur tablette, laissez Ianseo actif
        en arrière-plan.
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
          Annuler et rester sur l’application
        </button>
      </div>
    </div>
  </div>
{/if}

{#if showAboutModal}
  <div class="modal-backdrop" role="presentation">
    <div
      class="modal-dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="about-modal-title"
    >
      <div class="modal-header">
        <h2 id="about-modal-title" style="font-size: 1.25rem;">À propos d’Ianseo Docker</h2>
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          onclick={() => (showAboutModal = false)}
        >
          Fermer
        </button>
      </div>
      <p>
        <strong>Ianseo Docker Desktop</strong>
        {#if appVersion}
          <span class="mono tabular"> v{appVersion}</span>
        {/if}
      </p>
      <p class="field__hint">
        Logiciel libre distribué sous licence <strong>GNU GPL v3.0</strong>, sans aucune garantie
        dans les limites autorisées par la loi. Le code source complet (Corresponding Source) est
        disponible publiquement sur GitHub.
      </p>
      <p class="field__hint">
        Ianseo est un logiciel libre indépendant (GNU GPL v3) édité par ianseo.net. Toutes vos
        données de compétitions, archers et sauvegardes restent stockées localement sur votre
        ordinateur.
      </p>
      <div class="modal-footer">
        <button
          type="button"
          class="btn btn-secondary"
          onclick={() => openExternalUrl("https://github.com/Imerpg/ianseo-docker")}
        >
          Code source et licence sur GitHub
        </button>
        <button
          type="button"
          class="btn btn-primary"
          onclick={() => (showAboutModal = false)}
        >
          Fermer
        </button>
      </div>
    </div>
  </div>
{/if}
