<script lang="ts">
  import { onMount, untrack } from "svelte";
  import {
    applyDownloadedAppUpdate,
    checkAppUpdate,
    installAppUpdate,
    openExternalUrl,
    setAutoUpdateEnabled,
  } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type AppUpdateInfo,
    type DashboardSnapshot,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    appVersion: string;
    initialUpdate: AppUpdateInfo | null;
    onUpdated: (next: DashboardSnapshot) => void;
    onUpdateInfoChanged: (info: AppUpdateInfo) => void;
  }

  let { snapshot, appVersion, initialUpdate, onUpdated, onUpdateInfoChanged }: Props = $props();

  let updateInfo = $state<AppUpdateInfo | null>(untrack(() => initialUpdate));
  let checking = $state(false);
  let installing = $state(false);
  let savingPref = $state(false);
  let error = $state<AppError | null>(null);

  const isBusy = $derived(installing || snapshot.activeOperation !== null);

  async function handleCheck() {
    checking = true;
    error = null;
    try {
      const info = await checkAppUpdate();
      updateInfo = info;
      onUpdateInfoChanged(info);
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      checking = false;
    }
  }

  async function handleInstall() {
    installing = true;
    error = null;
    try {
      if (updateInfo?.status === "ready") {
        await applyDownloadedAppUpdate();
      } else {
        await installAppUpdate();
      }
    } catch (e) {
      error = normalizeAppError(e);
      installing = false;
    }
  }

  async function handleToggleAutoUpdate() {
    savingPref = true;
    error = null;
    try {
      const next = await setAutoUpdateEnabled(!snapshot.autoUpdateApp);
      onUpdated(next);
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      savingPref = false;
    }
  }

  async function handleOpenLink(url: string) {
    try {
      await openExternalUrl(url);
    } catch (e) {
      error = normalizeAppError(e);
    }
  }

  onMount(() => {
    if (!updateInfo && snapshot.autoUpdateApp) {
      handleCheck();
    }
  });
</script>

{#if error}
  <div style="margin-bottom: 14px;">
    <ErrorCard {error} busy={isBusy} onRetry={handleCheck} />
  </div>
{/if}

<!-- Carte 1 : Version et mise à jour de l'application -->
<section class="card">
  <div style="display: flex; justify-content: space-between; align-items: flex-start; gap: 14px; flex-wrap: wrap;">
    <div>
      <div class="title-row">
        <h1 style="font-size: 1.35rem;">Application Ianseo Docker</h1>
        <InfoTip
          label="Aide : Application Ianseo Docker"
          text="Mettre à jour cette application ne coupe jamais Ianseo ni vos compétitions en cours. Chaque mise à jour est vérifiée par signature cryptographique."
        />
      </div>

      <div style="display: flex; align-items: center; gap: 10px; margin-top: 8px; flex-wrap: wrap;">
        <span class="mono tabular" style="font-weight: 600;">
          Version {appVersion || updateInfo?.currentVersion || "…"}
        </span>

        {#if updateInfo?.status === "ready" && updateInfo.availableVersion}
          <span class="badge badge--healthy">
            <span class="badge__dot"></span>
            v{updateInfo.availableVersion} prête à installer
          </span>
        {:else if updateInfo?.status === "available" && updateInfo.availableVersion}
          <span class="badge badge--busy">
            <span class="badge__dot"></span>
            v{updateInfo.availableVersion} disponible
          </span>
        {:else if updateInfo?.status === "upToDate"}
          <span class="status-dot-item status-dot-item--muted">
            <span class="status-dot status-dot--healthy"></span>
            <span>À jour</span>
          </span>
        {:else if updateInfo?.status === "offline"}
          <span class="status-dot-item status-dot-item--muted">
            <span class="status-dot status-dot--stopped"></span>
            <span>Hors-ligne</span>
          </span>
        {/if}
      </div>
    </div>

    <div class="actions-row">
      <button
        type="button"
        class="btn btn-secondary btn--sm"
        disabled={checking || isBusy}
        onclick={handleCheck}
      >
        <Icon name="refresh" size={15} />
        <span>{checking ? "Vérification…" : "Vérifier"}</span>
      </button>

      {#if (updateInfo?.status === "available" || updateInfo?.status === "ready") && updateInfo.availableVersion}
        <button
          type="button"
          class="btn btn-primary btn--sm"
          disabled={isBusy}
          onclick={handleInstall}
        >
          <Icon name="download" size={15} />
          <span>
            {installing
              ? "Installation…"
              : updateInfo.status === "ready"
                ? `Redémarrer (v${updateInfo.availableVersion})`
                : `Installer v${updateInfo.availableVersion}`}
          </span>
        </button>
      {/if}
    </div>
  </div>

  {#if updateInfo?.notes}
    <div class="subcard" style="margin-top: 14px;">
      <strong style="font-size: 0.85rem;">Notes de version</strong>
      <p class="field__hint" style="margin-top: 4px; white-space: pre-wrap;">{updateInfo.notes}</p>
    </div>
  {/if}
</section>

<!-- Carte 2 : Téléchargement automatique en arrière-plan -->
<section class="card stack-gap">
  <div class="switch-row">
    <div class="title-row">
      <h2 style="font-size: 1.05rem;">Téléchargement automatique en arrière-plan</h2>
      <InfoTip
        label="Aide : Téléchargement automatique"
        text="Télécharge les nouvelles versions de l’application dès qu’une connexion Internet est disponible. Le redémarrage attend toujours votre clic."
      />
    </div>

    <button
      type="button"
      role="switch"
      aria-checked={snapshot.autoUpdateApp}
      aria-label="Téléchargement automatique des mises à jour de l’application"
      class={["switch", snapshot.autoUpdateApp && "switch--on"]}
      disabled={savingPref || isBusy}
      onclick={handleToggleAutoUpdate}
    >
      <span class="switch__thumb"></span>
    </button>
  </div>
</section>

<!-- Carte 3 : Licence libre & code source -->
<section class="card stack-gap">
  <div style="display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;">
    <div>
      <div class="title-row">
        <h2 style="font-size: 1.05rem;">Licence libre (GNU GPL v3.0)</h2>
        <InfoTip
          label="Aide : Licence libre"
          text="Logiciel libre sans aucune télémétrie. Toutes vos compétitions, noms d’archers et photos restent strictement sur cet ordinateur. Le code source correspondant est disponible publiquement sur GitHub."
        />
      </div>
      <p class="field__hint" style="margin-top: 4px;">
        Projet indépendant pour Ianseo — aucune donnée transmise vers l’extérieur.
      </p>
    </div>

    <div class="actions-row">
      <button
        type="button"
        class="btn btn-secondary btn--sm"
        onclick={() =>
          handleOpenLink(
            updateInfo?.releasesUrl ?? "https://github.com/Imerpg/ianseo-docker/releases",
          )}
      >
        <Icon name="external" size={14} />
        <span>Versions sur GitHub</span>
      </button>
      <button
        type="button"
        class="btn-link"
        onclick={() => handleOpenLink("https://github.com/Imerpg/ianseo-docker")}
      >
        Code source
      </button>
    </div>
  </div>
</section>
