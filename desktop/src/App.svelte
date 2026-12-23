<script lang="ts">
  import { onMount } from "svelte";
  import logoUrl from "./assets/logo.svg";
  import { getDashboardSnapshot, resetWorkspaceSelection } from "./lib/api";
  import { normalizeAppError, type AppError, type DashboardSnapshot } from "./lib/types";
  import Dashboard from "./components/Dashboard.svelte";
  import ErrorCard from "./components/ErrorCard.svelte";
  import Wizard from "./components/Wizard.svelte";

  let snapshot = $state<DashboardSnapshot | null>(null);
  let loading = $state(true);
  let initError = $state<AppError | null>(null);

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
    await refreshSnapshot();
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
      <button type="button" class="nav-tab nav-tab--active">Tableau de bord</button>
      <button type="button" class="nav-tab nav-tab--soon" disabled>
        Mise à jour <span class="tag-soon">Phase 3</span>
      </button>
      <button type="button" class="nav-tab nav-tab--soon" disabled>
        Sauvegardes <span class="tag-soon">Phase 3</span>
      </button>
      <button type="button" class="nav-tab nav-tab--soon" disabled>
        Journaux <span class="tag-soon">Phase 2</span>
      </button>
      <button type="button" class="nav-tab nav-tab--soon" disabled>
        Réglages <span class="tag-soon">Phase 2</span>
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
        }}
      />
    {:else if snapshot}
      <Dashboard
        {snapshot}
        onRefresh={refreshSnapshot}
        onSwitchWorkspace={handleSwitchWorkspace}
      />
    {/if}
  </main>
</div>
