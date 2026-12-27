<script lang="ts">
  import { openLocalFolder, resetStack } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type DashboardSnapshot,
    type ResetMode,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";
  import { pushToast } from "../lib/toasts.svelte";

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

  function normalizeConfirm(raw: string): string {
    return raw
      .trim()
      .toUpperCase()
      .replace(/[ÉÈÊË]/g, "E");
  }

  function handleModeKeydown(event: KeyboardEvent, currentIndex: number) {
    let next: number | null = null;
    if (event.key === "ArrowRight" || event.key === "ArrowDown") {
      next = (currentIndex + 1) % 2;
    } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
      next = (currentIndex + 1) % 2;
    } else if (event.key === "Home") {
      next = 0;
    } else if (event.key === "End") {
      next = 1;
    }
    if (next === null) return;
    event.preventDefault();
    mode = next === 0 ? "technical" : "full";
    const group = (event.currentTarget as HTMLElement | null)?.closest('[role="radiogroup"]');
    const radios = group?.querySelectorAll<HTMLButtonElement>('[role="radio"]:not(:disabled)');
    radios?.[next]?.focus();
  }

  const isBusy = $derived(busy || snapshot.activeOperation !== null);
  const dockerUnavailable = $derived(snapshot.lifecycle === "dockerUnavailable");
  const wordValid = $derived(normalizeConfirm(confirmWord) === "REINITIALISER");
  const canConfirm = $derived(acknowledged && wordValid && !isBusy && !dockerUnavailable);

  async function handleReset() {
    if (!canConfirm) return;
    busy = true;
    error = null;
    try {
      const res = await resetStack(mode, backupBefore, confirmWord.trim());
      acknowledged = false;
      confirmWord = "";
      onResetComplete(res.snapshot);
      const archivedDir = res.archivedCompetitionsDir;
      pushToast({
        tone: "success",
        title: "Réinitialisation terminée",
        message: res.safetyBackupNote ?? "Le serveur neuf est prêt.",
        actionLabel: archivedDir ? "Ouvrir les archives" : undefined,
        onAction: archivedDir ? () => openLocalFolder(archivedDir) : undefined,
        persistent: Boolean(archivedDir),
      });
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }
</script>

<!-- En-tête de page -->
<section class="card card--danger">
  <div class="page-head">
    <div class="title-row">
      <h1 style="font-size: 1.35rem; color: var(--danger-ink);">
        {embedded ? "Réinitialisation" : "Réinitialisation du serveur"}
      </h1>
      <InfoTip
        label="Aide : Réinitialisation"
        text="Recrée un serveur neuf après sauvegarde préalable recommandée et double confirmation."
      />
    </div>

    <span class="status-dot-item status-dot-item--muted">
      <span class={["status-dot", mode === "full" ? "status-dot--error" : "status-dot--busy"]}></span>
      <span>{mode === "full" ? "Serveur vierge" : "Technique"}</span>
    </span>
  </div>
</section>

{#if error}
  <div class="stack-gap">
    <ErrorCard {error} busy={isBusy} onOpenLogs={onOpenLogs} />
  </div>
{/if}

<!-- Carte 1 : Choix du mode & sauvegarde préalable -->
<section class="card stack-gap">
  <div class="card-head">
    <div class="title-row">
      <Icon name="sliders" size={17} />
      <h2 style="font-size: 1.05rem;">Type de réinitialisation</h2>
      <InfoTip
        label="Aide : Type de réinitialisation"
        text="Technique recrée uniquement les volumes Docker et réimporte vos compétitions. Complète déplace les compétitions actives dans backups/archived/reset_…/ pour repartir à vide."
      />
    </div>
  </div>

  <div class="grid-2" role="radiogroup" aria-label="Type de réinitialisation">
    <button
      type="button"
      role="radio"
      aria-checked={mode === "technical"}
      tabindex={mode === "technical" ? 0 : -1}
      class={[
        "choice-card",
        "choice-card--rich",
        mode === "technical" && "choice-card--selected",
      ]}
      disabled={isBusy}
      onclick={() => (mode = "technical")}
      onkeydown={(e) => handleModeKeydown(e, 0)}
    >
      <div class="choice-card__top">
        <div class="choice-card__lead">
          <span class="choice-card__icon">
            <Icon name="restart" size={17} />
          </span>
          <span class="choice-card__title">Technique (garder les compétitions)</span>
        </div>
        <span class="choice-card__check" aria-hidden="true">
          <Icon name="check" size={12} />
        </span>
      </div>
      <span class="choice-card__desc">
        Recrée des volumes Docker neufs et réimporte automatiquement vos compétitions sauvegardées.
      </span>
    </button>

    <button
      type="button"
      role="radio"
      aria-checked={mode === "full"}
      tabindex={mode === "full" ? 0 : -1}
      class={[
        "choice-card",
        "choice-card--rich",
        mode === "full" && "choice-card--danger-selected",
      ]}
      disabled={isBusy}
      onclick={() => (mode = "full")}
      onkeydown={(e) => handleModeKeydown(e, 1)}
    >
      <div class="choice-card__top">
        <div class="choice-card__lead">
          <span class="choice-card__icon">
            <Icon name="trash" size={17} />
          </span>
          <span class="choice-card__title">Complète (serveur vierge)</span>
        </div>
        <span class="choice-card__check" aria-hidden="true">
          <Icon name="check" size={12} />
        </span>
      </div>
      <span class="choice-card__desc">
        Archive les compétitions actives dans <span class="mono">backups/archived/</span> et remet
        Ianseo totalement à vide.
      </span>
    </button>
  </div>

  <div class="pref-list" style="margin-top: 14px;">
    <div class="pref-row">
      <div class="pref-row__info">
        <span class="pref-row__title">
          <Icon name="shield" size={15} />
          <span>Sauvegarde de sécurité préalable</span>
        </span>
        <span class="pref-row__desc">
          Exporte les compétitions avant de continuer et annule automatiquement si la sauvegarde
          échoue.
        </span>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={backupBefore}
        aria-label="Sauvegarder avant de réinitialiser"
        class={["switch", backupBefore && "switch--on"]}
        disabled={isBusy}
        onclick={() => (backupBefore = !backupBefore)}
      >
        <span class="switch__thumb"></span>
      </button>
    </div>
  </div>
</section>

<!-- Carte 2 : Confirmation sécurisée -->
<section class="card card--danger stack-gap">
  <div class="card-head">
    <div class="title-row">
      <Icon name="alert" size={17} />
      <h2 style="font-size: 1.05rem; color: var(--danger-ink);">Confirmation requise</h2>
    </div>
  </div>

  <label class="ack-box">
    <input type="checkbox" bind:checked={acknowledged} disabled={isBusy} />
    <span>
      {#if mode === "technical"}
        Je confirme vouloir recréer les volumes Docker (mes compétitions sauvegardées seront
        réimportées automatiquement).
      {:else}
        Je confirme vouloir repartir sur un serveur vide (mes sauvegardes actives seront archivées
        dans <span class="mono">backups/archived/</span>).
      {/if}
    </span>
  </label>

  <div
    style="display: flex; align-items: flex-end; justify-content: space-between; gap: 12px; flex-wrap: wrap; margin-top: 14px;"
  >
    <div class="field" style="margin-bottom: 0; flex: 1; min-width: 220px;">
      <label for="confirm-reset">
        Saisissez <span class="mono">RÉINITIALISER</span> pour déverrouiller l’action
      </label>
      <div class="confirm-word-wrap">
        <input
          id="confirm-reset"
          class="input mono"
          autocomplete="off"
          placeholder="RÉINITIALISER"
          disabled={isBusy}
          bind:value={confirmWord}
        />
        {#if wordValid}
          <span class="confirm-word-wrap__status" aria-hidden="true">
            <Icon name="check-circle" size={16} />
          </span>
        {/if}
      </div>
    </div>

    <button
      type="button"
      class="btn btn-danger"
      disabled={!canConfirm}
      onclick={handleReset}
    >
      <Icon name={mode === "full" ? "trash" : "restart"} size={15} />
      <span>{isBusy ? "Réinitialisation…" : "Lancer la réinitialisation"}</span>
    </button>
  </div>
</section>
