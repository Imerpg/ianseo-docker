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
    <h1 style="font-size: 1.45rem; color: var(--danger-ink); margin-bottom: 4px;">
      Réinitialisation du serveur Ianseo
    </h1>
    <p class="field__hint">
      Utilisez cette page uniquement en cas de blocage sérieux ou pour repartir sur un serveur neuf.
      La sauvegarde préalable est bloquante si elle échoue.
    </p>
  </div>

  {#if outcome}
    <div class="alert-success" style="margin-bottom: 16px;" role="status">
      <strong>Réinitialisation terminée avec succès.</strong>
      {#if outcome.safetyBackupNote}
        <div style="margin-top: 4px;">Sauvegarde de sécurité : {outcome.safetyBackupNote}.</div>
      {/if}
      {#if outcome.archivedCompetitionsDir}
        <div style="margin-top: 6px;">
          Vos anciennes compétitions ont été mises à l’abri dans :
          <span class="mono">{outcome.archivedCompetitionsDir}</span>
          <button
            type="button"
            class="btn-link"
            onclick={() => openLocalFolder(outcome!.archivedCompetitionsDir!)}
          >
            Ouvrir le dossier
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
    <div class="progress-box" style="margin-bottom: 16px;" role="status" aria-live="polite">
      <div class="progress-box__top">
        <span>{progress.label}</span>
        <span class="mono tabular">{progress.percent} %</span>
      </div>
      <div class="progress-track">
        <div class="progress-fill" style="width: {progress.percent}%;"></div>
      </div>
      {#if detailLines.length > 0}
        <details class="tech-details" style="margin-top: 10px;">
          <summary>Détails techniques ({detailLines.length} lignes)</summary>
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
        aria-pressed={mode === "technical"}
        disabled={isBusy}
        onclick={() => (mode = "technical")}
      >
        <span class="choice-card__title">Réinitialisation technique (garder mes compétitions)</span>
        <span class="choice-card__desc">
          Recrée les volumes Docker (<span class="mono">down -v</span>). Vos fichiers
          <span class="mono">.ianseo</span> dans <span class="mono">backups/competitions/</span>
          sont conservés et réimportés au redémarrage.
        </span>
      </button>

      <button
        type="button"
        class={["choice-card", mode === "full" && "choice-card--danger-selected"]}
        aria-pressed={mode === "full"}
        disabled={isBusy}
        onclick={() => (mode = "full")}
      >
        <span class="choice-card__title">Remise à zéro complète (installation vierge)</span>
        <span class="choice-card__desc">
          Recrée un serveur totalement vide. Vos fichiers actifs sont déplacés dans
          <span class="mono">backups/archived/reset_…/</span> (restaurables depuis l’onglet
          Sauvegardes).
        </span>
      </button>
    </div>
  </div>

  <!-- Tableau clair conservé / effacé -->
  <div class="table-wrap" style="margin-bottom: 18px;">
    <table class="data-table">
      <thead>
        <tr>
          <th>Élément</th>
          <th>Effet de l’option sélectionnée</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td><strong>Base MySQL et fichiers web Ianseo</strong></td>
          <td>Recréés à neuf (volumes Docker supprimés et reconstruits)</td>
        </tr>
        <tr>
          <td><strong>Compétitions (.ianseo)</strong></td>
          <td>
            {#if mode === "technical"}
              Conservées et réimportées automatiquement au redémarrage
            {:else}
              Déplacées dans <span class="mono">backups/archived/reset_…/</span> (serveur vide)
            {/if}
          </td>
        </tr>
        <tr>
          <td><strong>Réglages (.env) et mots de passe</strong></td>
          <td>Conservés sur cet ordinateur</td>
        </tr>
        <tr>
          <td><strong>Historique et dumps SQL existants</strong></td>
          <td>Conservés dans votre dossier <span class="mono">backups/</span></td>
        </tr>
      </tbody>
    </table>
  </div>

  <div class="field">
    <span class="field__label">2. Sauvegarde de sécurité préalable</span>
    <label class="checkbox-row">
      <input type="checkbox" bind:checked={backupBefore} disabled={isBusy} />
      <span>
        Faire une sauvegarde complète avant de réinitialiser (export des compétitions
        <span class="mono">.ianseo</span> et sauvegarde MySQL <span class="mono">pre-reset-*.sql</span>).
        Si cette sauvegarde échoue, la réinitialisation est annulée automatiquement.
      </span>
    </label>
  </div>

  <section class="danger-zone">
    <h2 style="font-size: 1.15rem; color: var(--danger-ink); margin-bottom: 10px;">
      3. Double confirmation obligatoire
    </h2>

    <div class="field">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={acknowledged} disabled={isBusy} />
        <span>
          {#if mode === "technical"}
            Je confirme vouloir recréer les volumes serveur et base de données (mes compétitions
            sauvegardées seront réimportées).
          {:else}
            Je confirme vouloir repartir sur un serveur totalement vide (mes sauvegardes seront
            archivées dans <span class="mono">backups/archived/</span>).
          {/if}
        </span>
      </label>
    </div>

    <div class="field" style="max-width: 400px;">
      <label for="confirm-reset">
        Saisissez <strong class="mono">RÉINITIALISER</strong> (majuscules ou minuscules, avec ou
        sans accent) :
      </label>
      <input
        id="confirm-reset"
        class="input mono"
        placeholder="RÉINITIALISER"
        disabled={isBusy}
        bind:value={confirmWord}
      />
      {#if confirmWord.trim().length > 0}
        <span
          class="field__hint"
          style="color: {wordValid ? 'var(--success-ink)' : 'var(--danger-ink)'}; font-weight: 600;"
        >
          {wordValid
            ? "Mot de confirmation reconnu."
            : "Tapez RÉINITIALISER pour activer le bouton."}
        </span>
      {/if}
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
