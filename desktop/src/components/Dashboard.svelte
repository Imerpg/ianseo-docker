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

  $effect(() => {
    const url = selectedLan?.url;
    if (!url) {
      qrSvg = "";
      return;
    }
    QRCode.toString(url, { type: "svg", width: 132, margin: 1 })
      .then((svg) => (qrSvg = svg))
      .catch(() => (qrSvg = ""));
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
        return { label: "En ligne — Prêt", cls: "badge--healthy" };
      case "building":
        return { label: "Préparation du serveur…", cls: "badge--busy" };
      case "starting":
        return { label: "Démarrage en cours…", cls: "badge--busy" };
      case "updating":
        return { label: "Mise à jour en cours…", cls: "badge--busy" };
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

  const badge = $derived(lifecycleBadge(snapshot.lifecycle));
  const webState = $derived(serviceLabel(webService));
  const dbState = $derived(serviceLabel(dbService));
</script>

{#if snapshot.securityWarnings.highRisk}
  <div class="alert-warning" style="margin-bottom: 16px;">
    <strong>Attention sécurité :</strong> cette installation utilise encore les mots de passe par
    défaut tout en étant ouverte sur le réseau local. Pensez à personnaliser vos mots de passe avant
    une compétition sur un réseau partagé.
    <button type="button" class="btn-link" onclick={onOpenSecuritySettings}>
      Sécuriser les mots de passe →
    </button>
  </div>
{:else if snapshot.securityWarnings.usesDefaultMysqlPassword || snapshot.securityWarnings.usesDefaultRootPassword}
  <div class="alert-info" style="margin-bottom: 16px;">
    <strong>Information :</strong> cette installation importée utilise encore un mot de passe MySQL
    par défaut.
    <button type="button" class="btn-link" onclick={onOpenSecuritySettings}>
      Personnaliser dans les réglages →
    </button>
  </div>
{/if}

{#if dockerNote}
  <div class="alert-info" style="margin-bottom: 16px;">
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

<!-- Main status & controls card -->
<section class="card">
  <div
    style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; flex-wrap: wrap; margin-bottom: 18px;"
  >
    <div>
      <div style="display: flex; align-items: center; gap: 12px; flex-wrap: wrap;">
        <h2 style="font-size: 1.35rem;">Tableau de bord</h2>
        <span class="badge {badge.cls}">
          <span class="badge__dot"></span>
          {badge.label}
        </span>
      </div>
      {#if snapshot.workspace}
        <p class="field__hint" style="margin-top: 4px;">
          Dossier actif : <span class="mono">{snapshot.workspace.path}</span>
        </p>
      {/if}
    </div>

    <div class="actions-row">
      <button type="button" class="btn btn-secondary" disabled={isBusy} onclick={onRefresh}>
        Actualiser
      </button>
      <button type="button" class="btn btn-link" disabled={isBusy} onclick={onSwitchWorkspace}>
        Changer de dossier
      </button>
    </div>
  </div>

  <div class="actions-row" style="margin-bottom: 16px;">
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
        Démarrer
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
    <div class="progress-box" style="margin-bottom: 12px;">
      <div class="progress-box__top">
        <span>
          {progress?.label ?? snapshot.activeOperation?.label ?? "Opération en cours…"}
        </span>
        {#if progress}
          <span>{progress.percent} %</span>
        {/if}
      </div>
      <div class="progress-track">
        <div class="progress-fill" style="width: {progress?.percent ?? 35}%;"></div>
      </div>
    </div>
  {/if}

  {#if detailLines.length > 0}
    <details class="tech-details">
      <summary>Voir les détails de la dernière opération ({detailLines.length} lignes)</summary>
      <pre>{detailLines.join("\n")}</pre>
    </details>
  {/if}
</section>

<!-- Services status -->
<div class="grid-2 stack-gap">
  <section class="card">
    <div style="display: flex; justify-content: space-between; align-items: center; margin-bottom: 8px;">
      <h3>Serveur Ianseo</h3>
      <span class="badge {webState.cls}">
        <span class="badge__dot"></span>
        {webState.text}
      </span>
    </div>
    <p class="field__hint">
      Adresse locale : <span class="mono">{snapshot.localUrl}</span>
    </p>
    <p class="field__hint" style="margin-top: 4px;">
      Mise à jour auto au démarrage :
      <strong>{snapshot.settings.ianseoAutoUpdate ? "Activée" : "Désactivée (mode hors-ligne)"}</strong>
    </p>
  </section>

  <section class="card">
    <div style="display: flex; justify-content: space-between; align-items: center; margin-bottom: 8px;">
      <h3>Base de données</h3>
      <span class="badge {dbState.cls}">
        <span class="badge__dot"></span>
        {dbState.text}
      </span>
    </div>
    <p class="field__hint">
      Sauvegardes de compétitions détectées :
      <strong>{snapshot.workspace?.backupCompetitionCount ?? 0} fichier(s) .ianseo</strong>
    </p>
    {#if snapshot.workspace}
      <div style="margin-top: 8px;">
        <button
          type="button"
          class="btn-link"
          style="padding-left: 0;"
          onclick={() => openLocalFolder(`${snapshot.workspace!.path}/backups`)}
        >
          Ouvrir le dossier des sauvegardes →
        </button>
      </div>
    {/if}
  </section>
</div>

<!-- Local network access card -->
<section class="card stack-gap">
  <h3 style="margin-bottom: 8px;">Accès depuis d’autres appareils (tablettes / arbitres)</h3>

  {#if !snapshot.securityWarnings.exposedOnLan}
    <p class="field__hint">
      L’accès réseau local est actuellement désactivé (mode <strong>Cet ordinateur uniquement</strong>).
      Ianseo n’est accessible qu’à l’adresse <span class="mono">{snapshot.localUrl}</span>.
    </p>
  {:else if selectedLan}
    <div class="lan-box">
      <div style="flex: 1; min-width: 240px;">
        <p class="field__hint" style="margin-bottom: 10px;">
          Depuis une tablette ou un smartphone connecté au <strong>même réseau Wi-Fi</strong>,
          ouvrez cette adresse ou scannez le QR code :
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

        <div class="input-row" style="max-width: 440px;">
          <input class="input mono" readonly value={selectedLan.url} />
          <button
            type="button"
            class="btn btn-secondary"
            onclick={() => copyLanUrl(selectedLan.url)}
          >
            {copiedUrl ? "Copié ✓" : "Copier"}
          </button>
        </div>

        <p class="field__hint" style="margin-top: 8px;">
          Si le pare-feu de votre ordinateur demande une autorisation réseau pour Docker, cliquez sur
          <strong>Autoriser</strong> sur votre réseau privé.
        </p>
      </div>

      {#if qrSvg}
        <div class="qr-frame" aria-label="QR code d'accès réseau local à Ianseo">
          {@html qrSvg}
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
