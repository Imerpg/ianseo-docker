<script lang="ts">
  import { onMount } from "svelte";
  import {
    getUninstallCapabilities,
    launchAppUninstaller,
    openLocalFolder,
    uninstallIanseoEnvironment,
  } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type DashboardSnapshot,
    type UninstallCapabilities,
    type UninstallOutcome,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";
  import { pushToast } from "../lib/toasts.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    embedded?: boolean;
    onUninstallComplete: (next: DashboardSnapshot) => void;
    onOpenLogs: () => void;
  }

  let { snapshot, embedded = false, onUninstallComplete, onOpenLogs }: Props = $props();

  let capabilities = $state<UninstallCapabilities | null>(null);
  let backupBefore = $state(true);
  let removeDockerAndDeps = $state(false);
  let acknowledged = $state(false);
  let confirmWord = $state("");

  let busy = $state(false);
  let launchingUninstaller = $state(false);
  let error = $state<AppError | null>(null);
  let outcome = $state<UninstallOutcome | null>(null);

  function normalizeConfirm(raw: string): string {
    return raw
      .trim()
      .toUpperCase()
      .replace(/[ÉÈÊË]/g, "E");
  }

  const os = $derived(capabilities?.os ?? snapshot.docker.os);
  const isWsl = $derived(Boolean(capabilities?.isWsl));
  const canAutoUninstallDocker = $derived(
    capabilities ? capabilities.canAutoUninstallDocker : os === "windows" || os === "linux",
  );
  const isBusy = $derived(busy || launchingUninstaller || snapshot.activeOperation !== null);
  const stackRunning = $derived(snapshot.services.some((s) => s.state === "running"));
  const wordValid = $derived(normalizeConfirm(confirmWord) === "DESINSTALLER");
  const canConfirm = $derived(acknowledged && wordValid && !isBusy);

  const dockerRemovalSummary = $derived.by(() => {
    if (os === "windows") {
      return "Désinstalle Docker Desktop, supprime les distributions WSL Docker (docker-desktop, docker-desktop-data) et nettoie les dossiers de données Docker. Une confirmation administrateur Windows (UAC) sera demandée.";
    }
    if (os === "linux") {
      if (isWsl) {
        return "Sous WSL, Docker Desktop est installé côté Windows et doit être désinstallé depuis Windows (Paramètres → Applications ou via le désinstalleur Windows d’Ianseo Docker).";
      }
      return "Arrête le service Docker, purge les paquets Docker et leurs dépendances (docker.io, docker-compose-v2, docker-ce, containerd…), supprime /var/lib/docker et retire votre compte du groupe docker. Votre mot de passe administrateur (pkexec) sera demandé.";
    }
    return "Ferme Docker Desktop et nettoie le dossier ~/.docker (vous pourrez ensuite déplacer /Applications/Docker.app vers la Corbeille).";
  });

  onMount(() => {
    getUninstallCapabilities()
      .then((caps) => {
        capabilities = caps;
      })
      .catch(() => {
        // Fallback to snapshot.docker.os
      });
  });

  async function handleOpenBackups(dirPath: string) {
    try {
      await openLocalFolder(dirPath);
    } catch (e) {
      pushToast({
        tone: "warning",
        title: "Ouverture du dossier impossible",
        message: normalizeAppError(e).message,
      });
    }
  }

  async function handleUninstall() {
    if (!canConfirm) return;
    busy = true;
    error = null;
    outcome = null;
    try {
      const res = await uninstallIanseoEnvironment(
        backupBefore,
        removeDockerAndDeps && !(os === "linux" && isWsl),
        confirmWord.trim(),
      );
      outcome = res;
      acknowledged = false;
      confirmWord = "";
      onUninstallComplete(res.snapshot);
      pushToast({
        tone: "success",
        title: res.dockerRemoved
          ? "Ianseo, Docker et ses dépendances supprimés"
          : "Environnement Ianseo nettoyé",
        message: res.safetyBackupNote ?? "Vos sauvegardes dans backups/ ont été conservées.",
        actionLabel: res.preservedBackupDir ? "Ouvrir backups/" : undefined,
        onAction: res.preservedBackupDir
          ? () => handleOpenBackups(res.preservedBackupDir!)
          : undefined,
        persistent: true,
      });
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  async function handleLaunchWindowsUninstaller() {
    launchingUninstaller = true;
    error = null;
    try {
      await launchAppUninstaller();
    } catch (e) {
      launchingUninstaller = false;
      error = normalizeAppError(e);
    }
  }
</script>

<!-- En-tête de page -->
<section class="card card--danger">
  <div class="page-head">
    <div class="title-row">
      <h1 style="font-size: 1.35rem; color: var(--danger-ink);">
        {embedded ? "Désinstallation" : "Désinstallation complète"}
      </h1>
      <InfoTip
        label="Aide : Désinstallation"
        text="Supprime proprement les conteneurs, volumes et images Docker d’Ianseo, avec une case optionnelle pour désinstaller également Docker et toutes ses dépendances. Vos sauvegardes dans backups/ ne sont jamais effacées."
      />
    </div>

    <span class="status-dot-item status-dot-item--muted">
      <span
        class={["status-dot", removeDockerAndDeps ? "status-dot--error" : "status-dot--busy"]}
      ></span>
      <span>{removeDockerAndDeps ? "Ianseo + Docker" : "Ianseo uniquement"}</span>
    </span>
  </div>
</section>

{#if error}
  <div class="stack-gap">
    <ErrorCard {error} busy={isBusy} onOpenLogs={onOpenLogs} />
  </div>
{/if}

{#if outcome}
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="check-circle" size={17} />
        <h2 style="font-size: 1.05rem;">Nettoyage terminé</h2>
      </div>
    </div>

    <p style="font-size: 0.9rem; margin-bottom: 10px;">
      {outcome.nextSteps}
    </p>

    {#if outcome.safetyBackupNote}
      <p class="field__hint" style="margin-bottom: 8px;">
        <strong>Sauvegarde préalable :</strong>
        {outcome.safetyBackupNote}
      </p>
    {/if}

    {#if outcome.warnings.length > 0}
      <div class="subcard" style="margin-bottom: 10px;">
        <strong style="font-size: 0.84rem;">Informations</strong>
        <ul style="margin: 6px 0 0 18px; font-size: 0.84rem;">
          {#each outcome.warnings as warn}
            <li>{warn}</li>
          {/each}
        </ul>
      </div>
    {/if}

    <div class="actions-row">
      {#if outcome.launcherUninstallerAvailable}
        <button
          type="button"
          class="btn btn-danger btn--sm"
          disabled={isBusy}
          onclick={handleLaunchWindowsUninstaller}
        >
          <Icon name="trash" size={14} />
          <span>
            {launchingUninstaller
              ? "Ouverture du désinstalleur…"
              : "Lancer le désinstalleur Windows"}
          </span>
        </button>
      {/if}

      {#if outcome.preservedBackupDir}
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          onclick={() => handleOpenBackups(outcome!.preservedBackupDir!)}
        >
          <Icon name="folder" size={14} />
          <span>Ouvrir le dossier backups/</span>
        </button>
      {/if}
    </div>
  </section>
{/if}

<!-- Carte 1 : Options de désinstallation -->
<section class="card stack-gap">
  <div class="card-head">
    <div class="title-row">
      <Icon name="sliders" size={17} />
      <h2 style="font-size: 1.05rem;">Options de désinstallation</h2>
      <InfoTip
        label="Aide : Options de désinstallation"
        text="Sous Windows, la même case à cocher est également disponible directement dans le désinstalleur Windows (Paramètres → Applications → Ianseo Docker)."
      />
    </div>
  </div>

  <div class="pref-list">
    <div class="pref-row">
      <div class="pref-row__info">
        <span class="pref-row__title">
          <Icon name="shield" size={15} />
          <span>Sauvegarde de sécurité préalable</span>
        </span>
        <span class="pref-row__desc">
          {#if stackRunning}
            Exporte vos compétitions (<span class="mono">.ianseo</span> + dump
            <span class="mono">.sql</span>) dans <span class="mono">backups/</span> avant de supprimer
            les conteneurs.
          {:else}
            Vos sauvegardes existantes dans <span class="mono">{snapshot.backupDir}</span> sont
            toujours conservées par sécurité.
          {/if}
        </span>
      </div>
      <div class="pref-row__control">
        <button
          type="button"
          class="icon-btn icon-btn--sm"
          title="Ouvrir le dossier backups/"
          aria-label="Ouvrir le dossier de sauvegardes"
          onclick={() => handleOpenBackups(snapshot.backupDir)}
        >
          <Icon name="folder" size={15} />
        </button>
        <button
          type="button"
          role="switch"
          aria-checked={backupBefore}
          aria-label="Sauvegarder avant de désinstaller"
          class={["switch", backupBefore && "switch--on"]}
          disabled={isBusy}
          onclick={() => (backupBefore = !backupBefore)}
        >
          <span class="switch__thumb"></span>
        </button>
      </div>
    </div>
  </div>

  <!-- Case à cocher principale demandée : supprimer Docker et toutes les dépendances -->
  <label
    class={removeDockerAndDeps ? "ack-box" : "checkbox-row"}
    style={removeDockerAndDeps
      ? "margin-top: 14px;"
      : "margin-top: 14px; padding: 11px 13px; border-radius: var(--radius-sm); border: 1px solid var(--border); background: var(--surface-subtle);"}
  >
    <input
      type="checkbox"
      bind:checked={removeDockerAndDeps}
      disabled={isBusy || (os === "linux" && isWsl)}
    />
    <span style="display: flex; flex-direction: column; gap: 4px;">
      <strong style="font-size: 0.9rem;">
        Supprimer également Docker et toutes les dépendances
      </strong>
      <span class="field__hint" style="font-size: 0.82rem; line-height: 1.4;">
        {dockerRemovalSummary}
      </span>
      {#if !canAutoUninstallDocker && os === "linux" && !isWsl}
        <span class="field__hint" style="font-size: 0.8rem; color: var(--danger-ink);">
          La suppression automatique des paquets Docker nécessite Ubuntu/Debian avec
          <span class="mono">pkexec</span> et <span class="mono">apt-get</span>.
        </span>
      {/if}
    </span>
  </label>

  {#if removeDockerAndDeps}
    <div class="inline-note" style="margin-top: 12px; color: var(--danger-ink);">
      <Icon name="alert" size={15} />
      <span>
        Attention : Docker et tous les conteneurs/volumes Docker présents sur cet ordinateur seront
        supprimés (y compris ceux sans lien avec Ianseo). Votre dossier
        <span class="mono">backups/</span> reste intact.
      </span>
    </div>
  {/if}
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
      {#if removeDockerAndDeps}
        Je confirme vouloir supprimer les conteneurs, volumes et images Ianseo ainsi que
        <strong>Docker et toutes ses dépendances</strong> sur cet ordinateur (mes sauvegardes dans
        <span class="mono">backups/</span> seront conservées).
      {:else}
        Je confirme vouloir supprimer les conteneurs, volumes et images Docker d’Ianseo (Docker et
        mes sauvegardes dans <span class="mono">backups/</span> seront conservés).
      {/if}
    </span>
  </label>

  <div
    style="display: flex; align-items: flex-end; justify-content: space-between; gap: 12px; flex-wrap: wrap; margin-top: 14px;"
  >
    <div class="field" style="margin-bottom: 0; flex: 1; min-width: 220px;">
      <label for="confirm-uninstall">
        Saisissez <span class="mono">DÉSINSTALLER</span> pour déverrouiller l’action
      </label>
      <div class="confirm-word-wrap">
        <input
          id="confirm-uninstall"
          class="input mono"
          autocomplete="off"
          placeholder="DÉSINSTALLER"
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
      onclick={handleUninstall}
    >
      <Icon name="trash" size={15} />
      <span>
        {isBusy
          ? "Désinstallation…"
          : removeDockerAndDeps
            ? "Supprimer Ianseo et Docker"
            : "Nettoyer Ianseo"}
      </span>
    </button>
  </div>
</section>
