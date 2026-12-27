<script lang="ts">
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
  import { focusTrap } from "../lib/focusTrap";
  import {
    normalizeAppError,
    type AppError,
    type DashboardSnapshot,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";
  import { pushToast } from "../lib/toasts.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    onRefresh: () => Promise<void>;
    onOpenLogs: () => void;
    onNotifyDone: (msg: string) => void;
  }

  let {
    snapshot,
    onRefresh,
    onOpenLogs,
    onNotifyDone,
  }: Props = $props();

  let localBusy = $state(false);
  let actionError = $state<AppError | null>(null);
  let selectedLanIndex = $state(0);
  let copiedUrl = $state(false);
  let qrDataUrl = $state("");
  let qrLargeDataUrl = $state("");
  let showQrModal = $state(false);

  const isBusy = $derived(localBusy || snapshot.activeOperation !== null);
  const isHealthy = $derived(snapshot.lifecycle === "healthy");
  const isStopped = $derived(snapshot.lifecycle === "stopped");
  const dockerUnavailable = $derived(snapshot.lifecycle === "dockerUnavailable");
  const displayedError = $derived(actionError ?? snapshot.lastError);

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
    if (!url || !snapshot.securityWarnings.exposedOnLan) {
      qrDataUrl = "";
      qrLargeDataUrl = "";
      return;
    }
    let cancelled = false;
    import("qrcode")
      .then((QRCode) =>
        Promise.all([
          QRCode.toDataURL(url, { width: 168, margin: 1 }),
          QRCode.toDataURL(url, { width: 320, margin: 2 }),
        ]),
      )
      .then(([small, large]) => {
        if (!cancelled) {
          qrDataUrl = small;
          qrLargeDataUrl = large;
        }
      })
      .catch(() => {
        if (!cancelled) {
          qrDataUrl = "";
          qrLargeDataUrl = "";
        }
      });
    return () => {
      cancelled = true;
    };
  });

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
    try {
      const outcome = await installDockerAutomatically(approved);
      pushToast({ tone: "info", message: outcome.message, persistent: true });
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
    try {
      const outcome = await fixDockerLinuxPermissions(approved);
      pushToast({ tone: "info", message: outcome.message, persistent: true });
      await onRefresh();
    } catch (e) {
      actionError = normalizeAppError(e);
      await onRefresh();
    } finally {
      localBusy = false;
    }
  }

  async function handleOpenUrl(url: string) {
    try {
      await openExternalUrl(url);
    } catch (e) {
      pushToast({
        tone: "warning",
        title: "Ouverture impossible",
        message: normalizeAppError(e).message,
      });
    }
  }

  async function handleOpenFolder(path: string) {
    try {
      await openLocalFolder(path);
    } catch (e) {
      pushToast({
        tone: "warning",
        title: "Ouverture du dossier impossible",
        message: normalizeAppError(e).message,
      });
    }
  }

  async function copyLanUrl(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      copiedUrl = true;
      setTimeout(() => (copiedUrl = false), 2000);
    } catch {
      pushToast({
        tone: "warning",
        message: "Impossible de copier l’adresse dans le presse-papiers.",
      });
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && showQrModal) {
      showQrModal = false;
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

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

<!-- Bandeau principal : actions essentielles + QR code tablettes/arbitres fusionné -->
<section class={["hero-banner", heroStatus.cls]}>
  <div class="hero-banner__main">
    <h1 class="hero-banner__title">{heroStatus.title}</h1>

    <div class="actions-row">
      {#if isHealthy}
        <button
          type="button"
          class="btn btn-primary"
          disabled={isBusy}
          onclick={() => handleOpenUrl(snapshot.localUrl)}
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
        class="icon-btn"
        disabled={isBusy}
        aria-label="Actualiser l’état"
        title="Actualiser"
        onclick={onRefresh}
      >
        <Icon name="refresh" size={17} />
      </button>
    </div>
  </div>

  {#if snapshot.securityWarnings.exposedOnLan && selectedLan && qrDataUrl}
    <button
      type="button"
      class="qr-frame qr-frame--button"
      aria-label="Agrandir le QR code Wi-Fi pour tablettes et arbitres"
      title={`QR code Wi-Fi (${selectedLan.url}) — cliquer pour agrandir`}
      onclick={() => (showQrModal = true)}
    >
      <img
        src={qrDataUrl}
        alt={`QR code d’accès Wi-Fi vers ${selectedLan.url}`}
        class="qr-frame__img"
        width="84"
        height="84"
      />
      <span class="qr-frame__caption">Wi-Fi · Agrandir</span>
    </button>
  {/if}
</section>

<!-- Carte Compétitions et état -->
<section class="card stack-gap">
  <div class="title-row" style="margin-bottom: 12px;">
    <Icon name="archive" size={17} />
    <h2 style="font-size: 1.05rem;">Compétitions et état</h2>
    <InfoTip
      label="Aide : Compétitions et état"
      text="Résumé rapide de votre installation : mode de démarrage et nombre de compétitions sauvegardées sur cet ordinateur."
    />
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

  {#if snapshot.backupDir}
    <div style="margin-top: 14px;">
      <button
        type="button"
        class="btn btn-secondary btn--sm"
        onclick={() => handleOpenFolder(snapshot.backupDir)}
      >
        <Icon name="folder" size={15} />
        <span>Ouvrir le dossier des sauvegardes</span>
      </button>
    </div>
  {/if}
</section>

{#if showQrModal && selectedLan && qrLargeDataUrl}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="modal-backdrop"
    onclick={(e) => {
      if (e.target === e.currentTarget) showQrModal = false;
    }}
  >
    <div
      class="modal-dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="qr-modal-title"
      style="text-align: center;"
      {@attach focusTrap}
    >
      <div class="modal-header">
        <h2 id="qr-modal-title" style="font-size: 1.2rem;">Accès tablettes (Wi-Fi)</h2>
        <button
          type="button"
          class="icon-btn icon-btn--sm icon-btn--ghost"
          aria-label="Fermer"
          onclick={() => (showQrModal = false)}
        >
          <Icon name="x" size={17} />
        </button>
      </div>

      {#if snapshot.lanAddresses.length > 1}
        <select
          aria-label="Réseau local"
          class="input"
          style="padding: 6px 10px; font-size: 0.85rem;"
          bind:value={selectedLanIndex}
        >
          {#each snapshot.lanAddresses as addr, idx}
            <option value={idx}>{addr.interfaceName} — {addr.ip}</option>
          {/each}
        </select>
      {/if}

      <div style="display: flex; justify-content: center;">
        <div class="qr-frame qr-frame--large">
          <img
            src={qrLargeDataUrl}
            alt={`QR code d’accès Wi-Fi vers ${selectedLan.url}`}
            width="280"
            height="280"
          />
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
