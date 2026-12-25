<script lang="ts">
  import { onMount } from "svelte";
  import {
    getBackupOverview,
    importCompetitionFile,
    openLocalFolder,
    pickIanseoFile,
    purgeArchivedBackups,
    restoreCompetitionSnapshot,
    runCompetitionExport,
  } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type BackupOverview,
    type DashboardSnapshot,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    onRefresh: () => Promise<void> | void;
    onOpenLogs: () => void;
    onNotifyDone: (msg: string) => void;
  }

  let { snapshot, onRefresh, onOpenLogs, onNotifyDone }: Props = $props();

  let overview = $state<BackupOverview | null>(null);
  let loading = $state(true);
  let busy = $state(false);
  let error = $state<AppError | null>(null);

  let restoreTab = $state<"history" | "archived">("history");
  let search = $state("");
  let limit = $state(12);
  let pendingRestore = $state<{
    category: "history" | "archived";
    fileName: string;
    label: string;
  } | null>(null);
  let confirmPurge = $state(false);

  const isBusy = $derived(busy || snapshot.activeOperation !== null);

  const currentList = $derived.by(() => {
    const raw = restoreTab === "history" ? (overview?.history ?? []) : (overview?.archived ?? []);
    const q = search.trim().toLowerCase();
    const mapped = raw.map((file) => ({ file, meta: parseSnapshotMeta(file) }));
    if (!q) return mapped;
    return mapped.filter(
      ({ file, meta }) =>
        file.fileName.toLowerCase().includes(q) ||
        meta.code.toLowerCase().includes(q) ||
        meta.dateLabel.toLowerCase().includes(q) ||
        (meta.tag && meta.tag.toLowerCase().includes(q)),
    );
  });

  async function refreshOverview() {
    error = null;
    try {
      overview = await getBackupOverview();
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    refreshOverview();
  });

  function formatSize(bytes: number): string {
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} Mo`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} Ko`;
    return `${bytes} o`;
  }

  function formatSnapshotDate(rawName: string, fallbackModifiedAt: string): string {
    let date: Date | null = null;
    const tsMatch = rawName.match(/(?:_|^)(\d{4})(\d{2})(\d{2})-(\d{2})(\d{2})(\d{2})/);
    if (tsMatch) {
      const [, y, m, d, hh, mm, ss] = tsMatch;
      date = new Date(Date.UTC(+y, +m - 1, +d, +hh, +mm, +ss));
    } else {
      const modMatch = fallbackModifiedAt.match(/^(\d{4})-(\d{2})-(\d{2})\s+(\d{2}):(\d{2})/);
      if (modMatch) {
        const [, y, m, d, hh, mm] = modMatch;
        date = new Date(Date.UTC(+y, +m - 1, +d, +hh, +mm, 0));
      }
    }

    if (!date || Number.isNaN(date.getTime())) {
      return fallbackModifiedAt;
    }

    const sameYear = date.getFullYear() === new Date().getFullYear();
    const dayPart = new Intl.DateTimeFormat("fr-FR", {
      day: "numeric",
      month: "short",
      ...(sameYear ? {} : { year: "numeric" }),
    }).format(date);
    const timePart = new Intl.DateTimeFormat("fr-FR", {
      hour: "2-digit",
      minute: "2-digit",
    }).format(date);
    return `${dayPart} à ${timePart}`;
  }

  function parseSnapshotMeta(file: {
    fileName: string;
    modifiedAt: string;
    category: string;
  }): { code: string; tag: string | null; isManual: boolean; dateLabel: string } {
    const clean = file.fileName.replace(/\.ianseo$/i, "");
    const parts = clean.split("/");
    const base = parts[parts.length - 1];

    const isManual = base.includes("_manual");
    const tag = file.category === "archived" ? null : isManual ? "Manuelle" : "Auto";

    const codeMatch = base.match(/^([^_]+)_(?:deleted_)?\d{8}-\d{6}/);
    const code = codeMatch ? codeMatch[1] : base;
    const dateLabel = formatSnapshotDate(file.fileName, file.modifiedAt);
    return { code, tag, isManual, dateLabel };
  }

  function syncBadge(state: string): { label: string; cls: string } {
    if (state === "in-sync") return { label: "À jour", cls: "badge--healthy" };
    if (state === "db-modified" || state === "db-only") return { label: "À sauvegarder", cls: "badge--busy" };
    if (state === "file-modified" || state === "pending-import") return { label: "À importer", cls: "badge--busy" };
    return { label: state, cls: "badge--stopped" };
  }

  async function handleExport() {
    busy = true;
    error = null;
    try {
      overview = await runCompetitionExport(false);
      onNotifyDone("Compétitions sauvegardées.");
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
      onRefresh();
    }
  }

  async function handleImport() {
    const picked = await pickIanseoFile();
    if (!picked) return;
    busy = true;
    error = null;
    try {
      overview = await importCompetitionFile(picked);
      onNotifyDone("Compétition importée dans Ianseo.");
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
      onRefresh();
    }
  }

  async function executeRestore() {
    if (!pendingRestore) return;
    const { category, fileName } = pendingRestore;
    busy = true;
    error = null;
    try {
      overview = await restoreCompetitionSnapshot(category, fileName);
      pendingRestore = null;
      onNotifyDone(overview.notice ?? "Version restaurée (copie de sécurité conservée).");
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
      onRefresh();
    }
  }

  async function executePurge() {
    busy = true;
    error = null;
    try {
      overview = await purgeArchivedBackups();
      confirmPurge = false;
      onNotifyDone(overview.notice ?? "Anciennes copies supprimées.");
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
      onRefresh();
    }
  }
</script>

<!-- En-tête compact + actions principales -->
<section class="card">
  <div style="display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;">
    <div class="title-row">
      <h1 style="font-size: 1.35rem;">Sauvegardes</h1>
      <InfoTip
        text="Vos compétitions sont enregistrées automatiquement toutes les 5 minutes dans votre dossier local. Pour les sauvegardes complètes de base de données (.sql), rendez-vous dans Avancé."
      />
    </div>

    <div class="actions-row">
      <button
        type="button"
        class="btn btn-primary btn--sm"
        disabled={isBusy || !overview?.containerRunning}
        onclick={handleExport}
      >
        <Icon name="download" size={15} />
        <span>Sauvegarder</span>
      </button>

      <button
        type="button"
        class="btn btn-secondary btn--sm"
        disabled={isBusy}
        onclick={handleImport}
      >
        <Icon name="upload" size={15} />
        <span>Importer</span>
      </button>

      {#if overview}
        <button
          type="button"
          class="icon-btn"
          aria-label="Ouvrir le dossier des sauvegardes"
          title="Ouvrir le dossier"
          onclick={() => openLocalFolder(overview!.backupRoot)}
        >
          <Icon name="folder" size={16} />
        </button>
      {/if}

      <button
        type="button"
        class="icon-btn icon-btn--ghost"
        disabled={isBusy}
        aria-label="Actualiser"
        title="Actualiser"
        onclick={refreshOverview}
      >
        <Icon name="refresh" size={16} />
      </button>
    </div>
  </div>
</section>

{#if error}
  <div class="stack-gap">
    <ErrorCard {error} busy={isBusy} onRetry={refreshOverview} onOpenLogs={onOpenLogs} />
  </div>
{/if}

{#if loading}
  <div class="card stack-gap">
    <p class="field__hint">Chargement…</p>
  </div>
{:else if overview}
  <div class="grid-2 stack-gap">
    <!-- Colonne 1 : Compétitions actives -->
    <section class="card card--equal">
      <div>
        <div class="title-row" style="margin-bottom: 12px;">
          <h2 style="font-size: 1.05rem;">Compétitions actuelles</h2>
          <InfoTip text="Liste des compétitions présentes dans Ianseo et leur état de sauvegarde sur cet ordinateur." />
        </div>

        {#if overview.liveStatus && overview.liveStatus.competitions.length > 0}
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Compétition</th>
                  <th>État</th>
                  <th>Taille</th>
                </tr>
              </thead>
              <tbody>
                {#each overview.liveStatus.competitions as row}
                  <tr>
                    <td class="mono"><strong>{row.code}</strong></td>
                    <td>
                      <span class={["badge", syncBadge(row.state).cls]}>
                        <span class="badge__dot"></span>
                        {syncBadge(row.state).label}
                      </span>
                    </td>
                    <td class="tabular">{row.sizeDisplay}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {:else if overview.competitions.length > 0}
          <div class="file-list">
            {#each overview.competitions as file}
              <div class="file-row">
                <strong class="mono">{file.fileName.replace(/\.ianseo$/i, "")}</strong>
                <span class="field__hint tabular">{formatSize(file.sizeBytes)}</span>
              </div>
            {/each}
          </div>
        {:else}
          <p class="field__hint">Aucune compétition pour le moment.</p>
        {/if}
      </div>

      <!-- Nettoyage RGPD discret en pied de carte -->
      <div style="padding-top: 10px; border-top: 1px solid var(--border); display: flex; align-items: center; justify-content: space-between; gap: 8px;">
        <div class="title-row">
          <span class="field__hint">Fin de saison</span>
          <InfoTip
            text="Supprime les anciennes copies et archives (données d’archers et photos) sans toucher aux compétitions en cours."
          />
        </div>
        <button
          type="button"
          class="btn btn-danger-outline btn--sm"
          disabled={isBusy}
          onclick={() => (confirmPurge = !confirmPurge)}
        >
          <Icon name="trash" size={14} />
          <span>Nettoyer</span>
        </button>
      </div>

      {#if confirmPurge}
        <div class="confirm-drawer confirm-drawer--danger" style="margin: 0;">
          <p style="font-size: 0.85rem; margin-bottom: 8px;">
            Supprimer définitivement l’historique et les archives ? Les compétitions actuelles restent intactes.
          </p>
          <div class="actions-row">
            <button type="button" class="btn btn-danger btn--sm" disabled={isBusy} onclick={executePurge}>
              Confirmer
            </button>
            <button type="button" class="btn btn-secondary btn--sm" disabled={isBusy} onclick={() => (confirmPurge = false)}>
              Annuler
            </button>
          </div>
        </div>
      {/if}
    </section>

    <!-- Colonne 2 : Revenir à une ancienne version -->
    <section class="card card--equal">
      <div>
        <div style="display: flex; align-items: center; justify-content: space-between; gap: 8px; margin-bottom: 10px; flex-wrap: wrap;">
          <div class="title-row">
            <h2 style="font-size: 1.05rem;">Anciennes versions</h2>
            <InfoTip
              align="right"
              text="Permet de revenir en arrière sur une seule compétition sans toucher aux autres. Une copie de sécurité de l’état actuel est toujours enregistrée avant."
            />
          </div>

          <div class="filter-group" role="tablist" aria-label="Source des sauvegardes">
            <button
              type="button"
              role="tab"
              aria-selected={restoreTab === "history"}
              class={["filter-pill", restoreTab === "history" && "filter-pill--active"]}
              onclick={() => {
                restoreTab = "history";
                limit = 12;
              }}
            >
              Historique ({overview.history.length})
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={restoreTab === "archived"}
              class={["filter-pill", restoreTab === "archived" && "filter-pill--active"]}
              onclick={() => {
                restoreTab = "archived";
                limit = 12;
              }}
            >
              Supprimées ({overview.archived.length})
            </button>
          </div>
        </div>

        {#if pendingRestore}
          <div class="confirm-drawer" style="margin-top: 0;">
            <p style="font-size: 0.85rem; margin-bottom: 8px;">
              Restaurer <strong>{pendingRestore.label}</strong> ?
            </p>
            <div class="actions-row">
              <button type="button" class="btn btn-primary btn--sm" disabled={isBusy} onclick={executeRestore}>
                Confirmer
              </button>
              <button type="button" class="btn btn-secondary btn--sm" disabled={isBusy} onclick={() => (pendingRestore = null)}>
                Annuler
              </button>
            </div>
          </div>
        {/if}

        {#if (restoreTab === "history" ? overview.history.length : overview.archived.length) > 5}
          <input
            type="search"
            class="input"
            style="margin-bottom: 8px; padding: 6px 10px; font-size: 0.84rem;"
            aria-label="Rechercher une version"
            placeholder="Filtrer par nom ou date…"
            bind:value={search}
          />
        {/if}

        {#if currentList.length === 0}
          <p class="field__hint">Aucune version disponible.</p>
        {:else}
          <div class="file-list">
            {#each currentList.slice(0, limit) as { file, meta }}
              <div class="file-row" title={file.fileName}>
                <div style="min-width: 0;">
                  <div style="display: flex; align-items: center; gap: 6px; flex-wrap: wrap;">
                    <strong style="font-size: 0.88rem;">{meta.code}</strong>
                    {#if meta.tag}
                      <span
                        class={["badge", meta.isManual ? "badge--healthy" : "badge--stopped"]}
                        style="padding: 1px 7px; font-size: 0.72rem;"
                      >
                        {meta.tag}
                      </span>
                    {/if}
                  </div>
                  <div class="field__hint tabular" style="font-size: 0.78rem; margin-top: 2px;">
                    {meta.dateLabel} — {formatSize(file.sizeBytes)}
                  </div>
                </div>
                <button
                  type="button"
                  class="icon-btn"
                  disabled={isBusy}
                  aria-label={`Restaurer ${meta.code} (${meta.dateLabel})`}
                  title="Restaurer cette version"
                  onclick={() =>
                    (pendingRestore = {
                      category: restoreTab,
                      fileName: file.fileName,
                      label: `${meta.code} du ${meta.dateLabel}`,
                    })}
                >
                  <Icon name="restart" size={15} />
                </button>
              </div>
            {/each}
          </div>

          {#if currentList.length > limit}
            <div style="margin-top: 8px;">
              <button
                type="button"
                class="btn btn-secondary btn--sm"
                onclick={() => (limit += 15)}
              >
                Afficher plus ({currentList.length - limit})
              </button>
            </div>
          {/if}
        {/if}
      </div>
    </section>
  </div>
{/if}
