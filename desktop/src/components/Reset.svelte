<script lang="ts">
  import { openLocalFolder, resetStack } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type DashboardSnapshot,
    type ResetMode,
    type ResetOutcome,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import InfoTip from "./InfoTip.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    embedded?: boolean;
    onResetComplete: (next: DashboardSnapshot) => void;
    onOpenLogs: () => void;
  }

  let { snapshot, embedded = false, onResetComplete, onOpenLogs }: Props = $props();

  let mode = $state<ResetMode>("technical");
  let backupBefore = $state(true);
  let acknowledged = $state(false);
  let confirmWord = $state("");

  let busy = $state(false);
  let error = $state<AppError | null>(null);
  let outcome = $state<ResetOutcome | null>(null);

  function normalizeConfirm(raw: string): string {
    return raw
      .trim()
      .toUpperCase()
      .replace(/[ÉÈÊË]/g, "E");
  }

  const isBusy = $derived(busy || snapshot.activeOperation !== null);
  const dockerUnavailable = $derived(snapshot.lifecycle === "dockerUnavailable");
  const wordValid = $derived(normalizeConfirm(confirmWord) === "REINITIALISER");
  const canConfirm = $derived(acknowledged && wordValid && !isBusy && !dockerUnavailable);

  async function handleReset() {
    if (!canConfirm) return;
    busy = true;
    error = null;
    outcome = null;
    try {
      const res = await resetStack(mode, backupBefore, confirmWord.trim());
      outcome = res;
      acknowledged = false;
      confirmWord = "";
      onResetComplete(res.snapshot);
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class={embedded ? "" : "card"}>
  {#if outcome}
    <div class="alert-success" style="margin-bottom: 12px;" role="status">
      <strong>Réinitialisation terminée.</strong>
      {#if outcome.safetyBackupNote}
        <span> {outcome.safetyBackupNote}.</span>
      {/if}
      {#if outcome.archivedCompetitionsDir}
        <button
          type="button"
          class="btn-link"
          onclick={() => openLocalFolder(outcome!.archivedCompetitionsDir!)}
        >
          Ouvrir les archives
        </button>
      {/if}
    </div>
  {/if}

  {#if error}
    <div style="margin-bottom: 12px;">
      <ErrorCard {error} busy={isBusy} onOpenLogs={onOpenLogs} />
    </div>
  {/if}

  <div class="field">
    <div class="title-row">
      <span class="field__label">1. Type de réinitialisation</span>
      <InfoTip
        text="Technique recrée uniquement les volumes Docker et réimporte vos compétitions. Complète déplace les compétitions actives dans backups/archived/reset_…/ pour repartir à vide."
      />
    </div>
    <div class="grid-2">
      <button
        type="button"
        aria-pressed={mode === "technical"}
        class={["choice-card", mode === "technical" && "choice-card--selected"]}
        disabled={isBusy}
        onclick={() => (mode = "technical")}
      >
        <span class="choice-card__title">Technique (garder les compétitions)</span>
        <span class="choice-card__desc">Recrée les volumes et réimporte vos compétitions.</span>
      </button>

      <button
        type="button"
        aria-pressed={mode === "full"}
        class={["choice-card", mode === "full" && "choice-card--danger-selected"]}
        disabled={isBusy}
        onclick={() => (mode = "full")}
      >
        <span class="choice-card__title">Complète (serveur vierge)</span>
        <span class="choice-card__desc">Archive les compétitions dans backups/archived/ et vide Ianseo.</span>
      </button>
    </div>
  </div>

  <div class="field">
    <label class="checkbox-row">
      <input type="checkbox" bind:checked={backupBefore} disabled={isBusy} />
      <span>Sauvegarder avant de réinitialiser (annule l’opération si la sauvegarde échoue)</span>
    </label>
  </div>

  <section class="danger-zone">
    <div class="field" style="margin-bottom: 10px;">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={acknowledged} disabled={isBusy} />
        <span>
          {mode === "technical"
            ? "Je confirme vouloir recréer les volumes (mes compétitions sauvegardées seront réimportées)."
            : "Je confirme vouloir repartir sur un serveur vide (mes sauvegardes seront archivées)."}
        </span>
      </label>
    </div>

    <div class="actions-row" style="align-items: center;">
      <input
        id="confirm-reset"
        class="input mono"
        style="max-width: 240px;"
        aria-label="Saisissez RÉINITIALISER pour confirmer"
        placeholder="Taper RÉINITIALISER"
        disabled={isBusy}
        bind:value={confirmWord}
      />
      <button
        type="button"
        class="btn btn-danger"
        disabled={!canConfirm}
        onclick={handleReset}
      >
        {isBusy ? "En cours…" : "Lancer la réinitialisation"}
      </button>
    </div>
  </section>
</div>
