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

  const isBusy = $derived(busy || snapshot.activeOperation !== null);
  const dbRunning = $derived(snapshot.services.some((s) => s.service === "db" && s.state === "running"));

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
        return { label: "Pas encore exportée", cls: "badge--stopped" };
      default:
        return { label: state, cls: "badge--stopped" };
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

  async function handleRestoreSnapshot(category: string, fileName: string) {
    busy = true;
    error = null;
    notice = null;
    try {
      overview = await restoreCompetitionSnapshot(category, fileName);
      notice = overview.notice ?? "Version restaurée avec succès.";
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
        "Sauvegarde SQL restaurée avec succès (un point de sécurité pre-restore-*.sql a été créé dans backups/).";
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
      <h2 style="font-size: 1.35rem; margin-bottom: 4px;">Sauvegardes et restauration</h2>
      <p class="field__hint">
        Vos compétitions sont automatiquement sauvegardées en fichiers portables
        <span class="mono">.ianseo</span> dans votre dossier local.
      </p>
    </div>

    <div class="actions-row">
      {#if overview}
        <button
          type="button"
          class="btn btn-secondary"
          onclick={() => openLocalFolder(overview!.backupRoot)}
        >
          Ouvrir le dossier backups
        </button>
      {/if}
      <button type="button" class="btn btn-secondary" disabled={isBusy} onclick={refreshOverview}>
        Actualiser
      </button>
    </div>
  </div>

  <div class="subtabs" role="tablist" aria-label="Type de sauvegarde">
    <button
      type="button"
      role="tab"
      aria-selected={subtab === "competitions"}
      class={["subtab", subtab === "competitions" && "subtab--active"]}
      onclick={() => {
        subtab = "competitions";
        error = null;
      }}
    >
      Compétitions (.ianseo) — recommandé
    </button>
    <button
      type="button"
      role="tab"
      aria-selected={subtab === "sql"}
      class={["subtab", subtab === "sql" && "subtab--active"]}
      onclick={() => {
        subtab = "sql";
        error = null;
      }}
    >
      Base de données complète (.sql)
    </button>
  </div>

  {#if notice}
    <div class="alert-success" style="margin-bottom: 16px;">
      <strong>✓</strong> {notice}
    </div>
  {/if}

  {#if error}
    <div style="margin-bottom: 16px;">
      <ErrorCard {error} busy={isBusy} onRetry={refreshOverview} onOpenLogs={onOpenLogs} />
    </div>
  {/if}

  {#if isBusy && progress}
    <div class="progress-box" style="margin-bottom: 16px;">
      <div class="progress-box__top">
        <span>{progress.label}</span>
        <span>{progress.percent} %</span>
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
        <span class="mono">.ianseo</span> ou restaurer une archive : elle sera importée
        automatiquement au prochain démarrage.
      </div>
    {/if}

    <h3 style="margin-bottom: 8px;">Compétitions actives</h3>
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
                <td>{row.sizeDisplay}</td>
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
                <td>{file.modifiedAt}</td>
                <td>{formatSize(file.sizeBytes)}</td>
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

    <!-- History & Archived -->
    <div class="grid-2">
      <section class="subcard">
        <h4 style="margin-bottom: 6px;">Historique horodaté ({overview.history.length})</h4>
        <p class="field__hint" style="margin-bottom: 10px;">
          Copies automatiques créées avant chaque modification ou mise à jour.
        </p>
        {#if overview.history.length === 0}
          <p class="field__hint">Aucun instantané dans l’historique.</p>
        {:else}
          <div class="file-list">
            {#each overview.history.slice(0, 20) as file}
              <div class="file-row">
                <div>
                  <div class="mono" style="font-size: 0.82rem; word-break: break-all;">
                    {file.fileName}
                  </div>
                  <div class="field__hint" style="font-size: 0.78rem;">
                    {file.modifiedAt} · {formatSize(file.sizeBytes)}
                  </div>
                </div>
                <button
                  type="button"
                  class="btn btn-secondary"
                  style="padding: 5px 10px; font-size: 0.82rem;"
                  disabled={isBusy}
                  onclick={() => handleRestoreSnapshot("history", file.fileName)}
                >
                  Restaurer
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </section>

      <section class="subcard">
        <h4 style="margin-bottom: 6px;">Compétitions supprimées ({overview.archived.length})</h4>
        <p class="field__hint" style="margin-bottom: 10px;">
          Archivées automatiquement lors d’une suppression dans Ianseo pour éviter toute perte.
        </p>
        {#if overview.archived.length === 0}
          <p class="field__hint">Aucune compétition archivée.</p>
        {:else}
          <div class="file-list">
            {#each overview.archived.slice(0, 20) as file}
              <div class="file-row">
                <div>
                  <div class="mono" style="font-size: 0.82rem; word-break: break-all;">
                    {file.fileName}
                  </div>
                  <div class="field__hint" style="font-size: 0.78rem;">
                    {file.modifiedAt} · {formatSize(file.sizeBytes)}
                  </div>
                </div>
                <button
                  type="button"
                  class="btn btn-secondary"
                  style="padding: 5px 10px; font-size: 0.82rem;"
                  disabled={isBusy}
                  onclick={() => handleRestoreSnapshot("archived", file.fileName)}
                >
                  Restaurer
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </section>
    </div>
  {:else if overview && subtab === "sql"}
    <div class="alert-info" style="margin-bottom: 16px;">
      Une sauvegarde SQL complète enregistre <strong>l’intégralité de la base MySQL</strong>
      (toutes les compétitions, les réglages globaux d’Ianseo et les tables des modules
      complémentaires). Idéal avant une mise à jour majeure ou pour migrer sur un autre ordinateur.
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
      <section class="rotation-box" style="margin-bottom: 16px; border-color: #f59e0b;">
        <h4 style="margin-bottom: 6px;">Confirmer la restauration de la base complète</h4>
        <p class="field__hint" style="margin-bottom: 10px;">
          Fichier sélectionné : <strong class="mono">{pendingSqlRestorePath}</strong><br />
          La base actuelle sera remplacée par ce fichier. Par sécurité, une copie automatique
          <span class="mono">pre-restore-*.sql</span> de l’état actuel sera enregistrée dans
          <span class="mono">backups/</span> juste avant la restauration.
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
            class="btn btn-link"
            disabled={isBusy}
            onclick={() => (pendingSqlRestorePath = null)}
          >
            Annuler
          </button>
        </div>
      </section>
    {/if}

    {#if overview.sqlBackups.length > 0}
      <h4 style="margin-bottom: 8px;">Sauvegardes SQL présentes dans backups/</h4>
      <div class="file-list">
        {#each overview.sqlBackups as file}
          <div class="file-row">
            <div>
              <div class="mono" style="font-size: 0.85rem;">{file.fileName}</div>
              <div class="field__hint" style="font-size: 0.8rem;">
                {file.modifiedAt} · {formatSize(file.sizeBytes)}
              </div>
            </div>
            <button
              type="button"
              class="btn btn-secondary"
              style="padding: 5px 10px; font-size: 0.82rem;"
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
