<script lang="ts">
  import QRCode from "qrcode";
  import {
    applyPortFix,
    fixDockerLinuxPermissions,
    installDockerAutomatically,
    launchDockerDesktop,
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
    type ServiceStatus,
    type StackLifecycleState,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    onRefresh: () => Promise<void>;
    onOpenLogs: () => void;
    onOpenNetworkSettings: () => void;
    onOpenSecuritySettings: () => void;
    onNotifyDone: (msg: string) => void;
  }

  let {
    snapshot,
    onRefresh,
    onOpenLogs,
    onOpenNetworkSettings,
    onOpenSecuritySettings,
    onNotifyDone,
  }: Props = $props();

  let localBusy = $state(false);
  let actionError = $state<AppError | null>(null);
  let dockerNote = $state<string | null>(null);
  let selectedLanIndex = $state(0);
  let copiedUrl = $state(false);
  let qrSvg = $state("");
  let qrLargeSvg = $state("");
  let showQrModal = $state(false);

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
        return { title: "Ianseo est prêt", cls: "hero-banner--ready" };
      case "building":
      case "starting":
      case "updating":
      case "degraded":
        return { title: "Préparation d’Ianseo…", cls: "hero-banner--busy" };
      case "dockerUnavailable":
        return { title: "Démarrage impossible pour l’instant", cls: "hero-banner--error" };
      case "error":
        return { title: "Action requise", cls: "hero-banner--error" };
      default:
        return { title: "Ianseo est arrêté", cls: "" };
    }
  });

  $effect(() => {
    const url = selectedLan?.url;
    if (!url) {
      qrSvg = "";
      qrLargeSvg = "";
      return;
    }
    QRCode.toString(url, { type: "svg", width: 92, margin: 1 })
      .then((svg) => (qrSvg = svg))
      .catch(() => (qrSvg = ""));
    QRCode.toString(url, { type: "svg", width: 320, margin: 2 })
      .then((svg) => (qrLargeSvg = svg))
      .catch(() => (qrLargeSvg = ""));
  });

  function lifecycleBadge(state: StackLifecycleState): { label: string; cls: string } {
    switch (state) {
      case "healthy":
        return { label: "En ligne", cls: "badge--healthy" };
      case "building":
      case "starting":
      case "updating":
      case "degraded":
        return { label: "En cours…", cls: "badge--busy" };
      case "dockerUnavailable":
      case "error":
        return { label: "Erreur", cls: "badge--error" };
      default:
        return { label: "Arrêté", cls: "badge--stopped" };
    }
  }

  function serviceState(web: ServiceStatus | null, db: ServiceStatus | null): { text: string; cls: string } {
    if (web?.state === "running" && db?.state === "running") {
      if (web.health === "healthy" || !web.health) {
        return { text: "Actif", cls: "badge--healthy" };
      }
      return { text: "Démarrage…", cls: "badge--busy" };
    }
    if (web?.health === "unhealthy" || db?.health === "unhealthy") {
      return { text: "Erreur", cls: "badge--error" };
    }
    return { text: "Arrêté", cls: "badge--stopped" };
  }

  async function runAction(fn: () => Promise<DashboardSnapshot>, doneMsg: string) {
    localBusy = true;
    actionError = null;
    try {
      await fn();
      await onRefresh();
      onNotifyDone(doneMsg);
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
        if (snapshot.docker.daemonRunning && snapshot.docker.composeV2Available) break;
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
  const combinedState = $derived(serviceState(webService, dbService));
</script>

<svelte:window onkeydown={handleKeydown} />

{#if snapshot.securityWarnings.highRisk}
  <div class="alert-warning" style="margin-bottom: 14px;" role="alert">
    <strong>Mots de passe par défaut actifs sur le réseau.</strong>
    <button type="button" class="btn-link" onclick={onOpenSecuritySettings}>
      Sécuriser maintenant
    </button>
  </div>
{/if}

{#if dockerNote}
  <div class="alert-info" style="margin-bottom: 14px;" role="status">
    {dockerNote}
  </div>
{/if}

{#if displayedError}
  <div style="margin-bottom: 14px;">
    <ErrorCard
      error={displayedError}
      canLaunchDocker={snapshot.docker.canLaunchDesktop}
      canAutoInstallDocker={snapshot.docker.canAutoInstall}
      os={snapshot.docker.os}
      busy={isBusy}
      onRetry={() => (dockerUnavailable ? onRefresh() : runAction(startStack, "Ianseo est démarré."))}
      onLaunchDocker={handleLaunchDocker}
      onInstallDocker={handleAutoInstallDocker}
      onFixLinuxPermissions={handleFixLinuxPermissions}
      onSwitchPort={(port) => runAction(() => applyPortFix(port), `Port ${port} activé.`)}
      onRestoreBackup={() => runAction(restoreEnvBackup, "Configuration restaurée.")}
      onOpenLogs={onOpenLogs}
    />
  </div>
{/if}

<!-- Bandeau principal : état + actions essentielles (symboles SVG pour redémarrer / arrêter) -->
<section class={["hero-banner", heroStatus.cls]}>
  <div>
    <div style="display: flex; align-items: center; gap: 10px; flex-wrap: wrap;">
      <h1 class="hero-banner__title">{heroStatus.title}</h1>
      <span class="badge {badge.cls}">
        <span class="badge__dot"></span>
        {badge.label}
      </span>
    </div>
    <p class="field__hint mono" style="margin-top: 4px;">{snapshot.localUrl}</p>
  </div>

  <div class="actions-row">
    {#if isHealthy}
      <button
        type="button"
        class="btn btn-primary"
        disabled={isBusy}
        onclick={() => openExternalUrl(snapshot.localUrl)}
      >
        <Icon name="external" size={16} />
        <span>Ouvrir Ianseo</span>
      </button>
    {:else}
      <button
        type="button"
        class="btn btn-success"
        disabled={isBusy || dockerUnavailable}
        onclick={() => runAction(startStack, "Ianseo est prêt.")}
      >
        <Icon name="play" size={15} />
        <span>Démarrer</span>
      </button>
    {/if}

    <button
      type="button"
      class="icon-btn"
      disabled={isBusy || isStopped || dockerUnavailable}
      aria-label="Redémarrer Ianseo"
      title="Redémarrer Ianseo"
      onclick={() => runAction(restartStack, "Ianseo a redémarré.")}
    >
      <Icon name="restart" size={17} />
    </button>

    <button
      type="button"
      class="icon-btn icon-btn--danger"
      disabled={isBusy || isStopped || dockerUnavailable}
      aria-label="Arrêter Ianseo"
      title="Arrêter Ianseo"
      onclick={() => runAction(stopStack, "Ianseo est arrêté (compétitions sauvegardées).")}
    >
      <Icon name="stop" size={17} />
    </button>

    <button
      type="button"
      class="icon-btn icon-btn--ghost"
      disabled={isBusy}
      aria-label="Actualiser l’état"
      title="Actualiser"
      onclick={onRefresh}
    >
      <Icon name="refresh" size={17} />
    </button>
  </div>
</section>

<!-- Deux cartes harmonisées de même hauteur : exactement ce dont on a besoin au lancement -->
<div class="grid-2 stack-gap">
  <!-- Carte 1 : Accès tablettes / arbitres -->
  <section class="card card--equal">
    <div>
      <div style="display: flex; align-items: center; justify-content: space-between; gap: 8px; margin-bottom: 12px;">
        <div class="title-row">
          <Icon name="wifi" size={17} />
          <h2 style="font-size: 1.05rem;">Tablettes et arbitres</h2>
          <InfoTip
            text="Permet aux tablettes et smartphones connectés au même Wi-Fi d’ouvrir Ianseo pour saisir les volées. Autorisez le pare-feu sur votre réseau privé si Windows le demande."
          />
        </div>
        <span class={["badge", snapshot.securityWarnings.exposedOnLan ? "badge--healthy" : "badge--stopped"]}>
          <span class="badge__dot"></span>
          {snapshot.securityWarnings.exposedOnLan ? "Wi-Fi actif" : "Local"}
        </span>
      </div>

      {#if !snapshot.securityWarnings.exposedOnLan}
        <p class="field__hint">
          Ianseo n’est ouvert que sur cet ordinateur pour le moment.
        </p>
      {:else if selectedLan}
        <div style="display: flex; align-items: center; gap: 14px;">
          {#if qrSvg}
            <div class="qr-frame" style="padding: 6px;">
              <div aria-label="QR code Wi-Fi Ianseo">{@html qrSvg}</div>
            </div>
          {/if}

          <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 8px;">
            <p class="field__hint" style="font-size: 0.82rem;">
              Scannez ce code ou ouvrez l’adresse ci-dessous sur le même Wi-Fi.
            </p>
            {#if snapshot.lanAddresses.length > 1}
              <select
                aria-label="Réseau local"
                class="input"
                style="padding: 5px 8px; font-size: 0.82rem;"
                bind:value={selectedLanIndex}
              >
                {#each snapshot.lanAddresses as addr, idx}
                  <option value={idx}>{addr.interfaceName} — {addr.ip}</option>
                {/each}
              </select>
            {/if}
            {#if qrSvg}
              <div>
                <button
                  type="button"
                  class="btn btn-secondary btn--sm"
                  onclick={() => (showQrModal = true)}
                >
                  <Icon name="maximize" size={14} />
                  <span>Agrandir le QR</span>
                </button>
              </div>
            {/if}
          </div>
        </div>
      {:else}
        <p class="field__hint">Aucun réseau Wi-Fi détecté pour le moment.</p>
      {/if}
    </div>

    {#if !snapshot.securityWarnings.exposedOnLan}
      <div>
        <button type="button" class="btn btn-secondary btn--sm" onclick={onOpenNetworkSettings}>
          Activer l’accès Wi-Fi
        </button>
      </div>
    {:else if selectedLan}
      <div class="input-row">
        <input
          class="input mono"
          style="padding: 6px 9px; font-size: 0.8rem;"
          readonly
          aria-label="Adresse Wi-Fi Ianseo"
          value={selectedLan.url}
        />
        <button
          type="button"
          class="icon-btn"
          aria-label="Copier l’adresse"
          title={copiedUrl ? "Copié" : "Copier l’adresse"}
          onclick={() => copyLanUrl(selectedLan.url)}
        >
          <Icon name={copiedUrl ? "check" : "copy"} size={16} />
        </button>
      </div>
    {/if}
  </section>

  <!-- Carte 2 : État essentiel & sauvegardes -->
  <section class="card card--equal">
    <div>
      <div style="display: flex; align-items: center; justify-content: space-between; gap: 8px; margin-bottom: 12px;">
        <div class="title-row">
          <Icon name="archive" size={17} />
          <h2 style="font-size: 1.05rem;">Compétitions et état</h2>
          <InfoTip
            align="right"
            text="Résumé rapide de votre installation : état du service, mode de démarrage et nombre de compétitions sauvegardées sur cet ordinateur."
          />
        </div>
        <span class="badge {combinedState.cls}">
          <span class="badge__dot"></span>
          {combinedState.text}
        </span>
      </div>

      <div class="check-list">
        <div class="check-row">
          <span class="field__hint">Compétitions sauvegardées</span>
          <strong class="tabular">{snapshot.workspace?.backupCompetitionCount ?? 0}</strong>
        </div>
        <div class="check-row">
          <span class="field__hint">Mode compétition hors-ligne</span>
          <strong>{snapshot.settings.ianseoAutoUpdate ? "Désactivé" : "Actif"}</strong>
        </div>
      </div>
    </div>

    {#if snapshot.backupDir}
      <div>
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          onclick={() => openLocalFolder(snapshot.backupDir)}
        >
          <Icon name="folder" size={15} />
          <span>Ouvrir le dossier des sauvegardes</span>
        </button>
      </div>
    {/if}
  </section>
</div>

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
        <h2 id="qr-modal-title" style="font-size: 1.2rem;">Accès tablettes (Wi-Fi)</h2>
        <button
          type="button"
          class="icon-btn icon-btn--ghost"
          aria-label="Fermer"
          onclick={() => (showQrModal = false)}
        >
          <Icon name="x" size={18} />
        </button>
      </div>

      <div style="display: flex; justify-content: center;">
        <div class="qr-frame qr-frame--large">
          {@html qrLargeSvg}
        </div>
      </div>

      <p class="mono" style="font-size: 1rem; font-weight: 600; word-break: break-all;">
        {selectedLan.url}
      </p>

      <div class="modal-footer" style="justify-content: center;">
        <button
          type="button"
          class="btn btn-secondary"
          onclick={() => copyLanUrl(selectedLan.url)}
        >
          <Icon name={copiedUrl ? "check" : "copy"} size={15} />
          <span>{copiedUrl ? "Copié" : "Copier l’adresse"}</span>
        </button>
        <button type="button" class="btn btn-primary" onclick={() => (showQrModal = false)}>
          Fermer
        </button>
      </div>
    </div>
  </div>
{/if}
