<script lang="ts">
  import type { AppError } from "../lib/types";
  import { openExternalUrl } from "../lib/api";
  import ConsoleOutput from "./ConsoleOutput.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    error: AppError;
    canLaunchDocker?: boolean;
    canAutoInstallDocker?: boolean;
    launchingDocker?: boolean;
    os?: "windows" | "macos" | "linux";
    busy?: boolean;
    onRetry?: () => void;
    onLaunchDocker?: () => void;
    onInstallDocker?: (approved: boolean) => void;
    onOpenDockerGuide?: () => void;
    onFixLinuxPermissions?: (approved: boolean) => void;
    onSwitchPort?: (port: number) => void;
    onRestoreBackup?: () => void;
    onOpenLogs?: () => void;
  }

  let {
    error,
    canLaunchDocker = false,
    canAutoInstallDocker = false,
    launchingDocker = false,
    os,
    busy = false,
    onRetry,
    onLaunchDocker,
    onInstallDocker,
    onOpenDockerGuide,
    onFixLinuxPermissions,
    onSwitchPort,
    onRestoreBackup,
    onOpenLogs,
  }: Props = $props();

  let copied = $state(false);
  let copiedCmd = $state(false);
  let copiedUrl = $state(false);
  let openUrlError = $state<string | null>(null);
  let showInstallConsent = $state(false);
  let installApproved = $state(false);
  let showPermConsent = $state(false);
  let permApproved = $state(false);

  const DOCKER_DOWNLOAD_URL = "https://www.docker.com/products/docker-desktop/";
  const LINUX_DOCKER_CMD = "sudo apt update && sudo apt install -y docker.io docker-compose-v2";

  const hasLinuxAptHint = $derived(
    os === "linux" || Boolean(error.suggestion && error.suggestion.includes("sudo apt")),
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

  function confirmAutoInstall() {
    if (!installApproved || !onInstallDocker) return;
    showInstallConsent = false;
    installApproved = false;
    onInstallDocker(true);
  }

  function confirmFixLinuxPermissions() {
    if (!permApproved || !onFixLinuxPermissions) return;
    showPermConsent = false;
    permApproved = false;
    onFixLinuxPermissions(true);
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
    {#if error.remediation === "installDocker" || error.remediation === "installComposeV2"}
      {#if canAutoInstallDocker && onInstallDocker}
        <button
          type="button"
          class="btn btn-primary"
          disabled={busy}
          onclick={() => {
            installApproved = false;
            showInstallConsent = !showInstallConsent;
          }}
        >
          <Icon name="download" size={15} />
          <span>Installer Docker automatiquement</span>
        </button>
      {/if}
      {#if onOpenDockerGuide}
        <button
          type="button"
          class={canAutoInstallDocker && onInstallDocker ? "btn btn-secondary" : "btn btn-primary"}
          disabled={busy}
          onclick={onOpenDockerGuide}
        >
          <Icon name="book" size={15} />
          <span>Guide d’installation (tuto)</span>
        </button>
      {/if}
      <button
        type="button"
        class={
          (canAutoInstallDocker && onInstallDocker) || onOpenDockerGuide
            ? "btn btn-secondary"
            : "btn btn-primary"
        }
        disabled={busy}
        onclick={openDownloadPage}
      >
        {canAutoInstallDocker && onInstallDocker
          ? "Télécharger manuellement"
          : "Télécharger Docker Desktop"}
      </button>
      {#if hasLinuxAptHint}
        <button type="button" class="btn btn-secondary" disabled={busy} onclick={copyLinuxCommand}>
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
        <button
          type="button"
          class="btn btn-primary"
          disabled={busy || launchingDocker}
          onclick={onLaunchDocker}
        >
          <Icon name="play" size={15} />
          <span>{launchingDocker ? "Lancement de Docker…" : "Lancer Docker"}</span>
        </button>
      {/if}
      {#if onRetry}
        <button type="button" class="btn btn-secondary" disabled={busy} onclick={onRetry}>
          Revérifier
        </button>
      {/if}
      {#if onOpenDockerGuide}
        <button type="button" class="btn btn-secondary" disabled={busy} onclick={onOpenDockerGuide}>
          <Icon name="help-circle" size={15} />
          <span>Aide / Guide Docker</span>
        </button>
      {/if}
    {:else if error.remediation === "fixLinuxDockerGroup"}
      {#if onFixLinuxPermissions}
        <button
          type="button"
          class="btn btn-primary"
          disabled={busy}
          onclick={() => {
            permApproved = false;
            showPermConsent = !showPermConsent;
          }}
        >
          Corriger les droits Docker automatiquement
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

  {#if launchingDocker && error.remediation === "startDockerDesktop"}
    <p class="alert-info" role="status" style="margin-top: 2px;">
      Lancement de Docker en cours… Patientez quelques instants (30 à 60 secondes au premier
      démarrage), la détection est automatique.
    </p>
  {/if}

  {#if showInstallConsent && canAutoInstallDocker && onInstallDocker}
    <div
      class="card"
      style="margin-top: 14px; padding: 14px 16px; background: var(--surface); border-color: var(--primary);"
    >
      <h4 style="margin-bottom: 8px;">Approbation requise & information RGPD</h4>
      <ul style="margin: 0 0 10px 18px; padding: 0; font-size: 0.9rem; line-height: 1.5;">
        {#if os === "linux"}
          <li>
            <strong>Installation système :</strong> télécharge et installe les paquets libres
            <span class="mono">docker.io</span> et <span class="mono">docker-compose-v2</span> depuis
            les dépôts officiels Ubuntu/Debian, démarre le service Docker et autorise votre compte
            utilisateur (une fenêtre système vous demandera votre mot de passe administrateur).
          </li>
        {:else}
          <li>
            <strong>Logiciel tiers (Docker Desktop) :</strong> télécharge l’installeur officiel
            signé depuis <span class="mono">desktop.docker.com</span> (édité par Docker Inc.), lance
            l’installation (une fenêtre Windows UAC vous demandera confirmation) et démarre Docker
            Desktop. Gratuit pour un usage personnel, associatif ou petite structure — vérifiez les
            <button
              type="button"
              class="btn-link"
              style="padding: 0 2px; font-size: inherit;"
              onclick={() =>
                openExternalUrl("https://www.docker.com/legal/docker-subscription-service-agreement/")}
            >
              conditions Docker Subscription Service Agreement
            </button>.
          </li>
        {/if}
        <li>
          <strong>Confidentialité et RGPD :</strong> <strong>Ianseo Docker</strong> ne collecte ni ne
          transmet aucune donnée personnelle ou télémétrie. Vos compétitions, noms d’archers (dont
          mineurs), licences, photos et sauvegardes restent <strong>strictement en local sur cet ordinateur</strong>.
        </li>
        <li>
          <strong>Connexions réseau externes :</strong> seule l’adresse IP publique de votre connexion
          est visible par les serveurs officiels sollicités : {os === "linux"
            ? "dépôts Ubuntu/Debian"
            : "desktop.docker.com"} pour Docker, <span class="mono">ianseo.net</span> lors du
          téléchargement ou de la mise à jour d’Ianseo, et <span class="mono">github.com</span> si
          vous installez des modules tiers ou laissez activée la vérification de mise à jour.
        </li>
      </ul>

      <label class="checkbox-row" style="margin-bottom: 12px;">
        <input type="checkbox" bind:checked={installApproved} disabled={busy} />
        <span>
          J’ai pris connaissance des informations ci-dessus et j’autorise le téléchargement,
          l’installation et le démarrage automatique de Docker sur cet ordinateur.
        </span>
      </label>

      <div class="actions-row" style="margin: 0;">
        <button
          type="button"
          class="btn btn-primary"
          disabled={busy || !installApproved}
          onclick={confirmAutoInstall}
        >
          Confirmer, installer et démarrer Docker
        </button>
        <button
          type="button"
          class="btn btn-secondary"
          disabled={busy}
          onclick={() => {
            showInstallConsent = false;
            installApproved = false;
          }}
        >
          Annuler
        </button>
      </div>
    </div>
  {/if}

  {#if showPermConsent && onFixLinuxPermissions}
    <div
      class="card"
      style="margin-top: 14px; padding: 14px 16px; background: var(--surface); border-color: var(--primary);"
    >
      <h4 style="margin-bottom: 8px;">Approbation requise — Droits Docker (Linux)</h4>
      <p class="field__hint" style="margin-bottom: 10px;">
        Votre mot de passe administrateur va être demandé par le système (<span class="mono">pkexec</span>)
        pour démarrer Docker, ajouter votre compte au groupe <span class="mono">docker</span> et
        activer l’accès immédiat. Note sécurité : l’appartenance au groupe <span class="mono">docker</span>
        confère des privilèges équivalents à l’administrateur système (<span class="mono">root</span>)
        sur cet ordinateur. Aucune donnée n’est envoyée sur Internet.
      </p>
      <label class="checkbox-row" style="margin-bottom: 12px;">
        <input type="checkbox" bind:checked={permApproved} disabled={busy} />
        <span>J’autorise l’attribution des droits Docker à mon compte utilisateur local.</span>
      </label>
      <div class="actions-row" style="margin: 0;">
        <button
          type="button"
          class="btn btn-primary"
          disabled={busy || !permApproved}
          onclick={confirmFixLinuxPermissions}
        >
          Confirmer et appliquer les droits
        </button>
        <button
          type="button"
          class="btn btn-secondary"
          disabled={busy}
          onclick={() => {
            showPermConsent = false;
            permApproved = false;
          }}
        >
          Annuler
        </button>
      </div>
    </div>
  {/if}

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
      <div style="margin-top: 6px;">
        <ConsoleOutput text={error.technicalDetails} maxHeight="220px" />
      </div>
    </details>
  {/if}
</section>
