<script lang="ts">
  import { onMount, untrack } from "svelte";
  import {
    checkAppUpdate,
    getStackBackups,
    installAppUpdate,
    onStackProgress,
    openExternalUrl,
    rebuildServerStack,
    reinstallIanseoVersion,
    rollbackServerStack,
    setAutoUpdateEnabled,
    toggleOfflineMode,
    updateIanseoNow,
  } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type AppUpdateInfo,
    type DashboardSnapshot,
    type ProgressEvent,
    type StackBackupEntry,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    onUpdated: (next: DashboardSnapshot) => void;
    onOpenLogs: () => void;
  }

  let { snapshot, onUpdated, onOpenLogs }: Props = $props();

  let forceUpdate = $state(false);
  let targetVersion = $state(untrack(() => snapshot.settings.ianseoVersion));
  let freezeTargetVersion = $state(true);
  let appUpdate = $state<AppUpdateInfo | null>(null);
  let checkingAppUpdate = $state(false);
  let savingAutoUpdatePref = $state(false);
  let stackBackups = $state<StackBackupEntry[]>([]);

  let busy = $state(false);
  let error = $state<AppError | null>(null);
  let successMessage = $state<string | null>(null);
  let progress = $state<ProgressEvent | null>(null);
  let detailLines = $state<string[]>([]);

  const offlineMode = $derived(!snapshot.settings.ianseoAutoUpdate);
  const dockerUnavailable = $derived(snapshot.lifecycle === "dockerUnavailable");
  const isBusy = $derived(busy || snapshot.activeOperation !== null);

  async function refreshStackBackups() {
    try {
      stackBackups = await getStackBackups();
    } catch {
      stackBackups = [];
    }
  }

  async function handleToggleAutoUpdateApp() {
    savingAutoUpdatePref = true;
    error = null;
    try {
      const next = await setAutoUpdateEnabled(!snapshot.autoUpdateApp);
      onUpdated(next);
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      savingAutoUpdatePref = false;
    }
  }

  async function handleCheckAppUpdate() {
    checkingAppUpdate = true;
    error = null;
    try {
      appUpdate = await checkAppUpdate();
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      checkingAppUpdate = false;
    }
  }

  async function handleInstallAppUpdate() {
    busy = true;
    error = null;
    progress = null;
    try {
      await installAppUpdate();
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    let unlisten: (() => void) | undefined;
    refreshStackBackups();
    if (snapshot.settings.ianseoAutoUpdate) {
      handleCheckAppUpdate();
    }
    onStackProgress((ev) => {
      if (
        ev.operation === "update" ||
        ev.operation === "rebuild" ||
        ev.operation === "reinstall-version" ||
        ev.operation === "app-update"
      ) {
        progress = ev;
        if (ev.detailLine) {
          detailLines = [...detailLines.slice(-149), ev.detailLine];
        }
      }
    }).then((fn) => (unlisten = fn));

    return () => {
      unlisten?.();
    };
  });

  async function runOp(
    action: () => Promise<DashboardSnapshot>,
    doneMessage: string,
  ) {
    busy = true;
    error = null;
    successMessage = null;
    progress = null;
    detailLines = [];
    try {
      const next = await action();
      onUpdated(next);
      await refreshStackBackups();
      successMessage = doneMessage;
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if successMessage}
  <div class="alert-success" style="margin-bottom: 16px;">
    <strong>✓</strong> {successMessage}
  </div>
{/if}

{#if error}
  <div style="margin-bottom: 16px;">
    <ErrorCard {error} busy={isBusy} onOpenLogs={onOpenLogs} />
  </div>
{/if}

{#if isBusy && progress}
  <section class="card" style="margin-bottom: 16px;">
    <div class="progress-box">
      <div class="progress-box__top">
        <span>{progress.label}</span>
        <span>{progress.percent} %</span>
      </div>
      <div class="progress-track">
        <div class="progress-fill" style="width: {progress.percent}%;"></div>
      </div>
    </div>

    {#if detailLines.length > 0}
      <details class="tech-details" style="margin-top: 12px;">
        <summary>Voir les détails techniques ({detailLines.length} lignes)</summary>
        <pre>{detailLines.join("\n")}</pre>
      </details>
    {/if}
  </section>
{/if}

<!-- Card 1: Offline mode / Freeze version -->
<section class="card">
  <div
    style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; flex-wrap: wrap;"
  >
    <div style="flex: 1; min-width: 260px;">
      <div style="display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin-bottom: 6px;">
        <h2 style="font-size: 1.2rem;">Mode compétition hors-ligne (figer la version)</h2>
        <span class={["badge", offlineMode ? "badge--busy" : "badge--healthy"]}>
          <span class="badge__dot"></span>
          {offlineMode ? "Mode hors-ligne actif" : "Mise à jour auto au démarrage"}
        </span>
      </div>
      <p class="field__hint">
        {#if offlineMode}
          Ianseo démarre instantanément sans chercher de mise à jour sur Internet. Recommandé le
          jour d’une compétition ou pour conserver exactement la version actuelle.
        {:else}
          À chaque démarrage, Ianseo vérifie automatiquement s’il existe une version plus récente
          sur les serveurs officiels (avec sauvegarde préalable de vos compétitions).
        {/if}
      </p>
    </div>

    <button
      type="button"
      class="btn btn-secondary"
      disabled={isBusy}
      onclick={() =>
        runOp(
          () => toggleOfflineMode(!offlineMode),
          offlineMode
            ? "La mise à jour automatique au démarrage a été réactivée."
            : "Mode hors-ligne activé : la version actuelle d’Ianseo est figée au démarrage.",
        )}
    >
      {offlineMode ? "Réactiver la mise à jour auto" : "Activer le mode hors-ligne"}
    </button>
  </div>
</section>

<!-- Card 2: Official Ianseo update -->
<section class="card stack-gap">
  <h3 style="margin-bottom: 6px;">Mettre à jour Ianseo vers la dernière version officielle</h3>
  <p class="field__hint" style="margin-bottom: 14px;">
    Sauvegarde automatiquement vos compétitions, puis lance le programme de mise à jour officiel
    d’Ianseo. Fonctionne même si le mode hors-ligne est activé (votre réglage hors-ligne sera
    conservé après l’opération).
  </p>

  <div class="field">
    <label class="checkbox-row">
      <input type="checkbox" bind:checked={forceUpdate} disabled={isBusy} />
      <span>Forcer la réinstallation des fichiers officiels même si la version semble déjà à jour</span>
    </label>
  </div>

  <div class="actions-row">
    <button
      type="button"
      class="btn btn-primary"
      disabled={isBusy || dockerUnavailable}
      onclick={() =>
        runOp(
          () => updateIanseoNow(forceUpdate),
          "Mise à jour d’Ianseo terminée. Vos compétitions sont prêtes.",
        )}
    >
      {isBusy ? "Mise à jour en cours…" : "Mettre à jour Ianseo maintenant"}
    </button>
  </div>
</section>

<!-- Card 3: Server environment update (ianseo-docker) -->
<section class="card stack-gap">
  <div style="display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; margin-bottom: 6px;">
    <h3>Mettre à jour l’environnement serveur (PHP, Apache, outils de sauvegarde)</h3>
    {#if snapshot.workspace?.stackUpdateAvailable}
      <span class="badge badge--busy">
        <span class="badge__dot"></span>
        Nouvelle version embarquée disponible
      </span>
    {/if}
  </div>
  <p class="field__hint" style="margin-bottom: 14px;">
    Reconstruit l’image locale de votre serveur (<span class="mono">ianseo-docker</span>) sans
    toucher à votre base de données ni à vos compétitions. Les anciens fichiers de configuration
    serveur sont copiés automatiquement dans <span class="mono">.app-backup/</span> avant toute
    synchronisation.
  </p>

  <div class="actions-row">
    {#if snapshot.workspace?.stackUpdateAvailable}
      <button
        type="button"
        class="btn btn-primary"
        disabled={isBusy || dockerUnavailable}
        onclick={() =>
          runOp(
            () => rebuildServerStack(true),
            "Fichiers serveur synchronisés et environnement reconstruit avec succès.",
          )}
      >
        Synchroniser et reconstruire le serveur
      </button>
    {/if}
    <button
      type="button"
      class="btn btn-secondary"
      disabled={isBusy || dockerUnavailable}
      onclick={() =>
        runOp(
          () => rebuildServerStack(false),
          "Environnement serveur reconstruit et redémarré avec succès.",
        )}
    >
      Reconstruire le serveur maintenant
    </button>
  </div>
</section>

<!-- Card 4: Choose / pin a specific IANSEO_VERSION -->
<section class="card stack-gap">
  <h3 style="margin-bottom: 6px;">Installer une version précise d’Ianseo (avancé)</h3>
  <p class="field__hint" style="margin-bottom: 12px;">
    Par défaut, le numéro de version <span class="mono">IANSEO_VERSION</span> sert uniquement lors
    de la première installation (actuellement : <strong class="mono">{snapshot.settings.ianseoVersion}</strong>).
    Cette action remplace uniquement les fichiers web d’Ianseo tout en conservant votre base de
    données et vos sauvegardes.
  </p>

  <div class="alert-warning" style="margin-bottom: 14px;">
    <strong>Attention :</strong> revenir vers une version d’Ianseo <em>plus ancienne</em> peut être
    incompatible avec le schéma de votre base de données actuelle. Si vous devez revenir en arrière,
    restaurez également une sauvegarde SQL prise avant la mise à jour (onglet <strong>Sauvegardes</strong>).
  </div>

  <div class="grid-2" style="align-items: end;">
    <div class="field" style="margin-bottom: 0;">
      <label for="pin-version">Numéro de version cible (AAAAMMJJ)</label>
      <input
        id="pin-version"
        class="input mono"
        maxlength="8"
        placeholder="20250210"
        disabled={isBusy}
        bind:value={targetVersion}
      />
    </div>

    <div class="field" style="margin-bottom: 0;">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={freezeTargetVersion} disabled={isBusy} />
        <span>Figer cette version (activer le mode hors-ligne)</span>
      </label>
    </div>
  </div>

  <div class="actions-row" style="margin-top: 14px;">
    <button
      type="button"
      class="btn btn-secondary"
      disabled={isBusy || dockerUnavailable || targetVersion.trim().length !== 8}
      onclick={() =>
        runOp(
          () => reinstallIanseoVersion(targetVersion.trim(), freezeTargetVersion),
          `Version ${targetVersion.trim()} installée avec succès.`,
        )}
    >
      Installer la version {targetVersion.trim() || "…"}
    </button>
  </div>
</section>

<!-- Card 5: Desktop app updates & stack rollback -->
<section class="card stack-gap">
  <h3 style="margin-bottom: 6px;">Application de bureau & retour en arrière</h3>
  <p class="field__hint" style="margin-bottom: 12px;">
    La mise à jour de cette application de bureau ne coupe jamais vos compétitions ni vos
    conteneurs en cours.
  </p>

  <div class="field" style="margin-bottom: 12px;">
    <label class="checkbox-row">
      <input
        type="checkbox"
        checked={snapshot.autoUpdateApp}
        disabled={savingAutoUpdatePref || isBusy}
        onchange={handleToggleAutoUpdateApp}
      />
      <span>
        Télécharger et installer automatiquement les mises à jour de l’application au démarrage
        (hors mode compétition figée)
      </span>
    </label>
  </div>

  <div class="actions-row" style="margin-bottom: 12px;">
    <button
      type="button"
      class="btn btn-secondary"
      disabled={checkingAppUpdate || isBusy}
      onclick={handleCheckAppUpdate}
    >
      {checkingAppUpdate ? "Vérification…" : "Vérifier les mises à jour de l’application"}
    </button>

    {#if (appUpdate?.status === "available" || appUpdate?.status === "ready") && appUpdate.availableVersion}
      <button
        type="button"
        class="btn btn-primary"
        disabled={isBusy}
        onclick={handleInstallAppUpdate}
      >
        {appUpdate.status === "ready"
          ? `Redémarrer pour installer v${appUpdate.availableVersion}`
          : `Installer la version ${appUpdate.availableVersion}`}
      </button>
    {/if}

    <button
      type="button"
      class="btn btn-link"
      onclick={() =>
        openExternalUrl(
          appUpdate?.releasesUrl ?? "https://github.com/Imerpg/ianseo-docker/releases",
        )}
    >
      Voir toutes les versions sur GitHub ↗
    </button>
  </div>

  {#if appUpdate}
    <p class="field__hint">
      {#if appUpdate.status === "ready"}
        ✓ Version <strong>{appUpdate.availableVersion}</strong> déjà téléchargée et vérifiée — prête
        à être appliquée sans couper Ianseo.
      {:else if appUpdate.status === "available"}
        Nouvelle version disponible : <strong>{appUpdate.availableVersion}</strong> (actuelle :
        {appUpdate.currentVersion}).
      {:else if appUpdate.status === "upToDate"}
        ✓ Vous disposez déjà de la dernière version ({appUpdate.currentVersion}).
      {:else if appUpdate.status === "offline"}
        Impossible de joindre GitHub pour vérifier les mises à jour (mode hors-ligne).
      {:else}
        Version installée : <strong class="mono">v{appUpdate.currentVersion}</strong>.
      {/if}
    </p>
  {/if}

  {#if stackBackups.length > 0}
    <div style="margin-top: 16px;">
      <h4 style="margin-bottom: 8px;">Retour en arrière des fichiers serveur (.app-backup/)</h4>
      <div class="file-list">
        {#each stackBackups as bkp}
          <div class="file-row">
            <div>
              <strong class="mono">{bkp.name}</strong>
              <span class="field__hint" style="margin-left: 8px;">
                ({bkp.fileCount} fichier(s) sauvegardé(s))
              </span>
            </div>
            <button
              type="button"
              class="btn btn-secondary"
              style="padding: 5px 10px; font-size: 0.82rem;"
              disabled={isBusy || dockerUnavailable}
              onclick={() =>
                runOp(
                  () => rollbackServerStack(bkp.name),
                  `Fichiers serveur restaurés depuis ${bkp.name} et serveur reconstruit.`,
                )}
            >
              Restaurer cette version
            </button>
          </div>
        {/each}
      </div>
    </div>
  {/if}
</section>
