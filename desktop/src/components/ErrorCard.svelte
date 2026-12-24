<script lang="ts">
  import type { AppError } from "../lib/types";
  import { openExternalUrl } from "../lib/api";

  interface Props {
    error: AppError;
    canLaunchDocker?: boolean;
    busy?: boolean;
    onRetry?: () => void;
    onLaunchDocker?: () => void;
    onSwitchPort?: (port: number) => void;
    onRestoreBackup?: () => void;
    onOpenLogs?: () => void;
  }

  let {
    error,
    canLaunchDocker = false,
    busy = false,
    onRetry,
    onLaunchDocker,
    onSwitchPort,
    onRestoreBackup,
    onOpenLogs,
  }: Props = $props();

  let copied = $state(false);
  let copiedCmd = $state(false);
  let copiedUrl = $state(false);
  let openUrlError = $state<string | null>(null);

  const DOCKER_DOWNLOAD_URL = "https://www.docker.com/products/docker-desktop/";
  const LINUX_DOCKER_CMD = "sudo apt update && sudo apt install -y docker.io docker-compose-v2";

  const hasLinuxAptHint = $derived(
    Boolean(error.suggestion && error.suggestion.includes("sudo apt")),
  );

  async function openDownloadPage() {
    openUrlError = null;
    try {
      await openExternalUrl(DOCKER_DOWNLOAD_URL);
    } catch {
      openUrlError = DOCKER_DOWNLOAD_URL;
    }
  }

  async function copyLinuxCommand() {
    try {
      await navigator.clipboard.writeText(LINUX_DOCKER_CMD);
      copiedCmd = true;
      setTimeout(() => (copiedCmd = false), 2000);
    } catch {
      // Clipboard may be unavailable in restricted contexts
    }
  }

  async function copyDownloadUrl() {
    try {
      await navigator.clipboard.writeText(DOCKER_DOWNLOAD_URL);
      copiedUrl = true;
      setTimeout(() => (copiedUrl = false), 2000);
    } catch {
      // Clipboard may be unavailable in restricted contexts
    }
  }

  async function copyDetails() {
    if (!error.technicalDetails) return;
    try {
      await navigator.clipboard.writeText(error.technicalDetails);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      // Clipboard may be unavailable in restricted contexts
    }
  }
</script>

<section class="error-card" role="alert">
  <div class="error-card__header">
    <span class="error-card__icon" aria-hidden="true">!</span>
    <div>
      <h3 class="error-card__title">{error.title}</h3>
      <p class="error-card__message">{error.message}</p>
    </div>
  </div>

  {#if error.suggestion}
    <p class="error-card__suggestion">
      <strong>Conseil :</strong> {error.suggestion}
    </p>
  {/if}

  <div class="error-card__actions">
    {#if error.remediation === "installDocker"}
      <button
        type="button"
        class="btn btn-primary"
        onclick={openDownloadPage}
      >
        Télécharger Docker Desktop
      </button>
      {#if hasLinuxAptHint}
        <button type="button" class="btn btn-secondary" onclick={copyLinuxCommand}>
          {copiedCmd ? "Commande copiée ✓" : "Copier la commande Linux"}
        </button>
      {/if}
      {#if onRetry}
        <button type="button" class="btn btn-secondary" disabled={busy} onclick={onRetry}>
          Revérifier
        </button>
      {/if}
    {:else if error.remediation === "startDockerDesktop"}
      {#if canLaunchDocker && onLaunchDocker}
        <button type="button" class="btn btn-primary" disabled={busy} onclick={onLaunchDocker}>
          Lancer Docker Desktop
        </button>
      {/if}
      {#if onRetry}
        <button type="button" class="btn btn-secondary" disabled={busy} onclick={onRetry}>
          Revérifier
        </button>
      {/if}
    {:else if error.remediation === "switchPort" && error.suggestedPort && onSwitchPort}
      <button
        type="button"
        class="btn btn-primary"
        disabled={busy}
        onclick={() => onSwitchPort(error.suggestedPort!)}
      >
        Utiliser le port {error.suggestedPort} (libre)
      </button>
    {:else if error.remediation === "restoreEnvBackup" && onRestoreBackup}
      <button type="button" class="btn btn-primary" disabled={busy} onclick={onRestoreBackup}>
        Restaurer la configuration précédente
      </button>
    {:else if error.remediation === "openLogs" && onOpenLogs}
      <button type="button" class="btn btn-primary" onclick={onOpenLogs}>
        Ouvrir les journaux
      </button>
      {#if onRetry}
        <button type="button" class="btn btn-secondary" disabled={busy} onclick={onRetry}>
          Réessayer
        </button>
      {/if}
    {:else if onRetry}
      <button type="button" class="btn btn-primary" disabled={busy} onclick={onRetry}>
        Réessayer
      </button>
    {/if}
  </div>

  {#if openUrlError}
    <p class="error-card__suggestion">
      Impossible d’ouvrir le navigateur automatiquement. Ouvrez cette adresse manuellement :
      <code>{openUrlError}</code>
      <button type="button" class="btn-link" onclick={copyDownloadUrl}>
        {copiedUrl ? "Lien copié ✓" : "Copier le lien"}
      </button>
    </p>
  {/if}

  {#if error.technicalDetails}
    <details class="tech-details">
      <summary>Voir les détails techniques (pour l’entraide)</summary>
      <div class="tech-details__bar">
        <span>Les mots de passe sont automatiquement masqués.</span>
        <button type="button" class="btn-link" onclick={copyDetails}>
          {copied ? "Copié ✓" : "Copier"}
        </button>
      </div>
      <pre>{error.technicalDetails}</pre>
    </details>
  {/if}
</section>
