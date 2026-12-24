<script lang="ts">
  import { onMount } from "svelte";
  import QRCode from "qrcode";
  import {
    applyPortFix,
    fixDockerLinuxPermissions,
    installDockerAutomatically,
    launchDockerDesktop,
    onStackProgress,
    openExternalUrl,
    openLocalFolder,
    restartStack,
    restoreEnvBackup,
    startStack,
    stopStack,
  } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type DashboardSnapshot,
    type ProgressEvent,
    type ServiceStatus,
    type StackLifecycleState,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    onRefresh: () => Promise<void>;
    onSwitchWorkspace: () => Promise<void>;
    onOpenLogs: () => void;
    onOpenSecuritySettings: () => void;
  }

  let { snapshot, onRefresh, onSwitchWorkspace, onOpenLogs, onOpenSecuritySettings }: Props =
    $props();

  let localBusy = $state(false);
  let actionError = $state<AppError | null>(null);
  let dockerNote = $state<string | null>(null);
  let progress = $state<ProgressEvent | null>(null);
  let detailLines = $state<string[]>([]);
  let selectedLanIndex = $state(0);
  let copiedUrl = $state(false);
  let qrSvg = $state("");
  let qrLargeSvg = $state("");
  let showQrModal = $state(false);
  let confirmSwitchWorkspace = $state(false);

  const isBusy = $derived(localBusy || snapshot.activeOperation !== null);
  const isHealthy = $derived(snapshot.lifecycle === "healthy");
  const isStopped = $derived(snapshot.lifecycle === "stopped");
  const dockerUnavailable = $derived(snapshot.lifecycle === "dockerUnavailable");
  const displayedError = $derived(actionError ?? snapshot.lastError);

  const webService = $derived(snapshot.services.find((s) => s.service === "web") ?? null);
  const dbService = $derived(snapshot.services.find((s) => s.service === "db") ?? null);

  const selectedLan = $derived(
    snapshot.lanAddresses.length > 0
      ? snapshot.lanAddresses[Math.min(selectedLanIndex, snapshot.lanAddresses.length - 1)]
      : null,
  );

  const heroStatus = $derived.by(() => {
    switch (snapshot.lifecycle) {
      case "healthy":
        return {
          title: "Ianseo est prêt pour le tir",
          cls: "hero-banner--ready",
        };
      case "building":
      case "starting":
      case "updating":
      case "degraded":
        return {
          title: "Préparation du serveur Ianseo en cours",
          cls: "hero-banner--busy",
        };
      case "dockerUnavailable":
        return {
          title: "Docker est requis pour démarrer Ianseo",
          cls: "hero-banner--error",
        };
      case "error":
        return {
          title: "Une action est requise sur le serveur",
          cls: "hero-banner--error",
        };
      default:
        return {
          title: "Le serveur Ianseo est arrêté",
          cls: "",
        };
    }
  });

  $effect(() => {
    const url = selectedLan?.url;
    if (!url) {
      qrSvg = "";
      qrLargeSvg = "";
      return;
    }
    QRCode.toString(url, { type: "svg", width: 136, margin: 1 })
      .then((svg) => (qrSvg = svg))
      .catch(() => (qrSvg = ""));
    QRCode.toString(url, { type: "svg", width: 320, margin: 2 })
      .then((svg) => (qrLargeSvg = svg))
      .catch(() => (qrLargeSvg = ""));
  });

  onMount(() => {
    let unlisten: (() => void) | undefined;
    onStackProgress((ev) => {
      progress = ev;
      if (ev.detailLine) {
        detailLines = [...detailLines.slice(-149), ev.detailLine];
      }
    }).then((fn) => (unlisten = fn));

    return () => {
      unlisten?.();
    };
  });

  function lifecycleBadge(state: StackLifecycleState): { label: string; cls: string } {
    switch (state) {
      case "healthy":
        return { label: "En ligne", cls: "badge--healthy" };
      case "building":
        return { label: "Préparation…", cls: "badge--busy" };
      case "starting":
        return { label: "Démarrage…", cls: "badge--busy" };
      case "updating":
        return { label: "Mise à jour…", cls: "badge--busy" };
      case "degraded":
        return { label: "Partiellement démarré", cls: "badge--busy" };
      case "dockerUnavailable":
        return { label: "Docker indisponible", cls: "badge--error" };
      case "error":
        return { label: "Action requise", cls: "badge--error" };
      default:
        return { label: "Arrêté", cls: "badge--stopped" };
    }
  }

  function serviceLabel(svc: ServiceStatus | null): { text: string; cls: string } {
    if (!svc) {
      return { text: "Arrêté", cls: "badge--stopped" };
    }
    if (svc.state === "running" && svc.health === "healthy") {
      return { text: "En ligne", cls: "badge--healthy" };
    }
    if (svc.state === "running" && svc.health === "starting") {
      return { text: "Initialisation…", cls: "badge--busy" };
    }
    if (svc.health === "unhealthy") {
      return { text: "Erreur détectée", cls: "badge--error" };
    }
    if (svc.state === "running") {
      return { text: "Actif", cls: "badge--healthy" };
    }
    return { text: "Arrêté", cls: "badge--stopped" };
  }

  async function runAction(fn: () => Promise<DashboardSnapshot>) {
    localBusy = true;
    actionError = null;
    detailLines = [];
    progress = null;
    try {
      await fn();
      await onRefresh();
    } catch (e) {
      actionError = normalizeAppError(e);
      await onRefresh();
    } finally {
      localBusy = false;
    }
  }

  async function handleLaunchDocker() {
    localBusy = true;
    actionError = null;
    try {
      await launchDockerDesktop();
      for (let i = 0; i < 15; i++) {
        await new Promise((r) => setTimeout(r, 2000));
        await onRefresh();
        if (snapshot.docker.daemonRunning && snapshot.docker.composeV2Available) {
          break;
        }
      }
    } catch (e) {
      actionError = normalizeAppError(e);
    } finally {
      localBusy = false;
    }
  }

  async function handleAutoInstallDocker(approved: boolean) {
    localBusy = true;
    actionError = null;
    dockerNote = null;
    progress = {
      operation: "docker-install",
      stepIndex: 1,
      totalSteps: 4,
      percent: 5,
      label: "Préparation de l’installation de Docker…",
      detailLine: null,
    };
    try {
      const outcome = await installDockerAutomatically(approved);
      dockerNote = outcome.message;
      await onRefresh();
    } catch (e) {
      actionError = normalizeAppError(e);
      await onRefresh();
    } finally {
      localBusy = false;
    }
  }

  async function handleFixLinuxPermissions(approved: boolean) {
    localBusy = true;
    actionError = null;
    dockerNote = null;
    try {
      const outcome = await fixDockerLinuxPermissions(approved);
      dockerNote = outcome.message;
      await onRefresh();
    } catch (e) {
      actionError = normalizeAppError(e);
      await onRefresh();
    } finally {
      localBusy = false;
    }
  }

  async function copyLanUrl(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      copiedUrl = true;
      setTimeout(() => (copiedUrl = false), 2000);
    } catch {
      // Ignore clipboard failure
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && showQrModal) {
      showQrModal = false;
    }
  }

  const badge = $derived(lifecycleBadge(snapshot.lifecycle));
  const webState = $derived(serviceLabel(webService));
  const dbState = $derived(serviceLabel(dbService));
</script>

<svelte:window onkeydown={handleKeydown} />

{#if snapshot.securityWarnings.highRisk}
  <div class="alert-warning" style="margin-bottom: 16px;" role="alert">
    <strong>Attention sécurité :</strong> cette installation utilise encore les mots de passe par
    défaut tout en étant ouverte sur le réseau local. Personnalisez vos mots de passe avant une
    compétition sur un réseau partagé.
    <button type="button" class="btn-link" onclick={onOpenSecuritySettings}>
      Sécuriser les mots de passe
    </button>
  </div>
{:else if snapshot.securityWarnings.usesDefaultMysqlPassword || snapshot.securityWarnings.usesDefaultRootPassword}
  <div class="alert-info" style="margin-bottom: 16px;">
    <strong>Information :</strong> cette installation importée utilise encore un mot de passe MySQL
    par défaut.
    <button type="button" class="btn-link" onclick={onOpenSecuritySettings}>
      Personnaliser dans les réglages
    </button>
  </div>
{/if}

{#if dockerNote}
  <div class="alert-info" style="margin-bottom: 16px;" role="status">
    {dockerNote}
  </div>
{/if}

{#if displayedError}
  <div style="margin-bottom: 16px;">
    <ErrorCard
      error={displayedError}
      canLaunchDocker={snapshot.docker.canLaunchDesktop}
      canAutoInstallDocker={snapshot.docker.canAutoInstall}
      os={snapshot.docker.os}
      busy={isBusy}
      onRetry={() => (dockerUnavailable ? onRefresh() : runAction(startStack))}
      onLaunchDocker={handleLaunchDocker}
      onInstallDocker={handleAutoInstallDocker}
      onFixLinuxPermissions={handleFixLinuxPermissions}
      onSwitchPort={(port) => runAction(() => applyPortFix(port))}
      onRestoreBackup={() => runAction(restoreEnvBackup)}
      onOpenLogs={onOpenLogs}
    />
  </div>
{/if}

<!-- Bandeau principal du pas de tir -->
<section class={["hero-banner", heroStatus.cls]}>
  <div class="hero-banner__top">
    <div>
      <div style="display: flex; align-items: center; gap: 12px; flex-wrap: wrap;">
        <h1 class="hero-banner__title">{heroStatus.title}</h1>
        <span class="badge {badge.cls}">
          <span class="badge__dot"></span>
          {badge.label}
        </span>
      </div>
      {#if snapshot.workspace}
        <p class="field__hint" style="margin-top: 6px;">
          Dossier actif : <span class="mono">{snapshot.workspace.path}</span>
        </p>
      {/if}
    </div>

    <div class="actions-row">
      <button type="button" class="btn btn-secondary btn--sm" disabled={isBusy} onclick={onRefresh}>
        Actualiser
      </button>
      <button
        type="button"
        class="btn btn-link"
        disabled={isBusy}
        onclick={() => (confirmSwitchWorkspace = !confirmSwitchWorkspace)}
      >
        Changer de dossier
      </button>
    </div>
  </div>

  {#if confirmSwitchWorkspace}
    <div class="confirm-drawer">
      <p style="margin-bottom: 10px;">
        <strong>Changer de dossier d’installation ?</strong> Vous reviendrez à l’assistant pour
        choisir un autre dossier Ianseo. Vos conteneurs et sauvegardes actuels ne seront pas supprimés.
      </p>
      <div class="actions-row">
        <button
          type="button"
          class="btn btn-primary btn--sm"
          disabled={isBusy}
          onclick={() => {
            confirmSwitchWorkspace = false;
            onSwitchWorkspace();
          }}
        >
          Confirmer le changement
        </button>
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          onclick={() => (confirmSwitchWorkspace = false)}
        >
          Annuler
        </button>
      </div>
    </div>
  {/if}

  <div class="actions-row" style="margin-bottom: 14px;">
    <button
      type="button"
      class="btn btn-primary"
      disabled={!isHealthy || isBusy}
      onclick={() => openExternalUrl(snapshot.localUrl)}
    >
      Ouvrir Ianseo
    </button>

    {#if isStopped || dockerUnavailable || snapshot.lifecycle === "error"}
      <button
        type="button"
        class="btn btn-success"
        disabled={isBusy || dockerUnavailable}
        onclick={() => runAction(startStack)}
      >
        Démarrer le serveur
      </button>
    {/if}

    <button
      type="button"
      class="btn btn-secondary"
      disabled={isBusy || isStopped || dockerUnavailable}
      onclick={() => runAction(restartStack)}
    >
      Redémarrer
    </button>

    <button
      type="button"
      class="btn btn-danger-outline"
      disabled={isBusy || isStopped || dockerUnavailable}
      onclick={() => runAction(stopStack)}
    >
      Arrêter
    </button>
  </div>

  {#if isBusy}
    <div class="progress-box" style="margin-bottom: 12px;" role="status" aria-live="polite">
      <div class="progress-box__top">
        <span>
          {progress?.label ?? snapshot.activeOperation?.label ?? "Opération en cours…"}
        </span>
        {#if progress}
          <span class="mono tabular">{progress.percent} %</span>
        {/if}
      </div>
      <div class="progress-track">
        <div class="progress-fill" style="width: {progress?.percent ?? 35}%;"></div>
      </div>
    </div>
  {/if}

  {#if detailLines.length > 0}
    <details class="tech-details">
      <summary>Détails de la dernière opération ({detailLines.length} lignes)</summary>
      <pre>{detailLines.join("\n")}</pre>
    </details>
  {/if}
</section>

<!-- État des deux services -->
<div class="grid-2 stack-gap">
  <section class="card">
    <div style="display: flex; justify-content: space-between; align-items: center; margin-bottom: 8px; gap: 8px;">
      <h2>Serveur web Ianseo</h2>
      <span class="badge {webState.cls}">
        <span class="badge__dot"></span>
        {webState.text}
      </span>
    </div>
    <p class="field__hint">
      Adresse locale : <span class="mono">{snapshot.localUrl}</span>
    </p>
    <p class="field__hint" style="margin-top: 6px;">
      Démarrage :
      <strong>{snapshot.settings.ianseoAutoUpdate ? "Mise à jour automatique active" : "Version figée (mode compétition hors-ligne)"}</strong>
    </p>
  </section>

  <section class="card">
    <div style="display: flex; justify-content: space-between; align-items: center; margin-bottom: 8px; gap: 8px;">
      <h2>Base de données et sauvegardes</h2>
      <span class="badge {dbState.cls}">
        <span class="badge__dot"></span>
        {dbState.text}
      </span>
    </div>
    <p class="field__hint tabular">
      Compétitions sauvegardées :
      <strong>{snapshot.workspace?.backupCompetitionCount ?? 0} fichier(s) .ianseo</strong>
    </p>
    {#if snapshot.backupDir}
      <div style="margin-top: 8px;">
        <button
          type="button"
          class="btn-link"
          style="padding-left: 0;"
          onclick={() => openLocalFolder(snapshot.backupDir)}
        >
          Ouvrir le dossier des sauvegardes
        </button>
      </div>
    {/if}
  </section>
</div>

<!-- Accès réseau tablettes & arbitres -->
<section class="card stack-gap">
  <h2 style="margin-bottom: 8px;">Accès tablettes et arbitres (Wi-Fi local)</h2>

  {#if !snapshot.securityWarnings.exposedOnLan}
    <p class="field__hint">
      L’accès réseau local est désactivé (mode <strong>Cet ordinateur uniquement</strong>).
      Pour connecter des tablettes d’arbitrage, activez le partage réseau dans l’onglet
      <strong>Réglages</strong>.
    </p>
  {:else if selectedLan}
    <div class="lan-box">
      <div style="flex: 1; min-width: 240px;">
        <p class="field__hint" style="margin-bottom: 10px;">
          Depuis une tablette ou un smartphone connecté au <strong>même réseau Wi-Fi</strong>,
          saisissez cette adresse ou scannez le QR code :
        </p>

        {#if snapshot.lanAddresses.length > 1}
          <div style="margin-bottom: 10px;">
            <label for="lan-select" class="field__hint" style="display: block; margin-bottom: 4px;">
              Carte réseau détectée :
            </label>
            <select
              id="lan-select"
              class="input"
              style="max-width: 320px;"
              bind:value={selectedLanIndex}
            >
              {#each snapshot.lanAddresses as addr, idx}
                <option value={idx}>{addr.interfaceName} — {addr.ip}</option>
              {/each}
            </select>
          </div>
        {/if}

        <div class="input-row" style="max-width: 460px;">
          <input class="input mono" readonly aria-label="Adresse réseau Ianseo" value={selectedLan.url} />
          <button
            type="button"
            class="btn btn-secondary"
            onclick={() => copyLanUrl(selectedLan.url)}
          >
            {copiedUrl ? "Copié" : "Copier"}
          </button>
        </div>

        <p class="field__hint" style="margin-top: 8px;">
          Si le pare-feu de votre ordinateur demande une autorisation réseau pour Docker, cliquez sur
          <strong>Autoriser</strong> sur votre réseau privé.
        </p>
      </div>

      {#if qrSvg}
        <div class="qr-frame">
          <div aria-label="QR code d'accès réseau local à Ianseo">
            {@html qrSvg}
          </div>
          <button
            type="button"
            class="btn btn-secondary btn--sm"
            onclick={() => (showQrModal = true)}
          >
            Afficher en grand
          </button>
        </div>
      {/if}
    </div>
  {:else}
    <p class="field__hint">
      Aucune adresse réseau local active détectée pour le moment. Vérifiez votre connexion Wi-Fi ou
      Ethernet.
    </p>
  {/if}
</section>

{#if showQrModal && selectedLan && qrLargeSvg}
  <div class="modal-backdrop" role="presentation">
    <div
      class="modal-dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="qr-modal-title"
      style="text-align: center;"
    >
      <div class="modal-header">
        <h2 id="qr-modal-title" style="font-size: 1.3rem;">Accès tablettes sur le pas de tir</h2>
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          onclick={() => (showQrModal = false)}
        >
          Fermer
        </button>
      </div>

      <p class="field__hint">
        Scannez ce code depuis le même réseau Wi-Fi pour ouvrir Ianseo :
      </p>

      <div style="display: flex; justify-content: center;">
        <div class="qr-frame qr-frame--large">
          {@html qrLargeSvg}
        </div>
      </div>

      <p class="mono" style="font-size: 1.05rem; font-weight: 600; word-break: break-all;">
        {selectedLan.url}
      </p>

      <div class="modal-footer" style="justify-content: center;">
        <button
          type="button"
          class="btn btn-secondary"
          onclick={() => copyLanUrl(selectedLan.url)}
        >
          {copiedUrl ? "Adresse copiée" : "Copier l’adresse"}
        </button>
        <button
          type="button"
          class="btn btn-primary"
          onclick={() => (showQrModal = false)}
        >
          Fermer
        </button>
      </div>
    </div>
  </div>
{/if}
