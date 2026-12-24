<script lang="ts">
  import { onMount, untrack } from "svelte";
  import {
    exportSqlDump,
    getBackupOverview,
    getStackBackups,
    pickSqlOpenFile,
    pickSqlSavePath,
    rebuildServerStack,
    reinstallIanseoVersion,
    restoreSqlDump,
    rollbackServerStack,
  } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type BackupOverview,
    type DashboardSnapshot,
    type StackBackupEntry,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";
  import Logs from "./Logs.svelte";
  import Reset from "./Reset.svelte";

  export type AdvancedSection = "server" | "sql" | "logs" | "reset";

  interface Props {
    snapshot: DashboardSnapshot;
    initialSection?: AdvancedSection;
    onUpdated: (next: DashboardSnapshot) => void;
    onNotifyDone: (msg: string) => void;
  }

  let { snapshot, initialSection = "server", onUpdated, onNotifyDone }: Props = $props();

  let section = $state<AdvancedSection>("server");
  let targetVersion = $state(untrack(() => snapshot.settings.ianseoVersion));
  let freezeTargetVersion = $state(true);
  let confirmVersionInstall = $state(false);
  let stackBackups = $state<StackBackupEntry[]>([]);
  let pendingRollback = $state<string | null>(null);

  let backupOverview = $state<BackupOverview | null>(null);
  let pendingSqlRestorePath = $state<string | null>(null);

  let busy = $state(false);
  let error = $state<AppError | null>(null);

  const isBusy = $derived(busy || snapshot.activeOperation !== null);
  const dockerUnavailable = $derived(snapshot.lifecycle === "dockerUnavailable");
  const dbRunning = $derived(
    snapshot.services.some((s) => s.service === "db" && s.state === "running"),
  );

  const tabs: { id: AdvancedSection; label: string; danger?: boolean }[] = [
    { id: "server", label: "Version & serveur" },
    { id: "sql", label: "Base SQL" },
    { id: "logs", label: "Journaux" },
    { id: "reset", label: "Réinitialisation", danger: true },
  ];

  $effect(() => {
    section = initialSection;
  });

  async function refreshMeta() {
    try {
      const [bkps, ov] = await Promise.all([
        getStackBackups().catch(() => []),
        getBackupOverview().catch(() => null),
      ]);
      stackBackups = bkps;
      backupOverview = ov;
    } catch {
      // Non-fatal
    }
  }

  onMount(() => {
    refreshMeta();
  });

  function formatSize(bytes: number): string {
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} Mo`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} Ko`;
    return `${bytes} o`;
  }

  function handleTabKeydown(event: KeyboardEvent, idx: number) {
    let nextIdx: number | null = null;
    if (event.key === "ArrowRight") nextIdx = (idx + 1) % tabs.length;
    else if (event.key === "ArrowLeft") nextIdx = (idx - 1 + tabs.length) % tabs.length;
    if (nextIdx !== null) {
      event.preventDefault();
      section = tabs[nextIdx].id;
      error = null;
      document.getElementById(`adv-tab-${tabs[nextIdx].id}`)?.focus();
    }
  }

  async function runServerOp(action: () => Promise<DashboardSnapshot>, doneMsg: string) {
    busy = true;
    error = null;
    try {
      const next = await action();
      onUpdated(next);
      confirmVersionInstall = false;
      pendingRollback = null;
      await refreshMeta();
      onNotifyDone(doneMsg);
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
    try {
      const res = await exportSqlDump(target);
      await refreshMeta();
      onNotifyDone(`Dump SQL enregistré (${formatSize(res.sizeBytes)}).`);
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  async function pickSqlRestore() {
    const picked = await pickSqlOpenFile();
    if (picked) {
      pendingSqlRestorePath = picked;
      error = null;
    }
  }

  async function executeSqlRestore() {
    if (!pendingSqlRestorePath) return;
    busy = true;
    error = null;
    try {
      const next = await restoreSqlDump(pendingSqlRestorePath);
      onUpdated(next);
      pendingSqlRestorePath = null;
      await refreshMeta();
      onNotifyDone("Base SQL restaurée (copie de sécurité pre-restore-*.sql créée).");
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="card">
  <div style="display: flex; justify-content: space-between; align-items: center; gap: 12px; margin-bottom: 12px; flex-wrap: wrap;">
    <div class="title-row">
      <h1 style="font-size: 1.35rem;">Outils avancés</h1>
      <InfoTip text="Fonctions techniques réservées au dépannage : version précise d’Ianseo, reconstruction du serveur Docker, sauvegarde SQL, journaux système et réinitialisation." />
    </div>
  </div>

  <div class="subtabs" role="tablist" aria-label="Sections avancées">
    {#each tabs as tab, idx}
      <button
        id={`adv-tab-${tab.id}`}
        type="button"
        role="tab"
        aria-selected={section === tab.id}
        tabindex={section === tab.id ? 0 : -1}
        class={[
          "subtab",
          section === tab.id && (tab.danger ? "subtab--danger-active" : "subtab--active"),
        ]}
        onclick={() => {
          section = tab.id;
          error = null;
        }}
        onkeydown={(e) => handleTabKeydown(e, idx)}
      >
        {tab.label}
      </button>
    {/each}
  </div>

  {#if error}
    <div style="margin-bottom: 14px;">
      <ErrorCard {error} busy={isBusy} onOpenLogs={() => (section = "logs")} />
    </div>
  {/if}

  {#if section === "server"}
    <!-- Version précise d'Ianseo : barre compacte 1 ligne -->
    <div class="subcard" style="margin-bottom: 14px;">
      <div style="display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap;">
        <div class="title-row">
          <strong style="font-size: 0.94rem;">Version précise d’Ianseo</strong>
          <InfoTip
            text="Remplace les fichiers web d’Ianseo par une version AAAAMMJJ précise (vérifiée en ligne et précédée d’une sauvegarde). Attention : revenir à une version plus ancienne peut nécessiter un dump SQL compatible."
          />
          <span class="field__hint mono">({snapshot.settings.ianseoVersion})</span>
        </div>

        <div class="actions-row">
          <input
            aria-label="Version Ianseo AAAAMMJJ"
            class="input mono"
            style="width: 112px; padding: 5px 8px;"
            maxlength="8"
            placeholder="20250210"
            disabled={isBusy}
            bind:value={targetVersion}
          />
          <label class="checkbox-row" style="font-size: 0.84rem;">
            <input type="checkbox" bind:checked={freezeTargetVersion} disabled={isBusy} />
            <span>Figer</span>
          </label>
          <button
            type="button"
            class="btn btn-secondary btn--sm"
            disabled={isBusy || dockerUnavailable || targetVersion.trim().length !== 8}
            onclick={() => (confirmVersionInstall = !confirmVersionInstall)}
          >
            Installer
          </button>
        </div>
      </div>

      {#if confirmVersionInstall}
        <div class="confirm-drawer" style="margin-bottom: 0;">
          <p style="font-size: 0.85rem; margin-bottom: 8px;">
            Confirmer l’installation d’Ianseo <strong class="mono">{targetVersion.trim()}</strong> ?
          </p>
          <div class="actions-row">
            <button
              type="button"
              class="btn btn-primary btn--sm"
              disabled={isBusy}
              onclick={() =>
                runServerOp(
                  () => reinstallIanseoVersion(targetVersion.trim(), freezeTargetVersion),
                  `Version ${targetVersion.trim()} installée.`,
                )}
            >
              Confirmer
            </button>
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              onclick={() => (confirmVersionInstall = false)}
            >
              Annuler
            </button>
          </div>
        </div>
      {/if}
    </div>

    <!-- Environnement serveur (Docker / PHP / Apache) -->
    <div class="subcard" style="margin-bottom: 14px;">
      <div style="display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap;">
        <div class="title-row">
          <strong style="font-size: 0.94rem;">Environnement serveur (Docker / PHP / Apache)</strong>
          <InfoTip
            text="Reconstruit l’image locale sans toucher à votre base de données ni à vos compétitions. Les anciens fichiers sont sauvegardés dans .app-backup/."
          />
          {#if snapshot.workspace?.stackUpdateAvailable}
            <span class="badge badge--busy">Mise à jour dispo</span>
          {/if}
        </div>

        <div class="actions-row">
          {#if snapshot.workspace?.stackUpdateAvailable}
            <button
              type="button"
              class="btn btn-primary btn--sm"
              disabled={isBusy || dockerUnavailable}
              onclick={() =>
                runServerOp(
                  () => rebuildServerStack(true),
                  "Environnement serveur synchronisé et reconstruit.",
                )}
            >
              Synchroniser et reconstruire
            </button>
          {/if}
          <button
            type="button"
            class="btn btn-secondary btn--sm"
            disabled={isBusy || dockerUnavailable}
            onclick={() =>
              runServerOp(
                () => rebuildServerStack(false),
                "Environnement serveur reconstruit.",
              )}
          >
            Reconstruire
          </button>
        </div>
      </div>
    </div>

    <!-- Retour en arrière .app-backup/ -->
    <div class="subcard">
      <div class="title-row" style="margin-bottom: 8px;">
        <strong style="font-size: 0.94rem;">Retour en arrière serveur (.app-backup/)</strong>
        <InfoTip text="Restaure une ancienne configuration Dockerfile / Compose / Apache sans toucher à .env ni aux compétitions." />
      </div>

      {#if pendingRollback}
        <div class="confirm-drawer" style="margin-top: 0;">
          <p style="font-size: 0.85rem; margin-bottom: 8px;">
            Restaurer <strong class="mono">{pendingRollback}</strong> et reconstruire le serveur ?
          </p>
          <div class="actions-row">
            <button
              type="button"
              class="btn btn-primary btn--sm"
              disabled={isBusy}
              onclick={() =>
                runServerOp(
                  () => rollbackServerStack(pendingRollback!),
                  `Configuration ${pendingRollback} restaurée.`,
                )}
            >
              Confirmer
            </button>
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              onclick={() => (pendingRollback = null)}
            >
              Annuler
            </button>
          </div>
        </div>
      {/if}

      {#if stackBackups.length === 0}
        <p class="field__hint">Aucune sauvegarde serveur disponible.</p>
      {:else}
        <div class="file-list">
          {#each stackBackups as bkp}
            <div class="file-row">
              <div>
                <strong class="mono">{bkp.name}</strong>
                <span class="field__hint tabular" style="margin-left: 6px;">({bkp.fileCount} fichiers)</span>
              </div>
              <button
                type="button"
                class="btn btn-secondary btn--sm"
                disabled={isBusy || dockerUnavailable}
                onclick={() => (pendingRollback = bkp.name)}
              >
                Restaurer
              </button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {:else if section === "sql"}
    <div style="display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; margin-bottom: 14px;">
      <div class="title-row">
        <strong style="font-size: 0.98rem;">Sauvegarde complète MySQL (.sql)</strong>
        <InfoTip
          text="Enregistre l’intégralité de la base MySQL (toutes les compétitions, réglages globaux et modules). Une copie de sécurité pre-restore-*.sql est obligatoire avant toute restauration."
        />
      </div>

      <div class="actions-row">
        <button
          type="button"
          class="btn btn-primary btn--sm"
          disabled={isBusy || !dbRunning}
          onclick={handleExportSql}
        >
          <Icon name="download" size={14} />
          <span>Exporter (.sql)</span>
        </button>
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          disabled={isBusy || !dbRunning}
          onclick={pickSqlRestore}
        >
          <Icon name="upload" size={14} />
          <span>Restaurer (.sql)</span>
        </button>
      </div>
    </div>

    {#if !dbRunning}
      <div class="alert-warning" style="margin-bottom: 12px;">
        Démarrez Ianseo pour exporter ou restaurer un dump SQL.
      </div>
    {/if}

    {#if pendingSqlRestorePath}
      <div class="confirm-drawer">
        <p style="font-size: 0.86rem; margin-bottom: 8px;">
          Restaurer <strong class="mono">{pendingSqlRestorePath}</strong> ? Une copie de sécurité
          est créée avant et les anciens fichiers <span class="mono">.ianseo</span> sont archivés.
        </p>
        <div class="actions-row">
          <button type="button" class="btn btn-primary btn--sm" disabled={isBusy} onclick={executeSqlRestore}>
            Confirmer
          </button>
          <button type="button" class="btn btn-secondary btn--sm" onclick={() => (pendingSqlRestorePath = null)}>
            Annuler
          </button>
        </div>
      </div>
    {/if}

    {#if backupOverview && backupOverview.sqlBackups.length > 0}
      <div class="file-list">
        {#each backupOverview.sqlBackups as file}
          <div class="file-row">
            <div style="min-width: 0;">
              <div class="mono" style="font-size: 0.82rem; word-break: break-all;">{file.fileName}</div>
              <div class="field__hint tabular" style="font-size: 0.76rem;">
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
    {:else}
      <p class="field__hint">Aucun fichier .sql présent dans backups/.</p>
    {/if}
  {:else if section === "logs"}
    <Logs {snapshot} embedded={true} />
  {:else if section === "reset"}
    <Reset
      {snapshot}
      embedded={true}
      onResetComplete={(next) => {
        onUpdated(next);
        onNotifyDone("Réinitialisation terminée.");
      }}
      onOpenLogs={() => (section = "logs")}
    />
  {/if}
</div>
