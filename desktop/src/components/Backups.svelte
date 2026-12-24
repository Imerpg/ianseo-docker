<script lang="ts">
  import { onMount } from "svelte";
  import {
    exportSqlDump,
    getBackupOverview,
    importCompetitionFile,
    onStackProgress,
    openLocalFolder,
    pickIanseoFile,
    pickSqlOpenFile,
    pickSqlSavePath,
    purgeArchivedBackups,
    restoreCompetitionSnapshot,
    restoreSqlDump,
    runCompetitionExport,
  } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type BackupOverview,
    type DashboardSnapshot,
    type ProgressEvent,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    onSnapshotUpdated: (next: DashboardSnapshot) => void;
    onOpenLogs: () => void;
  }

  let { snapshot, onSnapshotUpdated, onOpenLogs }: Props = $props();

  let subtab = $state<"competitions" | "sql">("competitions");
  let overview = $state<BackupOverview | null>(null);
  let loading = $state(true);
  let busy = $state(false);
  let error = $state<AppError | null>(null);
  let notice = $state<string | null>(null);
  let progress = $state<ProgressEvent | null>(null);

  let pendingSqlRestorePath = $state<string | null>(null);
  let pendingSnapshotRestore = $state<{ category: "history" | "archived"; fileName: string } | null>(
    null,
  );
  let confirmPurgeArchives = $state(false);

  let historySearch = $state("");
  let historyLimit = $state(20);
  let archivedLimit = $state(20);

  const isBusy = $derived(busy || snapshot.activeOperation !== null);
  const dbRunning = $derived(
    snapshot.services.some((s) => s.service === "db" && s.state === "running"),
  );

  const filteredHistory = $derived.by(() => {
    const all = overview?.history ?? [];
    const q = historySearch.trim().toLowerCase();
    if (!q) return all;
    return all.filter((f) => f.fileName.toLowerCase().includes(q));
  });

  const filteredArchived = $derived.by(() => {
    const all = overview?.archived ?? [];
    const q = historySearch.trim().toLowerCase();
    if (!q) return all;
    return all.filter((f) => f.fileName.toLowerCase().includes(q));
  });

  async function refreshOverview() {
    error = null;
    try {
      overview = await getBackupOverview();
      if (overview.notice) {
        notice = overview.notice;
      }
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    let unlisten: (() => void) | undefined;
    refreshOverview();
    onStackProgress((ev) => {
      if (ev.operation === "restore-sql") {
        progress = ev;
      }
    }).then((fn) => (unlisten = fn));

    return () => {
      unlisten?.();
    };
  });

  function formatSize(bytes: number): string {
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} Mo`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} Ko`;
    return `${bytes} o`;
  }

  function syncStateBadge(state: string): { label: string; cls: string } {
    switch (state) {
      case "in-sync":
        return { label: "À jour", cls: "badge--healthy" };
      case "db-modified":
        return { label: "Modifiée dans Ianseo", cls: "badge--busy" };
      case "file-modified":
        return { label: "Fichier modifié sur disque", cls: "badge--busy" };
      case "pending-import":
        return { label: "En attente d’import", cls: "badge--busy" };
      case "db-only":
        return { label: "Pas encore sauvegardée", cls: "badge--stopped" };
      default:
        return { label: state, cls: "badge--stopped" };
    }
  }

  function handleSubtabKeydown(event: KeyboardEvent) {
    if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      event.preventDefault();
      subtab = subtab === "competitions" ? "sql" : "competitions";
      error = null;
      const targetId = subtab === "competitions" ? "subtab-comp" : "subtab-sql";
      document.getElementById(targetId)?.focus();
    }
  }

  async function handleExport(force: boolean) {
    busy = true;
    error = null;
    notice = null;
    try {
      overview = await runCompetitionExport(force);
      notice = overview.notice ?? "Sauvegarde effectuée.";
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  async function handleImportFile() {
    const picked = await pickIanseoFile();
    if (!picked) return;
    busy = true;
    error = null;
    notice = null;
    try {
      overview = await importCompetitionFile(picked);
      notice = overview.notice ?? "Fichier .ianseo importé.";
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  async function confirmAndRestoreSnapshot() {
    if (!pendingSnapshotRestore) return;
    const { category, fileName } = pendingSnapshotRestore;
    busy = true;
    error = null;
    notice = null;
    try {
      overview = await restoreCompetitionSnapshot(category, fileName);
      pendingSnapshotRestore = null;
      notice = overview.notice ?? "Version restaurée avec succès.";
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  async function handlePurgeArchives() {
    busy = true;
    error = null;
    notice = null;
    try {
      overview = await purgeArchivedBackups();
      confirmPurgeArchives = false;
      notice = overview.notice ?? "Nettoyage des archives terminé.";
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  async function handleExportSql() {
    const stamp = new Date().toISOString().slice(0, 16).replace(/[:T]/g, "-");
    const target = await pickSqlSavePath(`sauvegarde-ianseo-${stamp}.sql`);
    if (!target) return;
    busy = true;
    error = null;
    notice = null;
    try {
      const res = await exportSqlDump(target);
      notice = `Sauvegarde SQL complète enregistrée dans ${res.path} (${formatSize(res.sizeBytes)}).`;
      await refreshOverview();
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  async function pickAndConfirmSqlRestore() {
    const picked = await pickSqlOpenFile();
    if (picked) {
      pendingSqlRestorePath = picked;
      error = null;
      notice = null;
    }
  }

  async function executeSqlRestore() {
    if (!pendingSqlRestorePath) return;
    busy = true;
    error = null;
    notice = null;
    progress = null;
    try {
      const next = await restoreSqlDump(pendingSqlRestorePath);
      onSnapshotUpdated(next);
      pendingSqlRestorePath = null;
      notice =
        "Sauvegarde SQL restaurée avec succès (copie de sécurité pre-restore-*.sql créée dans backups/ et anciens fichiers .ianseo archivés).";
      await refreshOverview();
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
      progress = null;
    }
  }
</script>

<div class="card">
  <div
    style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; flex-wrap: wrap; margin-bottom: 16px;"
  >
    <div>
      <h1 style="font-size: 1.45rem; margin-bottom: 4px;">Sauvegardes et restauration</h1>
      <p class="field__hint">
        Vos compétitions sont enregistrées en fichiers portables <span class="mono">.ianseo</span>
        dans votre dossier local.
      </p>
    </div>

    <div class="actions-row">
      {#if overview}
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          onclick={() => openLocalFolder(overview!.backupRoot)}
        >
          Ouvrir le dossier backups
        </button>
      {/if}
      <button
        type="button"
        class="btn btn-secondary btn--sm"
        disabled={isBusy}
        onclick={refreshOverview}
      >
        Actualiser
      </button>
    </div>
  </div>

  <div class="subtabs" role="tablist" aria-label="Type de sauvegarde">
    <button
      id="subtab-comp"
      type="button"
      role="tab"
      aria-selected={subtab === "competitions"}
      tabindex={subtab === "competitions" ? 0 : -1}
      class={["subtab", subtab === "competitions" && "subtab--active"]}
      onclick={() => {
        subtab = "competitions";
        error = null;
      }}
      onkeydown={handleSubtabKeydown}
    >
      Compétitions (.ianseo) — recommandé
    </button>
    <button
      id="subtab-sql"
      type="button"
      role="tab"
      aria-selected={subtab === "sql"}
      tabindex={subtab === "sql" ? 0 : -1}
      class={["subtab", subtab === "sql" && "subtab--active"]}
      onclick={() => {
        subtab = "sql";
        error = null;
      }}
      onkeydown={handleSubtabKeydown}
    >
      Base de données complète (.sql)
    </button>
  </div>

  {#if notice}
    <div class="alert-success" style="margin-bottom: 16px;" role="status">
      {notice}
    </div>
  {/if}

  {#if error}
    <div style="margin-bottom: 16px;">
      <ErrorCard {error} busy={isBusy} onRetry={refreshOverview} onOpenLogs={onOpenLogs} />
    </div>
  {/if}

  {#if isBusy && progress}
    <div class="progress-box" style="margin-bottom: 16px;" role="status" aria-live="polite">
      <div class="progress-box__top">
        <span>{progress.label}</span>
        <span class="mono tabular">{progress.percent} %</span>
      </div>
      <div class="progress-track">
        <div class="progress-fill" style="width: {progress.percent}%;"></div>
      </div>
    </div>
  {/if}

  {#if loading}
    <p class="field__hint">Chargement des sauvegardes…</p>
  {:else if overview && subtab === "competitions"}
    <div class="actions-row" style="margin-bottom: 16px;">
      <button
        type="button"
        class="btn btn-primary"
        disabled={isBusy || !overview.containerRunning}
        onclick={() => handleExport(false)}
      >
        Sauvegarder maintenant
      </button>
      <button
        type="button"
        class="btn btn-secondary"
        disabled={isBusy || !overview.containerRunning}
        onclick={() => handleExport(true)}
      >
        Forcer la ré-exportation
      </button>
      <button
        type="button"
        class="btn btn-secondary"
        disabled={isBusy}
        onclick={handleImportFile}
      >
        Importer un fichier .ianseo…
      </button>
    </div>

    {#if !overview.containerRunning}
      <div class="alert-info" style="margin-bottom: 16px;">
        Le serveur Ianseo est actuellement arrêté. Vous pouvez tout de même déposer un fichier
        <span class="mono">.ianseo</span> ou restaurer une archive : elle sera importée au prochain
        démarrage.
      </div>
    {/if}

    {#if pendingSnapshotRestore}
      <div class="confirm-drawer" role="region" aria-label="Confirmation de restauration">
        <h3 style="margin-bottom: 6px;">Confirmer la restauration de cette version</h3>
        <p style="margin-bottom: 10px;">
          Fichier sélectionné : <strong class="mono">{pendingSnapshotRestore.fileName}</strong>
        </p>
        <p class="field__hint" style="margin-bottom: 12px;">
          Seule cette compétition sera restaurée dans Ianseo (les autres compétitions actives ne
          seront pas touchées). Avant le remplacement, une copie de sécurité de l’état actuel est
          enregistrée dans l’historique.
        </p>
        <div class="actions-row">
          <button
            type="button"
            class="btn btn-primary btn--sm"
            disabled={isBusy}
            onclick={confirmAndRestoreSnapshot}
          >
            {isBusy ? "Restauration…" : "Confirmer la restauration"}
          </button>
          <button
            type="button"
            class="btn btn-secondary btn--sm"
            disabled={isBusy}
            onclick={() => (pendingSnapshotRestore = null)}
          >
            Annuler
          </button>
        </div>
      </div>
    {/if}

    <h2 style="font-size: 1.15rem; margin-bottom: 8px;">Compétitions actives</h2>
    {#if overview.liveStatus && overview.liveStatus.competitions.length > 0}
      <div class="table-wrap" style="margin-bottom: 20px;">
        <table class="data-table">
          <thead>
            <tr>
              <th>Code compétition</th>
              <th>Synchronisation</th>
              <th>Fichier</th>
              <th>Taille</th>
            </tr>
          </thead>
          <tbody>
            {#each overview.liveStatus.competitions as row}
              <tr>
                <td class="mono"><strong>{row.code}</strong></td>
                <td>
                  <span class={["badge", syncStateBadge(row.state).cls]}>
                    <span class="badge__dot"></span>
                    {syncStateBadge(row.state).label}
                  </span>
                </td>
                <td class="mono">{row.fileName}</td>
                <td class="tabular">{row.sizeDisplay}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else if overview.competitions.length > 0}
      <div class="table-wrap" style="margin-bottom: 20px;">
        <table class="data-table">
          <thead>
            <tr>
              <th>Fichier (.ianseo)</th>
              <th>Modifié le</th>
              <th>Taille</th>
            </tr>
          </thead>
          <tbody>
            {#each overview.competitions as file}
              <tr>
                <td class="mono"><strong>{file.fileName}</strong></td>
                <td class="tabular">{file.modifiedAt}</td>
                <td class="tabular">{formatSize(file.sizeBytes)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else}
      <p class="field__hint" style="margin-bottom: 20px;">
        Aucune compétition sauvegardée pour le moment. Créez une compétition dans Ianseo ou importez
        un fichier <span class="mono">.ianseo</span>.
      </p>
    {/if}

    <!-- Recherche dans l'historique et les archives -->
    {#if overview.history.length > 0 || overview.archived.length > 0}
      <div class="field" style="max-width: 380px; margin-bottom: 14px;">
        <label for="backup-search">Filtrer l’historique et les archives</label>
        <input
          id="backup-search"
          type="search"
          class="input"
          placeholder="Code compétition ou date…"
          bind:value={historySearch}
        />
      </div>
    {/if}

    <div class="grid-2">
      <section class="subcard">
        <h3 style="font-size: 1.05rem; margin-bottom: 6px;" class="tabular">
          Historique horodaté ({filteredHistory.length})
        </h3>
        <p class="field__hint" style="margin-bottom: 10px;">
          Copies automatiques créées avant chaque modification ou mise à jour.
        </p>
        {#if filteredHistory.length === 0}
          <p class="field__hint">Aucun instantané correspondant dans l’historique.</p>
        {:else}
          <div class="file-list">
            {#each filteredHistory.slice(0, historyLimit) as file}
              <div class="file-row">
                <div style="min-width: 0;">
                  <div class="mono" style="font-size: 0.82rem; word-break: break-all;">
                    {file.fileName}
                  </div>
                  <div class="field__hint tabular" style="font-size: 0.78rem;">
                    {file.modifiedAt} — {formatSize(file.sizeBytes)}
                  </div>
                </div>
                <button
                  type="button"
                  class="btn btn-secondary btn--sm"
                  disabled={isBusy}
                  onclick={() =>
                    (pendingSnapshotRestore = { category: "history", fileName: file.fileName })}
                >
                  Restaurer
                </button>
              </div>
            {/each}
          </div>
          {#if filteredHistory.length > historyLimit}
            <div style="margin-top: 10px;">
              <button
                type="button"
                class="btn btn-secondary btn--sm"
                onclick={() => (historyLimit += 20)}
              >
                Afficher plus ({filteredHistory.length - historyLimit} restant(s))
              </button>
            </div>
          {/if}
        {/if}
      </section>

      <section class="subcard">
        <h3 style="font-size: 1.05rem; margin-bottom: 6px;" class="tabular">
          Archives et compétitions supprimées ({filteredArchived.length})
        </h3>
        <p class="field__hint" style="margin-bottom: 10px;">
          Compétitions archivées après suppression, réinitialisation ou restauration SQL.
        </p>
        {#if filteredArchived.length === 0}
          <p class="field__hint">Aucune archive trouvée.</p>
        {:else}
          <div class="file-list">
            {#each filteredArchived.slice(0, archivedLimit) as file}
              <div class="file-row">
                <div style="min-width: 0;">
                  <div class="mono" style="font-size: 0.82rem; word-break: break-all;">
                    {file.fileName}
                  </div>
                  <div class="field__hint tabular" style="font-size: 0.78rem;">
                    {file.modifiedAt} — {formatSize(file.sizeBytes)}
                  </div>
                </div>
                <button
                  type="button"
                  class="btn btn-secondary btn--sm"
                  disabled={isBusy}
                  onclick={() =>
                    (pendingSnapshotRestore = { category: "archived", fileName: file.fileName })}
                >
                  Restaurer
                </button>
              </div>
            {/each}
          </div>
          {#if filteredArchived.length > archivedLimit}
            <div style="margin-top: 10px;">
              <button
                type="button"
                class="btn btn-secondary btn--sm"
                onclick={() => (archivedLimit += 20)}
              >
                Afficher plus ({filteredArchived.length - archivedLimit} restant(s))
              </button>
            </div>
          {/if}
        {/if}
      </section>
    </div>

    <!-- Nettoyage RGPD fin de saison -->
    <section class="subcard stack-gap">
      <div style="display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;">
        <div style="flex: 1; min-width: 240px;">
          <h3 style="font-size: 1.02rem; margin-bottom: 4px;">
            Nettoyage de fin de saison (confidentialité / RGPD)
          </h3>
          <p class="field__hint">
            Les sauvegardes peuvent contenir des données personnelles d’archers (dont des mineurs et
            leurs photos). Cette action supprime les anciens instantanés, les archives et les dumps
            automatiques <span class="mono">pre-reset / pre-restore</span> sans toucher à vos
            compétitions actives.
          </p>
        </div>
        <button
          type="button"
          class="btn btn-danger-outline btn--sm"
          disabled={isBusy}
          onclick={() => (confirmPurgeArchives = !confirmPurgeArchives)}
        >
          Nettoyer les archives
        </button>
      </div>

      {#if confirmPurgeArchives}
        <div class="confirm-drawer confirm-drawer--danger" style="margin-bottom: 0;">
          <p style="margin-bottom: 10px;">
            <strong>Confirmer la suppression définitive des archives ?</strong> Les fichiers dans
            <span class="mono">backups/history/</span>, <span class="mono">backups/archived/</span>
            et les dumps automatiques <span class="mono">pre-reset-*.sql</span> /
            <span class="mono">pre-restore-*.sql</span> seront effacés définitivement. Vos
            compétitions actives restent intactes.
          </p>
          <div class="actions-row">
            <button
              type="button"
              class="btn btn-danger btn--sm"
              disabled={isBusy}
              onclick={handlePurgeArchives}
            >
              {isBusy ? "Suppression…" : "Supprimer les archives"}
            </button>
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              disabled={isBusy}
              onclick={() => (confirmPurgeArchives = false)}
            >
              Annuler
            </button>
          </div>
        </div>
      {/if}
    </section>
  {:else if overview && subtab === "sql"}
    <div class="alert-info" style="margin-bottom: 16px;">
      Une sauvegarde SQL complète enregistre <strong>l’intégralité de la base MySQL</strong>
      (toutes les compétitions, réglages globaux et modules). Idéal avant une mise à jour majeure ou
      pour migrer sur un autre ordinateur.
    </div>

    {#if !dbRunning}
      <div class="alert-warning" style="margin-bottom: 16px;">
        Démarrez Ianseo depuis le tableau de bord pour créer ou restaurer une sauvegarde SQL
        complète.
      </div>
    {/if}

    <div class="actions-row" style="margin-bottom: 16px;">
      <button
        type="button"
        class="btn btn-primary"
        disabled={isBusy || !dbRunning}
        onclick={handleExportSql}
      >
        Créer une sauvegarde complète (.sql)…
      </button>
      <button
        type="button"
        class="btn btn-secondary"
        disabled={isBusy || !dbRunning}
        onclick={pickAndConfirmSqlRestore}
      >
        Restaurer une sauvegarde (.sql)…
      </button>
    </div>

    {#if pendingSqlRestorePath}
      <section class="confirm-drawer">
        <h3 style="margin-bottom: 6px;">Confirmer la restauration de la base complète</h3>
        <p class="field__hint" style="margin-bottom: 10px;">
          Fichier sélectionné : <strong class="mono">{pendingSqlRestorePath}</strong><br />
          La base actuelle sera remplacée par ce fichier. Une copie de sécurité obligatoire
          <span class="mono">pre-restore-*.sql</span> est créée juste avant (si elle échoue, la
          restauration est annulée), et les anciens fichiers <span class="mono">.ianseo</span>
          actifs sont archivés dans <span class="mono">backups/archived/pre-sql-restore_…/</span>.
        </p>
        <div class="actions-row">
          <button
            type="button"
            class="btn btn-primary"
            disabled={isBusy}
            onclick={executeSqlRestore}
          >
            {isBusy ? "Restauration en cours…" : "Confirmer et restaurer"}
          </button>
          <button
            type="button"
            class="btn btn-secondary"
            disabled={isBusy}
            onclick={() => (pendingSqlRestorePath = null)}
          >
            Annuler
          </button>
        </div>
      </section>
    {/if}

    {#if overview.sqlBackups.length > 0}
      <h3 style="font-size: 1.05rem; margin-bottom: 8px;">Sauvegardes SQL présentes dans backups/</h3>
      <div class="file-list">
        {#each overview.sqlBackups as file}
          <div class="file-row">
            <div style="min-width: 0;">
              <div class="mono" style="font-size: 0.85rem; word-break: break-all;">{file.fileName}</div>
              <div class="field__hint tabular" style="font-size: 0.8rem;">
                {file.modifiedAt} — {formatSize(file.sizeBytes)}
              </div>
            </div>
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              disabled={isBusy || !dbRunning}
              onclick={() => (pendingSqlRestorePath = file.fullPath)}
            >
              Restaurer
            </button>
          </div>
        {/each}
      </div>
    {/if}
  {/if}
</div>
