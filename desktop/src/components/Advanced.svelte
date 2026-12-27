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
    saveEnvSettings,
  } from "../lib/api";
  import {
    MASKED_SECRET,
    normalizeAppError,
    type AppError,
    type BackupOverview,
    type DashboardSnapshot,
    type EnvSettings,
    type StackBackupEntry,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";
  import Logs from "./Logs.svelte";
  import Reset from "./Reset.svelte";
  import { formatSize } from "../lib/format";

  export type AdvancedSection = "server" | "sql" | "logs" | "system" | "reset";

  interface Props {
    snapshot: DashboardSnapshot;
    section?: AdvancedSection;
    onSelectSection: (sec: AdvancedSection) => void;
    onUpdated: (next: DashboardSnapshot) => void;
    onNotifyDone: (msg: string) => void;
  }

  let {
    snapshot,
    section = "server",
    onSelectSection,
    onUpdated,
    onNotifyDone,
  }: Props = $props();

  // Version & serveur
  let targetVersion = $state(untrack(() => snapshot.settings.ianseoVersion));
  let freezeTargetVersion = $state(true);
  let confirmVersionInstall = $state(false);
  let stackBackups = $state<StackBackupEntry[]>([]);
  let pendingRollback = $state<string | null>(null);

  // Base SQL
  let backupOverview = $state<BackupOverview | null>(null);
  let pendingSqlRestorePath = $state<string | null>(null);

  // Paramètres système (ex-Réglages -> Avancé)
  let sysDraft = $state<EnvSettings>(untrack(() => ({ ...snapshot.settings })));
  let lastSnapshotJson = $state(untrack(() => JSON.stringify(snapshot.settings)));

  let busy = $state(false);
  let error = $state<AppError | null>(null);

  const isBusy = $derived(busy || snapshot.activeOperation !== null);
  const dockerUnavailable = $derived(snapshot.lifecycle === "dockerUnavailable");
  const dbRunning = $derived(
    snapshot.services.some((s) => s.service === "db" && s.state === "running"),
  );
  const stackRunning = $derived(snapshot.services.some((s) => s.state === "running"));
  const dbLocked = $derived(snapshot.hasExistingDbVolume);
  const sysDirty = $derived(JSON.stringify(sysDraft) !== JSON.stringify(snapshot.settings));

  $effect(() => {
    const incoming = JSON.stringify(snapshot.settings);
    if (incoming !== lastSnapshotJson) {
      if (!sysDirty) {
        sysDraft = { ...snapshot.settings };
      }
      lastSnapshotJson = incoming;
    }
  });

  const sectionMeta = $derived.by(() => {
    switch (section) {
      case "server":
        return {
          title: "Version & serveur",
          tip: "Installer une version précise d’Ianseo, reconstruire l’environnement serveur ou revenir à une ancienne configuration (.app-backup/).",
        };
      case "sql":
        return {
          title: "Base SQL",
          tip: "Exporter ou restaurer l’intégralité de la base MySQL (toutes les compétitions, réglages globaux et modules). Une copie pre-restore-*.sql est obligatoire avant restauration.",
        };
      case "logs":
        return {
          title: "Journaux",
          tip: "Flux en direct du serveur Ianseo et de la base de données. Les mots de passe sont automatiquement masqués.",
        };
      case "system":
        return {
          title: "Paramètres système",
          tip: "Paramètres techniques du fichier .env (empreinte SHA-256, hôte MySQL, URL interne et compte développeur Ianseo). Les valeurs par défaut conviennent à la quasi-totalité des usages.",
        };
      case "reset":
        return {
          title: "Réinitialisation",
          tip: "Recrée un serveur neuf après sauvegarde préalable obligatoire et double confirmation.",
        };
    }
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

  async function saveSystemParams(applyNow: boolean) {
    busy = true;
    error = null;
    try {
      const next = await saveEnvSettings(sysDraft, applyNow);
      sysDraft = { ...next.settings };
      lastSnapshotJson = JSON.stringify(next.settings);
      onUpdated(next);
      onNotifyDone(
        applyNow && stackRunning
          ? "Paramètres système enregistrés et appliqués."
          : "Paramètres système enregistrés.",
      );
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="card">
  <div
    style="display: flex; justify-content: space-between; align-items: center; gap: 12px; margin-bottom: 14px; flex-wrap: wrap;"
  >
    <div class="title-row">
      <h1 style="font-size: 1.35rem; color: {section === 'reset' ? 'var(--danger-ink)' : 'var(--text)'};">
        {sectionMeta.title}
      </h1>
      <InfoTip text={sectionMeta.tip} />
    </div>

    {#if section === "system" && sysDirty}
      <span class="badge badge--busy">
        <span class="badge__dot"></span>
        Non enregistré
      </span>
    {/if}
  </div>

  {#if error}
    <div style="margin-bottom: 14px;">
      <ErrorCard {error} busy={isBusy} onOpenLogs={() => onSelectSection("logs")} />
    </div>
  {/if}

  {#if section === "server"}
    <!-- Version précise d'Ianseo : barre compacte 1 ligne -->
    <div class="subcard" style="margin-bottom: 12px;">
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
    <div class="subcard" style="margin-bottom: 12px;">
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
    <div style="display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; margin-bottom: 12px;">
      <span class="field__hint">Sauvegarde et restauration complète MySQL (.sql)</span>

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
      <p class="field__hint" style="margin-bottom: 10px; color: var(--warning-ink);">
        Démarrez Ianseo pour exporter ou restaurer un dump SQL.
      </p>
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
  {:else if section === "system"}
    <div class="grid-2">
      <div class="field">
        <label for="sys-ver">Version initiale d’Ianseo (AAAAMMJJ)</label>
        <input id="sys-ver" class="input mono" maxlength="8" bind:value={sysDraft.ianseoVersion} />
      </div>

      <div class="field">
        <label for="sys-sha">Empreinte SHA-256 de l’archive ZIP</label>
        <input
          id="sys-sha"
          class="input mono"
          placeholder="64 caractères hexadécimaux (optionnel)"
          bind:value={sysDraft.ianseoZipSha256}
        />
      </div>
    </div>

    <div class="grid-2">
      <div class="field">
        <label for="sys-dbhost">Hôte MySQL interne</label>
        <input id="sys-dbhost" class="input mono" disabled={dbLocked} bind:value={sysDraft.dbHost} />
      </div>

      <div class="field">
        <label for="sys-url">URL interne de mise à jour Ianseo</label>
        <input id="sys-url" class="input mono" bind:value={sysDraft.ianseoUrl} />
      </div>
    </div>

    <div class="grid-2">
      <div class="field">
        <label for="sys-upd-user">Identifiant développeur (optionnel)</label>
        <input id="sys-upd-user" class="input" bind:value={sysDraft.ianseoUpdateUser} />
      </div>

      <div class="field">
        <label for="sys-upd-pass">Mot de passe développeur (optionnel)</label>
        <div class="input-row">
          <input
            id="sys-upd-pass"
            type="password"
            class="input"
            autocomplete="off"
            placeholder={sysDraft.ianseoUpdatePass === MASKED_SECRET
              ? "•••••••• (enregistré — saisir pour remplacer)"
              : ""}
            value={sysDraft.ianseoUpdatePass === MASKED_SECRET ? "" : sysDraft.ianseoUpdatePass}
            oninput={(e) => {
              const v = e.currentTarget.value;
              sysDraft.ianseoUpdatePass =
                v === "" && snapshot.settings.ianseoUpdatePass === MASKED_SECRET
                  ? MASKED_SECRET
                  : v;
            }}
          />
          {#if sysDraft.ianseoUpdatePass === MASKED_SECRET}
            <button
              type="button"
              class="btn btn-secondary"
              onclick={() => (sysDraft.ianseoUpdatePass = "")}
            >
              Effacer
            </button>
          {/if}
        </div>
      </div>
    </div>

    <div class="field" style="margin-bottom: 8px;">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={sysDraft.ianseoAutoUpdate} />
        <span>Vérifier les mises à jour Ianseo au démarrage</span>
      </label>
    </div>

    <div class="field" style="margin-bottom: 8px;">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={sysDraft.ianseoUpdateForce} />
        <span>Forcer la mise à jour même si la version semble identique</span>
      </label>
    </div>

    <div class="field" style="margin-bottom: 8px;">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={sysDraft.ianseoUiOverlay} />
        <span>Activer la surcouche visuelle Apache pour Ianseo (mode sombre et lisibilité)</span>
      </label>
    </div>

    <div class="field" style="margin-bottom: 0;">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={sysDraft.mysqlSslSkip} />
        <span>Désactiver SSL pour la connexion MySQL interne entre conteneurs</span>
      </label>
    </div>

    <div class="wizard-footer">
      <button
        type="button"
        class="btn btn-secondary btn--sm"
        disabled={!sysDirty || isBusy}
        onclick={() => {
          sysDraft = { ...snapshot.settings };
          error = null;
        }}
      >
        Annuler les modifications
      </button>

      <div class="actions-row">
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          disabled={!sysDirty || isBusy}
          onclick={() => saveSystemParams(false)}
        >
          Enregistrer uniquement
        </button>
        <button
          type="button"
          class="btn btn-primary btn--sm"
          disabled={!sysDirty || isBusy}
          onclick={() => saveSystemParams(true)}
        >
          {stackRunning ? "Enregistrer et appliquer" : "Enregistrer"}
        </button>
      </div>
    </div>
  {:else if section === "reset"}
    <Reset
      {snapshot}
      embedded={true}
      onResetComplete={(next) => {
        onUpdated(next);
        onNotifyDone("Réinitialisation terminée.");
      }}
      onOpenLogs={() => onSelectSection("logs")}
    />
  {/if}
</div>
