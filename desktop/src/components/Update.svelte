<script lang="ts">
  import { toggleOfflineMode, updateIanseoNow } from "../lib/api";
  import { normalizeAppError, type AppError, type DashboardSnapshot } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    onUpdated: (next: DashboardSnapshot) => void;
    onOpenLogs: () => void;
    onNotifyDone: (msg: string) => void;
  }

  let { snapshot, onUpdated, onOpenLogs, onNotifyDone }: Props = $props();

  let forceUpdate = $state(false);
  let busy = $state(false);
  let error = $state<AppError | null>(null);

  const offlineMode = $derived(!snapshot.settings.ianseoAutoUpdate);
  const dockerUnavailable = $derived(snapshot.lifecycle === "dockerUnavailable");
  const isBusy = $derived(busy || snapshot.activeOperation !== null);

  async function runOp(action: () => Promise<DashboardSnapshot>, doneMessage: string) {
    busy = true;
    error = null;
    try {
      const next = await action();
      onUpdated(next);
      onNotifyDone(doneMessage);
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if error}
  <div style="margin-bottom: 14px;">
    <ErrorCard {error} busy={isBusy} onOpenLogs={onOpenLogs} />
  </div>
{/if}

<!-- En-tête de page -->
<section class="card">
  <div class="title-row">
    <h1 style="font-size: 1.35rem;">Mise à jour</h1>
    <InfoTip
      label="Aide : Mise à jour"
      text="Contrôlez si Ianseo reste figé hors-ligne le jour d’une compétition ou lancez une mise à jour officielle d’Ianseo à la demande."
    />
  </div>
</section>

<!-- Carte 1 : Mode compétition hors-ligne avec toggle switch (« swipe ») -->
<section class="card stack-gap">
  <div class="switch-row">
    <div>
      <div class="title-row">
        <h2 style="font-size: 1.15rem;">Mode compétition hors-ligne</h2>
        <InfoTip
          label="Aide : Mode compétition hors-ligne"
          text="Recommandé le jour d’une compétition : Ianseo démarre instantanément sans Internet et conserve exactement la version actuelle."
        />
      </div>
      <div style="margin-top: 5px;">
        <span class="status-dot-item status-dot-item--muted">
          <span class={["status-dot", offlineMode ? "status-dot--healthy" : "status-dot--busy"]}></span>
          <span>{offlineMode ? "Activé (version figée)" : "Désactivé (mise à jour au démarrage)"}</span>
        </span>
      </div>
    </div>

    <button
      type="button"
      role="switch"
      aria-checked={offlineMode}
      aria-label="Activer ou désactiver le mode compétition hors-ligne"
      class={["switch", offlineMode && "switch--on"]}
      disabled={isBusy}
      onclick={() =>
        runOp(
          () => toggleOfflineMode(!offlineMode),
          offlineMode
            ? "Mise à jour automatique d’Ianseo activée."
            : "Mode compétition hors-ligne activé.",
        )}
    >
      <span class="switch__thumb"></span>
    </button>
  </div>
</section>

<!-- Carte 2 : Mise à jour manuelle officielle d'Ianseo -->
<section class="card stack-gap">
  <div class="title-row" style="margin-bottom: 14px;">
    <h2 style="font-size: 1.15rem;">Mettre à jour Ianseo</h2>
    <InfoTip
      text="Sauvegarde automatiquement vos compétitions, puis installe la dernière version officielle d’Ianseo. Votre réglage hors-ligne est conservé ensuite."
    />
  </div>

  <div class="actions-row" style="justify-content: space-between;">
    <label class="checkbox-row">
      <input type="checkbox" bind:checked={forceUpdate} disabled={isBusy} />
      <span>Forcer la réinstallation complète</span>
    </label>

    <button
      type="button"
      class="btn btn-primary"
      disabled={isBusy || dockerUnavailable}
      onclick={() =>
        runOp(
          () => updateIanseoNow(forceUpdate),
          "Ianseo a été mis à jour avec succès.",
        )}
    >
      <Icon name="update" size={16} />
      <span>{isBusy ? "Mise à jour…" : "Mettre à jour maintenant"}</span>
    </button>
  </div>
</section>
