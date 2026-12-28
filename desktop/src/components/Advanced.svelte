<script lang="ts">
  import { onMount, untrack } from "svelte";
  import {
    exportSqlDump,
    getBackupOverview,
    getStackBackups,
    openLocalFolder,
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
  import Uninstall from "./Uninstall.svelte";
  import { formatSize } from "../lib/format";
  import { pushToast } from "../lib/toasts.svelte";

  export type AdvancedSection = "server" | "sql" | "logs" | "system" | "reset" | "uninstall";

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

  // Paramètres système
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
  const versionFormatValid = $derived(/^\d{8}$/.test(targetVersion.trim()));

  $effect(() => {
    const incoming = JSON.stringify(snapshot.settings);
    if (incoming !== lastSnapshotJson) {
      if (!sysDirty) {
        sysDraft = { ...snapshot.settings };
      }
      lastSnapshotJson = incoming;
    }
  });

  function sqlFileTag(fileName: string): { label: string; cls: string } {
    if (fileName.startsWith("pre-restore")) {
      return { label: "Avant restauration", cls: "snapshot-tag--info" };
    }
    if (fileName.startsWith("pre-reset")) {
      return { label: "Avant réinit.", cls: "snapshot-tag--info" };
    }
    return { label: "Dump SQL", cls: "snapshot-tag--muted" };
  }

  function fileBaseName(path: string): string {
    const parts = path.split(/[\\/]/);
    return parts[parts.length - 1] || path;
  }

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

<!-- ======================================================================
     SECTION 1 : VERSION & SERVEUR
     ====================================================================== -->
{#if section === "server"}
  <section class="card">
    <div class="page-head">
      <div class="title-row">
        <h1 style="font-size: 1.35rem;">Version & serveur</h1>
        <InfoTip
          label="Aide : Version & serveur"
          text="Installer une version précise d’Ianseo, reconstruire l’environnement serveur ou revenir à une ancienne configuration (.app-backup/)."
        />
      </div>

      <div class="page-head__meta">
        <span class="cred-value tabular">Ianseo {snapshot.settings.ianseoVersion}</span>
        {#if snapshot.workspace?.stackUpdateAvailable}
          <span class="badge badge--busy">
            <span class="badge__dot"></span>
            Mise à jour serveur dispo
          </span>
        {/if}
      </div>
    </div>
  </section>

  {#if error}
    <div class="stack-gap">
      <ErrorCard {error} busy={isBusy} onOpenLogs={() => onSelectSection("logs")} />
    </div>
  {/if}

  <!-- Carte 1 : Installer une version précise d'Ianseo -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="download" size={17} />
        <h2 style="font-size: 1.05rem;">Version précise d’Ianseo</h2>
        <InfoTip
          label="Aide : Version précise d’Ianseo"
          text="Remplace les fichiers web d’Ianseo par une version AAAAMMJJ précise (vérifiée en ligne et précédée d’une sauvegarde). Attention : revenir à une version plus ancienne peut nécessiter un dump SQL compatible."
        />
      </div>
    </div>

    <div class="pref-list">
      <div class="pref-row">
        <div class="pref-row__info">
          <label for="adv-target-ver" class="pref-row__title">Version cible (AAAAMMJJ)</label>
          <span class="pref-row__desc">
            Version configurée : <strong class="mono">{snapshot.settings.ianseoVersion}</strong>
          </span>
        </div>

        <div class="pref-row__control">
          <input
            id="adv-target-ver"
            class="input mono tabular"
            style="width: 122px; padding: 6px 10px;"
            maxlength="8"
            placeholder="20250210"
            disabled={isBusy}
            bind:value={targetVersion}
          />
          <button
            type="button"
            class="btn btn-primary btn--sm"
            disabled={isBusy || dockerUnavailable || !versionFormatValid}
            onclick={() => (confirmVersionInstall = !confirmVersionInstall)}
          >
            <Icon name="download" size={14} />
            <span>Installer</span>
          </button>
        </div>
      </div>

      <div class="pref-row">
        <div class="pref-row__info">
          <span class="pref-row__title">Figer cette version après installation</span>
          <span class="pref-row__desc">
            Active automatiquement le mode compétition hors-ligne pour conserver cette version.
          </span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={freezeTargetVersion}
          aria-label="Figer la version d’Ianseo après installation"
          class={["switch", freezeTargetVersion && "switch--on"]}
          disabled={isBusy}
          onclick={() => (freezeTargetVersion = !freezeTargetVersion)}
        >
          <span class="switch__thumb"></span>
        </button>
      </div>
    </div>

    {#if confirmVersionInstall}
      <div class="confirm-drawer" style="margin-bottom: 0;">
        <p style="font-size: 0.85rem; margin-bottom: 8px;">
          Confirmer l’installation d’Ianseo <strong class="mono">{targetVersion.trim()}</strong> ?
          Vos compétitions seront sauvegardées automatiquement avant le remplacement.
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
  </section>

  <!-- Carte 2 : Environnement serveur -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="server" size={17} />
        <h2 style="font-size: 1.05rem;">Environnement serveur</h2>
        <InfoTip
          label="Aide : Environnement serveur"
          text="Reconstruit l’image locale Docker / PHP / Apache sans toucher à votre base de données ni à vos compétitions. Les anciens fichiers sont sauvegardés dans .app-backup/."
        />
      </div>

      {#if snapshot.workspace?.stackUpdateAvailable}
        <span class="badge badge--busy">
          <span class="badge__dot"></span>
          Mise à jour disponible
        </span>
      {:else}
        <span class="status-dot-item status-dot-item--muted">
          <span class="status-dot status-dot--healthy"></span>
          <span>À jour</span>
        </span>
      {/if}
    </div>

    <div class="pref-list">
      <div class="pref-row">
        <div class="pref-row__info">
          <span class="pref-row__title">Image locale Docker · PHP · Apache</span>
          <span class="pref-row__desc">
            Reconstruit les conteneurs en conservant vos compétitions et votre base MySQL intactes.
          </span>
        </div>

        <div class="pref-row__control">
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
              <Icon name="update" size={14} />
              <span>Synchroniser et reconstruire</span>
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
            <Icon name="restart" size={14} />
            <span>Reconstruire</span>
          </button>
        </div>
      </div>
    </div>
  </section>

  <!-- Carte 3 : Points de restauration .app-backup/ -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="clock" size={17} />
        <h2 style="font-size: 1.05rem;">Points de restauration serveur (.app-backup/)</h2>
        <InfoTip
          label="Aide : Points de restauration"
          text="Restaure une ancienne configuration Dockerfile / Compose / Apache sans toucher à .env ni aux compétitions."
        />
      </div>

      <span class="comp-count-text tabular">
        {stackBackups.length} {stackBackups.length > 1 ? "sauvegardes" : "sauvegarde"}
      </span>
    </div>

    {#if stackBackups.length === 0}
      <div class="empty-state">
        <span class="empty-state__icon">
          <Icon name="clock" size={18} />
        </span>
        <span class="empty-state__title">Aucune sauvegarde serveur</span>
        <span class="field__hint">
          Une copie de secours sera créée automatiquement lors de la prochaine reconstruction.
        </span>
      </div>
    {:else}
      <div class="comp-list">
        {#each stackBackups as bkp (bkp.name)}
          <div class="comp-item">
            <div class="comp-item__header">
              <div class="comp-item__info">
                <span class="comp-item__code">{bkp.name}</span>
                <span class="comp-item__meta tabular">{bkp.fileCount} fichiers sauvegardés</span>
              </div>

              <button
                type="button"
                class="btn btn-secondary btn--sm"
                disabled={isBusy || dockerUnavailable}
                onclick={() => (pendingRollback = pendingRollback === bkp.name ? null : bkp.name)}
              >
                <Icon name="restart" size={14} />
                <span>Restaurer</span>
              </button>
            </div>

            {#if pendingRollback === bkp.name}
              <div class="comp-item__body" style="padding-left: 14px;">
                <div class="comp-snapshot-row__confirm" style="border-top: none; padding-top: 0;">
                  <span style="font-size: 0.84rem;">
                    Restaurer <strong class="mono">{bkp.name}</strong> et reconstruire le serveur ?
                  </span>
                  <div class="actions-row">
                    <button
                      type="button"
                      class="btn btn-primary btn--sm"
                      disabled={isBusy}
                      onclick={() =>
                        runServerOp(
                          () => rollbackServerStack(bkp.name),
                          `Configuration ${bkp.name} restaurée.`,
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
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </section>

<!-- ======================================================================
     SECTION 2 : BASE SQL
     ====================================================================== -->
{:else if section === "sql"}
  <section class="card">
    <div class="page-head">
      <div class="title-row">
        <h1 style="font-size: 1.35rem;">Base SQL</h1>
        <InfoTip
          label="Aide : Base SQL"
          text="Exporter ou restaurer l’intégralité de la base MySQL (toutes les compétitions, réglages globaux et modules). Une copie pre-restore-*.sql est obligatoire avant restauration."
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
          <span>Importer (.sql)</span>
        </button>

        {#if backupOverview}
          <button
            type="button"
            class="icon-btn icon-btn--sm"
            aria-label="Ouvrir le dossier backups"
            title="Ouvrir le dossier"
            onclick={() => handleOpenFolder(backupOverview!.backupRoot)}
          >
            <Icon name="folder" size={15} />
          </button>
        {/if}

        <button
          type="button"
          class="icon-btn icon-btn--sm"
          disabled={isBusy}
          aria-label="Actualiser la liste"
          title="Actualiser"
          onclick={refreshMeta}
        >
          <Icon name="refresh" size={15} />
        </button>
      </div>
    </div>
  </section>

  {#if error}
    <div class="stack-gap">
      <ErrorCard {error} busy={isBusy} onOpenLogs={() => onSelectSection("logs")} />
    </div>
  {/if}

  {#if !dbRunning}
    <section class="card card--warning stack-gap">
      <div class="title-row">
        <Icon name="alert" size={16} />
        <span style="font-size: 0.88rem; font-weight: 600;">
          Démarrez Ianseo depuis l’Accueil pour exporter ou restaurer un dump SQL.
        </span>
      </div>
    </section>
  {/if}

  {#if pendingSqlRestorePath}
    <section class="card card--warning stack-gap">
      <div class="card-head" style="margin-bottom: 6px;">
        <div class="title-row">
          <Icon name="shield" size={17} />
          <h2 style="font-size: 1.02rem;">Confirmer la restauration SQL</h2>
        </div>
      </div>

      <p class="field__hint" style="margin-bottom: 10px;">
        Fichier sélectionné : <strong class="mono">{fileBaseName(pendingSqlRestorePath)}</strong>
        <br />
        La base actuelle sera remplacée. Une copie de sécurité
        <span class="mono">pre-restore-*.sql</span> est créée automatiquement et les anciens fichiers
        <span class="mono">.ianseo</span> sont archivés.
      </p>

      <div class="actions-row">
        <button
          type="button"
          class="btn btn-primary btn--sm"
          disabled={isBusy}
          onclick={executeSqlRestore}
        >
          <Icon name="restart" size={14} />
          <span>{isBusy ? "Restauration…" : "Confirmer et restaurer"}</span>
        </button>
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          disabled={isBusy}
          onclick={() => (pendingSqlRestorePath = null)}
        >
          Annuler
        </button>
      </div>
    </section>
  {/if}

  <!-- Carte : Dumps SQL détectés dans backups/ -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="database" size={17} />
        <h2 style="font-size: 1.05rem;">Sauvegardes SQL locales</h2>
        <InfoTip
          label="Aide : Sauvegardes SQL locales"
          text="Fichiers .sql détectés dans votre dossier backups/ (exports manuels et copies automatiques pre-restore / pre-reset)."
        />
      </div>

      <span class="comp-count-text tabular">
        {#if backupOverview}
          {backupOverview.sqlBackups.length}
          {backupOverview.sqlBackups.length > 1 ? "fichiers" : "fichier"}
        {/if}
      </span>
    </div>

    {#if backupOverview && backupOverview.sqlBackups.length > 0}
      <div class="comp-list">
        {#each backupOverview.sqlBackups as file (file.fullPath)}
          <div class="comp-item">
            <div class="comp-item__header">
              <div class="comp-item__info">
                <div class="comp-item__title-row">
                  <span class="comp-item__code" style="word-break: break-all;">
                    {file.fileName}
                  </span>
                  <span class={["snapshot-tag", sqlFileTag(file.fileName).cls]}>
                    · {sqlFileTag(file.fileName).label}
                  </span>
                </div>
                <span class="comp-item__meta tabular">
                  {file.modifiedAt} · {formatSize(file.sizeBytes)}
                </span>
              </div>

              <button
                type="button"
                class="btn btn-secondary btn--sm"
                disabled={isBusy || !dbRunning}
                onclick={() => (pendingSqlRestorePath = file.fullPath)}
              >
                <Icon name="restart" size={14} />
                <span>Restaurer</span>
              </button>
            </div>
          </div>
        {/each}
      </div>
    {:else}
      <div class="empty-state">
        <span class="empty-state__icon">
          <Icon name="file-text" size={18} />
        </span>
        <span class="empty-state__title">Aucun fichier .sql dans backups/</span>
        <span class="field__hint">
          Créez un dump complet avant une mise à jour majeure ou pour migrer sur un autre poste.
        </span>
        {#if dbRunning}
          <button
            type="button"
            class="btn btn-secondary btn--sm"
            style="margin-top: 4px;"
            disabled={isBusy}
            onclick={handleExportSql}
          >
            <Icon name="download" size={14} />
            <span>Exporter maintenant</span>
          </button>
        {/if}
      </div>
    {/if}
  </section>

<!-- ======================================================================
     SECTION 3 : JOURNAUX (délégation complète à Logs.svelte)
     ====================================================================== -->
{:else if section === "logs"}
  <Logs {snapshot} embedded={true} />

<!-- ======================================================================
     SECTION 4 : PARAMÈTRES SYSTÈME
     ====================================================================== -->
{:else if section === "system"}
  <section class="card">
    <div class="page-head">
      <div class="title-row">
        <h1 style="font-size: 1.35rem;">Paramètres système</h1>
        <InfoTip
          label="Aide : Paramètres système"
          text="Paramètres techniques du fichier .env (empreinte SHA-256, hôte MySQL, URL interne et compte développeur Ianseo). Les valeurs par défaut conviennent à la quasi-totalité des usages."
        />
      </div>

      {#if sysDirty}
        <span class="badge badge--busy">
          <span class="badge__dot"></span>
          Non enregistré
        </span>
      {/if}
    </div>
  </section>

  {#if error}
    <div class="stack-gap">
      <ErrorCard {error} busy={isBusy} onOpenLogs={() => onSelectSection("logs")} />
    </div>
  {/if}

  <!-- Carte 1 : Source & intégrité -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="globe" size={17} />
        <h2 style="font-size: 1.05rem;">Source et réseau interne</h2>
        <InfoTip
          label="Aide : Source et réseau interne"
          text="Version de référence, contrôle d’intégrité SHA-256 et adresses internes utilisées entre les conteneurs Docker."
        />
      </div>
    </div>

    <div class="grid-2">
      <div class="field">
        <label for="sys-ver">Version initiale d’Ianseo (AAAAMMJJ)</label>
        <input id="sys-ver" class="input mono tabular" maxlength="8" bind:value={sysDraft.ianseoVersion} />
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
      <div class="field" style="margin-bottom: 0;">
        <div class="title-row">
          <label for="sys-dbhost">Hôte MySQL interne</label>
          {#if dbLocked}
            <span class="field__hint" style="font-size: 0.76rem;">(verrouillé)</span>
          {/if}
        </div>
        <input id="sys-dbhost" class="input mono" disabled={dbLocked} bind:value={sysDraft.dbHost} />
      </div>

      <div class="field" style="margin-bottom: 0;">
        <label for="sys-url">URL interne de mise à jour Ianseo</label>
        <input id="sys-url" class="input mono" bind:value={sysDraft.ianseoUrl} />
      </div>
    </div>
  </section>

  <!-- Carte 2 : Compte développeur Ianseo -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="key" size={17} />
        <h2 style="font-size: 1.05rem;">Compte développeur Ianseo</h2>
        <InfoTip
          label="Aide : Compte développeur"
          text="Optionnel : réservé aux développeurs disposant d’un accès authentifié aux mises à jour de développement Ianseo."
        />
      </div>
      <span class="field__hint">Optionnel</span>
    </div>

    <div class="grid-2">
      <div class="field" style="margin-bottom: 0;">
        <label for="sys-upd-user">Identifiant développeur</label>
        <input id="sys-upd-user" class="input" bind:value={sysDraft.ianseoUpdateUser} />
      </div>

      <div class="field" style="margin-bottom: 0;">
        <label for="sys-upd-pass">Mot de passe développeur</label>
        <div class="input-row">
          <input
            id="sys-upd-pass"
            type="password"
            class="input"
            autocomplete="off"
            placeholder={sysDraft.ianseoUpdatePass === MASKED_SECRET
              ? "•••••••• (enregistré)"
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
              class="btn btn-secondary btn--sm"
              onclick={() => (sysDraft.ianseoUpdatePass = "")}
            >
              <Icon name="x" size={14} />
              <span>Effacer</span>
            </button>
          {/if}
        </div>
      </div>
    </div>
  </section>

  <!-- Carte 3 : Options avancées (switches style Arcane) -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="sliders" size={17} />
        <h2 style="font-size: 1.05rem;">Options avancées</h2>
      </div>
    </div>

    <div class="pref-list">
      <div class="pref-row">
        <div class="pref-row__info">
          <span class="pref-row__title">Vérifier les mises à jour Ianseo au démarrage</span>
          <span class="pref-row__desc">
            Inverse du mode compétition hors-ligne (désactivé par défaut pour démarrer instantanément).
          </span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={sysDraft.ianseoAutoUpdate}
          aria-label="Vérifier les mises à jour Ianseo au démarrage"
          class={["switch", sysDraft.ianseoAutoUpdate && "switch--on"]}
          disabled={isBusy}
          onclick={() => (sysDraft.ianseoAutoUpdate = !sysDraft.ianseoAutoUpdate)}
        >
          <span class="switch__thumb"></span>
        </button>
      </div>

      <div class="pref-row">
        <div class="pref-row__info">
          <span class="pref-row__title">Forcer la mise à jour au démarrage</span>
          <span class="pref-row__desc">
            Réapplique la mise à jour même si la version installée semble déjà identique.
          </span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={sysDraft.ianseoUpdateForce}
          aria-label="Forcer la mise à jour même si la version semble identique"
          class={["switch", sysDraft.ianseoUpdateForce && "switch--on"]}
          disabled={isBusy}
          onclick={() => (sysDraft.ianseoUpdateForce = !sysDraft.ianseoUpdateForce)}
        >
          <span class="switch__thumb"></span>
        </button>
      </div>

      <div class="pref-row">
        <div class="pref-row__info">
          <span class="pref-row__title">Surcouche visuelle Apache pour Ianseo</span>
          <span class="pref-row__desc">
            Active le mode sombre et les améliorations de lisibilité écran sur l’interface web Ianseo.
          </span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={sysDraft.ianseoUiOverlay}
          aria-label="Activer la surcouche visuelle Apache pour Ianseo"
          class={["switch", sysDraft.ianseoUiOverlay && "switch--on"]}
          disabled={isBusy}
          onclick={() => (sysDraft.ianseoUiOverlay = !sysDraft.ianseoUiOverlay)}
        >
          <span class="switch__thumb"></span>
        </button>
      </div>

      <div class="pref-row">
        <div class="pref-row__info">
          <span class="pref-row__title">Désactiver SSL sur la connexion MySQL interne</span>
          <span class="pref-row__desc">
            Réseau Docker isolé entre les conteneurs <span class="mono">web</span> et
            <span class="mono">db</span>.
          </span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={sysDraft.mysqlSslSkip}
          aria-label="Désactiver SSL pour la connexion MySQL interne entre conteneurs"
          class={["switch", sysDraft.mysqlSslSkip && "switch--on"]}
          disabled={isBusy}
          onclick={() => (sysDraft.mysqlSslSkip = !sysDraft.mysqlSslSkip)}
        >
          <span class="switch__thumb"></span>
        </button>
      </div>
    </div>
  </section>

  <!-- Barre flottante contextuelle : uniquement si modifié -->
  {#if sysDirty}
    <div class="save-bar" role="region" aria-label="Enregistrement des paramètres système">
      <span class="save-bar__status">
        <span class="status-dot status-dot--busy"></span>
        <span>Modifications en attente</span>
      </span>

      <div class="actions-row">
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          disabled={isBusy}
          onclick={() => {
            sysDraft = { ...snapshot.settings };
            error = null;
          }}
        >
          Annuler
        </button>
        {#if stackRunning}
          <button
            type="button"
            class="btn btn-secondary btn--sm"
            disabled={isBusy}
            onclick={() => saveSystemParams(false)}
          >
            Enregistrer uniquement
          </button>
        {/if}
        <button
          type="button"
          class="btn btn-primary btn--sm"
          disabled={isBusy}
          onclick={() => saveSystemParams(true)}
        >
          <Icon name="check" size={14} />
          <span>{stackRunning ? "Enregistrer et appliquer" : "Enregistrer"}</span>
        </button>
      </div>
    </div>
  {/if}

<!-- ======================================================================
     SECTION 5 : RÉINITIALISATION (délégation complète à Reset.svelte)
     ====================================================================== -->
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

<!-- ======================================================================
     SECTION 6 : DÉSINSTALLATION (délégation complète à Uninstall.svelte)
     ====================================================================== -->
{:else if section === "uninstall"}
  <Uninstall
    {snapshot}
    embedded={true}
    onUninstallComplete={(next) => {
      onUpdated(next);
      onNotifyDone("Nettoyage de désinstallation terminé.");
    }}
    onOpenLogs={() => onSelectSection("logs")}
  />
{/if}
