<script lang="ts">
  import { onMount } from "svelte";
  import logoUrl from "./assets/logo.svg";
  import { getDashboardSnapshot, resetWorkspaceSelection } from "./lib/api";
  import { normalizeAppError, type AppError, type DashboardSnapshot } from "./lib/types";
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

  const showWizard = $derived(
    snapshot !== null && (snapshot.lifecycle === "unconfigured" || !snapshot.workspace?.isValidStack),
  );

  async function refreshSnapshot() {
    try {
      snapshot = await getDashboardSnapshot();
      initError = null;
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
    refreshSnapshot();

    const timer = window.setInterval(() => {
      if (!document.hidden && snapshot && !showWizard && snapshot.activeOperation === null) {
        refreshSnapshot();
      }
    }, 3000);

    return () => {
      window.clearInterval(timer);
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

    {#if snapshot?.workspace && !showWizard}
      <span class="field__hint mono">{snapshot.workspace.composeProjectName}</span>
    {/if}
  </header>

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
