<script lang="ts">
  import { onMount } from "svelte";
  import { onStackProgress, openLocalFolder, resetStack } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type DashboardSnapshot,
    type ProgressEvent,
    type ResetMode,
    type ResetOutcome,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    onResetComplete: (next: DashboardSnapshot) => void;
    onOpenLogs: () => void;
  }

  let { snapshot, onResetComplete, onOpenLogs }: Props = $props();

  let mode = $state<ResetMode>("technical");
  let backupBefore = $state(true);
  let acknowledged = $state(false);
  let confirmWord = $state("");

  let busy = $state(false);
  let error = $state<AppError | null>(null);
  let outcome = $state<ResetOutcome | null>(null);
  let progress = $state<ProgressEvent | null>(null);
  let detailLines = $state<string[]>([]);

  const isBusy = $derived(busy || snapshot.activeOperation !== null);
  const dockerUnavailable = $derived(snapshot.lifecycle === "dockerUnavailable");
  const canConfirm = $derived(
    acknowledged && confirmWord.trim() === "REINITIALISER" && !isBusy && !dockerUnavailable,
  );

  onMount(() => {
    let unlisten: (() => void) | undefined;
    onStackProgress((ev) => {
      if (ev.operation === "reset") {
        progress = ev;
        if (ev.detailLine) {
          detailLines = [...detailLines.slice(-149), ev.detailLine];
        }
      }
    }).then((fn) => (unlisten = fn));

    return () => {
      unlisten?.();
    };
  });

  async function handleReset() {
    if (!canConfirm) return;
    busy = true;
    error = null;
    outcome = null;
    progress = null;
    detailLines = [];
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

<div class="card">
  <div style="margin-bottom: 16px;">
    <h2 style="font-size: 1.35rem; color: #991b1b; margin-bottom: 4px;">
      Réinitialisation du serveur Ianseo
    </h2>
    <p class="field__hint">
      Utilisez cette page uniquement en cas de problème grave ou pour repartir sur un serveur neuf.
      Une sauvegarde préalable est proposée et une double confirmation est obligatoire.
    </p>
  </div>

  {#if outcome}
    <div class="alert-success" style="margin-bottom: 16px;">
      <strong>✓ Réinitialisation terminée avec succès.</strong>
      {#if outcome.safetyBackupNote}
        <div style="margin-top: 4px;">Sauvegarde de sécurité : {outcome.safetyBackupNote}.</div>
      {/if}
      {#if outcome.archivedCompetitionsDir}
        <div style="margin-top: 4px;">
          Vos anciennes compétitions ont été mises en sécurité dans :
          <span class="mono">{outcome.archivedCompetitionsDir}</span>
          <button
            type="button"
            class="btn-link"
            onclick={() => openLocalFolder(outcome!.archivedCompetitionsDir!)}
          >
            Ouvrir le dossier →
          </button>
        </div>
      {/if}
    </div>
  {/if}

  {#if error}
    <div style="margin-bottom: 16px;">
      <ErrorCard {error} busy={isBusy} onOpenLogs={onOpenLogs} />
    </div>
  {/if}

  {#if isBusy && progress}
    <div class="progress-box" style="margin-bottom: 16px;">
      <div class="progress-box__top">
        <span>{progress.label}</span>
        <span>{progress.percent} %</span>
      </div>
      <div class="progress-track">
        <div class="progress-fill" style="width: {progress.percent}%;"></div>
      </div>
      {#if detailLines.length > 0}
        <details class="tech-details" style="margin-top: 10px;">
          <summary>Voir les détails techniques ({detailLines.length} lignes)</summary>
          <pre>{detailLines.join("\n")}</pre>
        </details>
      {/if}
    </div>
  {/if}

  <div class="field">
    <span class="field__label">1. Choisissez le type de réinitialisation</span>
    <div class="grid-2">
      <button
        type="button"
        class={["choice-card", mode === "technical" && "choice-card--selected"]}
        disabled={isBusy}
        onclick={() => (mode = "technical")}
      >
        <span class="choice-card__title">Réinitialisation technique (garder mes compétitions)</span>
        <span class="choice-card__desc">
          Supprime et recrée les volumes Docker (<span class="mono">down -v</span>). Vos fichiers
          <span class="mono">.ianseo</span> dans <span class="mono">backups/competitions/</span>
          sont conservés et réimportés automatiquement au redémarrage.
        </span>
      </button>

      <button
        type="button"
        class={["choice-card", mode === "full" && "choice-card--danger-selected"]}
        disabled={isBusy}
        onclick={() => (mode = "full")}
      >
        <span class="choice-card__title">Remise à zéro complète (installation vierge)</span>
        <span class="choice-card__desc">
          Recrée un serveur totalement vide. Par sécurité, les fichiers actifs de
          <span class="mono">backups/competitions/</span> sont déplacés vers
          <span class="mono">backups/archived/reset_…/</span> (jamais supprimés définitivement).
        </span>
      </button>
    </div>
  </div>

  <div class="field">
    <span class="field__label">2. Sauvegarde de sécurité recommandée</span>
    <label class="checkbox-row">
      <input type="checkbox" bind:checked={backupBefore} disabled={isBusy} />
      <span>
        Faire une sauvegarde complète avant de réinitialiser (export des compétitions
        <span class="mono">.ianseo</span> + sauvegarde MySQL <span class="mono">pre-reset-*.sql</span>
        dans <span class="mono">backups/</span>)
      </span>
    </label>
  </div>

  <section class="danger-zone">
    <h3 style="color: #991b1b; margin-bottom: 10px;">3. Double confirmation obligatoire</h3>

    <div class="field">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={acknowledged} disabled={isBusy} />
        <span>
          {#if mode === "technical"}
            Je comprends que les volumes serveur et base de données vont être recréés à neuf (les
            réglages globaux hors compétitions seront réinitialisés, mes compétitions sauvegardées
            seront réimportées).
          {:else}
            Je comprends que le serveur va repartir complètement à zéro sans aucune compétition
            active (les sauvegardes seront archivées dans <span class="mono">backups/archived/</span>).
          {/if}
        </span>
      </label>
    </div>

    <div class="field" style="max-width: 380px;">
      <label for="confirm-reset">
        Saisissez exactement <strong class="mono">REINITIALISER</strong> pour confirmer :
      </label>
      <input
        id="confirm-reset"
        class="input mono"
        placeholder="REINITIALISER"
        disabled={isBusy}
        bind:value={confirmWord}
      />
    </div>

    <button
      type="button"
      class="btn btn-danger"
      disabled={!canConfirm}
      onclick={handleReset}
    >
      {isBusy ? "Réinitialisation en cours…" : "Lancer la réinitialisation"}
    </button>
  </section>
</div>
