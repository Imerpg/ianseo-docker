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
        onclick={() => openExternalUrl("https://www.docker.com/products/docker-desktop/")}
      >
        Télécharger Docker Desktop
      </button>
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
