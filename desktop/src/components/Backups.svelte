<script lang="ts">
  import { onMount, untrack } from "svelte";
  import {
    getBackupOverview,
    importCompetitionFile,
    openLocalFolder,
    pickIanseoFile,
    purgeArchivedBackups,
    restoreCompetitionSnapshot,
    runCompetitionExport,
    saveEnvSettings,
  } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type BackupOverview,
    type DashboardSnapshot,
    type LocalBackupFile,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
    onUpdated: (next: DashboardSnapshot) => void;
    onRefresh: () => Promise<void> | void;
    onOpenLogs: () => void;
    onNotifyDone: (msg: string) => void;
  }

  let { snapshot, onUpdated, onRefresh, onOpenLogs, onNotifyDone }: Props = $props();

  type CompetitionFilter = "all" | "active" | "unsaved" | "deleted";
  type IntervalUnit = "min" | "sec";

  interface SnapshotItem {
    file: LocalBackupFile;
    category: "history" | "archived";
    code: string;
    tag: string;
    tagCls: string;
    date: Date | null;
    dateLabel: string;
    sortKey: number;
  }

  interface CompetitionEntry {
    code: string;
    state: string;
    sizeDisplay: string | null;
    modifiedLabel: string | null;
    snapshots: SnapshotItem[];
    isDeleted: boolean;
    needsSave: boolean;
  }

  const INTERVAL_STEPS: { label: string; seconds: number | null }[] = [
    { label: "1 min", seconds: 60 },
    { label: "3 min", seconds: 180 },
    { label: "5 min", seconds: 300 },
    { label: "15 min", seconds: 900 },
    { label: "30 min", seconds: 1800 },
    { label: "Personnalisé", seconds: null },
  ];

  const KEEP_STEPS: { label: string; value: number | null }[] = [
    { label: "1", value: 1 },
    { label: "2", value: 2 },
    { label: "3", value: 3 },
    { label: "Personnalisé", value: null },
  ];

  function isIntervalPreset(sec: number): boolean {
    return INTERVAL_STEPS.some((s) => s.seconds !== null && s.seconds === sec);
  }

  function isKeepPreset(val: number): boolean {
    return KEEP_STEPS.some((s) => s.value !== null && s.value === val);
  }

  let overview = $state<BackupOverview | null>(null);
  let loading = $state(true);
  let busy = $state(false);
  let savingCode = $state<string | null>(null);
  let savingSchedule = $state(false);
  let error = $state<AppError | null>(null);

  let filter = $state<CompetitionFilter>("all");
  let search = $state("");
  let expandedCodes = $state<string[]>([]);
  let snapshotLimits = $state<Record<string, number>>({});
  let pendingRestore = $state<{
    code: string;
    category: "history" | "archived";
    fileName: string;
    label: string;
  } | null>(null);
  let confirmPurge = $state(false);

  // Backup schedule panel draft synced with snapshot.settings
  let backupEnabled = $state(untrack(() => snapshot.settings.ianseoBackupEnabled));
  let backupIntervalSec = $state(untrack(() => snapshot.settings.ianseoBackupInterval));
  let backupKeep = $state(untrack(() => snapshot.settings.ianseoBackupKeep));
  let intervalCustomMode = $state(
    untrack(() => !isIntervalPreset(snapshot.settings.ianseoBackupInterval)),
  );
  let keepCustomMode = $state(
    untrack(() => !isKeepPreset(snapshot.settings.ianseoBackupKeep)),
  );
  let intervalUnit = $state<IntervalUnit>(
    untrack(() =>
      snapshot.settings.ianseoBackupInterval > 0 &&
      snapshot.settings.ianseoBackupInterval % 60 !== 0
        ? "sec"
        : "min",
    ),
  );
  let lastSyncedScheduleKey = $state(
    untrack(() =>
      JSON.stringify([
        snapshot.settings.ianseoBackupEnabled,
        snapshot.settings.ianseoBackupInterval,
        snapshot.settings.ianseoBackupKeep,
      ]),
    ),
  );

  const stackRunning = $derived(snapshot.services.some((s) => s.state === "running"));
  const isBusy = $derived(busy || savingSchedule || snapshot.activeOperation !== null);

  const scheduleDirty = $derived(
    backupEnabled !== snapshot.settings.ianseoBackupEnabled ||
      Math.max(0, Math.round(backupIntervalSec || 0)) !== snapshot.settings.ianseoBackupInterval ||
      Math.max(0, Math.round(backupKeep || 0)) !== snapshot.settings.ianseoBackupKeep,
  );

  $effect(() => {
    const incomingKey = JSON.stringify([
      snapshot.settings.ianseoBackupEnabled,
      snapshot.settings.ianseoBackupInterval,
      snapshot.settings.ianseoBackupKeep,
    ]);
    if (incomingKey !== lastSyncedScheduleKey) {
      if (!scheduleDirty) {
        backupEnabled = snapshot.settings.ianseoBackupEnabled;
        backupIntervalSec = snapshot.settings.ianseoBackupInterval;
        backupKeep = snapshot.settings.ianseoBackupKeep;
        intervalCustomMode = !isIntervalPreset(snapshot.settings.ianseoBackupInterval);
        keepCustomMode = !isKeepPreset(snapshot.settings.ianseoBackupKeep);
        intervalUnit =
          snapshot.settings.ianseoBackupInterval > 0 &&
          snapshot.settings.ianseoBackupInterval % 60 !== 0
            ? "sec"
            : "min";
      }
      lastSyncedScheduleKey = incomingKey;
    }
  });

  function formatSize(bytes: number): string {
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} Mo`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} Ko`;
    return `${bytes} o`;
  }

  function formatDurationLabel(enabled: boolean, seconds: number): string {
    if (!enabled) return "Désactivée";
    if (seconds <= 0) return "À l’arrêt uniquement";
    if (seconds < 60) return `Toutes les ${seconds} s`;
    if (seconds % 3600 === 0) {
      const h = seconds / 3600;
      return h === 1 ? "Toutes les heures" : `Toutes les ${h} h`;
    }
    if (seconds % 60 === 0) {
      const m = seconds / 60;
      return m === 1 ? "Toutes les minutes" : `Toutes les ${m} min`;
    }
    const m = Math.floor(seconds / 60);
    const s = seconds % 60;
    return `Toutes les ${m} min ${s} s`;
  }

  function parseTimestampFromName(rawName: string, fallbackModifiedAt: string): Date | null {
    const tsMatch = rawName.match(/(?:_|^)(\d{4})(\d{2})(\d{2})-(\d{2})(\d{2})(\d{2})/);
    if (tsMatch) {
      const [, y, m, d, hh, mm, ss] = tsMatch;
      const parsed = new Date(Date.UTC(+y, +m - 1, +d, +hh, +mm, +ss));
      if (!Number.isNaN(parsed.getTime())) return parsed;
    }
    const modMatch = fallbackModifiedAt.match(/^(\d{4})-(\d{2})-(\d{2})\s+(\d{2}):(\d{2})/);
    if (modMatch) {
      const [, y, m, d, hh, mm] = modMatch;
      const parsed = new Date(Date.UTC(+y, +m - 1, +d, +hh, +mm, 0));
      if (!Number.isNaN(parsed.getTime())) return parsed;
    }
    return null;
  }

  function formatDateDisplay(date: Date | null, fallback: string, withSeconds = false): string {
    if (!date || Number.isNaN(date.getTime())) return fallback;
    const sameYear = date.getFullYear() === new Date().getFullYear();
    const dayPart = new Intl.DateTimeFormat("fr-FR", {
      day: "numeric",
      month: "short",
      ...(sameYear ? {} : { year: "numeric" }),
    }).format(date);
    const timePart = new Intl.DateTimeFormat("fr-FR", {
      hour: "2-digit",
      minute: "2-digit",
      ...(withSeconds ? { second: "2-digit" } : {}),
    }).format(date);
    return `${dayPart} à ${timePart}`;
  }

  function extractCompetitionCode(fileName: string): string {
    const clean = fileName.replace(/\.ianseo$/i, "");
    const parts = clean.split("/");
    const base = parts[parts.length - 1];

    const deletedIdx = base.indexOf("_deleted_");
    if (deletedIdx > 0) {
      return base.slice(0, deletedIdx);
    }
    const tsMatch = base.match(/^(.+?)_\d{8}-\d{6}/);
    if (tsMatch && tsMatch[1]) {
      return tsMatch[1];
    }
    return base;
  }

  function parseSnapshotItem(file: LocalBackupFile, category: "history" | "archived"): SnapshotItem {
    const clean = file.fileName.replace(/\.ianseo$/i, "");
    const parts = clean.split("/");
    const base = parts[parts.length - 1];
    const code = extractCompetitionCode(file.fileName);
    const date = parseTimestampFromName(file.fileName, file.modifiedAt);
    const dateLabel = formatDateDisplay(date, file.modifiedAt, false);

    let tag = "Auto";
    let tagCls = "snapshot-tag--muted";

    if (category === "archived") {
      if (file.fileName.startsWith("reset_")) {
        tag = "Avant réinit.";
        tagCls = "snapshot-tag--info";
      } else if (file.fileName.startsWith("pre-sql-restore_")) {
        tag = "Avant SQL";
        tagCls = "snapshot-tag--info";
      } else {
        tag = "Suppression";
        tagCls = "snapshot-tag--danger";
      }
    } else if (base.includes("_manual")) {
      tag = "Manuelle";
      tagCls = "snapshot-tag--success";
    } else if (base.includes("_pre-restore")) {
      tag = "Avant restauration";
      tagCls = "snapshot-tag--info";
    } else if (base.includes("_pre-import")) {
      tag = "Avant import";
      tagCls = "snapshot-tag--info";
    } else if (base.includes("_shutdown")) {
      tag = "Arrêt";
      tagCls = "snapshot-tag--muted";
    } else if (base.includes("_replaced")) {
      tag = "Remplacée";
      tagCls = "snapshot-tag--muted";
    }

    return {
      file,
      category,
      code,
      tag,
      tagCls,
      date,
      dateLabel,
      sortKey: date ? date.getTime() : 0,
    };
  }

  function syncBadge(state: string): {
    label: string;
    cls: string;
    dotTone: "healthy" | "busy" | "info" | "error" | "stopped";
    isAlert: boolean;
  } {
    switch (state) {
      case "in-sync":
        return { label: "Enregistrée", cls: "badge--healthy", dotTone: "healthy", isAlert: false };
      case "db-only":
        return { label: "Non enregistrée", cls: "badge--busy", dotTone: "busy", isAlert: true };
      case "db-modified":
        return { label: "Modifiée", cls: "badge--busy", dotTone: "busy", isAlert: true };
      case "file-modified":
      case "pending-import":
        return { label: "À importer", cls: "badge--info", dotTone: "info", isAlert: true };
      case "offline-local":
        return { label: "Fichier local", cls: "badge--stopped", dotTone: "stopped", isAlert: false };
      case "deleted":
        return { label: "Supprimée", cls: "badge--error", dotTone: "error", isAlert: true };
      default:
        return { label: state, cls: "badge--stopped", dotTone: "stopped", isAlert: false };
    }
  }

  function stateSortRank(state: string): number {
    if (state === "db-only" || state === "db-modified") return 0;
    if (state === "pending-import" || state === "file-modified") return 1;
    if (state === "in-sync" || state === "offline-local") return 2;
    return 3;
  }

  const allCompetitions = $derived.by((): CompetitionEntry[] => {
    if (!overview) return [];

    const map = new Map<string, CompetitionEntry>();
    const localByCode = new Map<string, LocalBackupFile>();

    for (const file of overview.competitions) {
      const code = file.fileName.replace(/\.ianseo$/i, "");
      localByCode.set(code, file);
    }

    // 1. Live competitions from running Ianseo container (authoritative state)
    if (overview.liveStatus && overview.liveStatus.competitions.length > 0) {
      for (const row of overview.liveStatus.competitions) {
        const localFile = localByCode.get(row.code);
        const rawSize = row.sizeDisplay && row.sizeDisplay !== "-" ? row.sizeDisplay : null;
        const sizeDisplay =
          rawSize ?? (localFile ? formatSize(localFile.sizeBytes) : null);
        const modifiedDate = localFile
          ? parseTimestampFromName(localFile.fileName, localFile.modifiedAt)
          : null;
        const modifiedLabel = localFile
          ? formatDateDisplay(modifiedDate, localFile.modifiedAt, false)
          : null;
        const needsSave = row.state === "db-only" || row.state === "db-modified";

        map.set(row.code, {
          code: row.code,
          state: row.state,
          sizeDisplay,
          modifiedLabel,
          snapshots: [],
          isDeleted: false,
          needsSave,
        });
      }
    } else {
      // 2. Container stopped or no live status: show local .ianseo files with neutral badge
      for (const [code, localFile] of localByCode.entries()) {
        const modifiedDate = parseTimestampFromName(localFile.fileName, localFile.modifiedAt);
        map.set(code, {
          code,
          state: "offline-local",
          sizeDisplay: formatSize(localFile.sizeBytes),
          modifiedLabel: formatDateDisplay(modifiedDate, localFile.modifiedAt, false),
          snapshots: [],
          isDeleted: false,
          needsSave: false,
        });
      }
    }

    // 3. Attach all history & archived snapshots to their competition
    const allSnapshots: SnapshotItem[] = [
      ...overview.history.map((f) => parseSnapshotItem(f, "history")),
      ...overview.archived.map((f) => parseSnapshotItem(f, "archived")),
    ];

    for (const snap of allSnapshots) {
      let entry = map.get(snap.code);
      if (!entry) {
        entry = {
          code: snap.code,
          state: "deleted",
          sizeDisplay: formatSize(snap.file.sizeBytes),
          modifiedLabel: snap.dateLabel,
          snapshots: [],
          isDeleted: true,
          needsSave: false,
        };
        map.set(snap.code, entry);
      }
      entry.snapshots.push(snap);
    }

    // Sort snapshots newest first & add seconds whenever two snapshots share the same minute
    const entries = Array.from(map.values());
    for (const entry of entries) {
      entry.snapshots.sort(
        (a, b) => b.sortKey - a.sortKey || a.file.fileName.localeCompare(b.file.fileName),
      );
      const minuteCounts = new Map<string, number>();
      for (const s of entry.snapshots) {
        minuteCounts.set(s.dateLabel, (minuteCounts.get(s.dateLabel) ?? 0) + 1);
      }
      for (const s of entry.snapshots) {
        if ((minuteCounts.get(s.dateLabel) ?? 0) > 1 && s.date) {
          s.dateLabel = formatDateDisplay(s.date, s.file.modifiedAt, true);
        }
      }
      if (entry.isDeleted && entry.snapshots.length > 0) {
        entry.modifiedLabel = entry.snapshots[0].dateLabel;
        entry.sizeDisplay = formatSize(entry.snapshots[0].file.sizeBytes);
      }
    }

    entries.sort(
      (a, b) => stateSortRank(a.state) - stateSortRank(b.state) || a.code.localeCompare(b.code),
    );
    return entries;
  });

  const counts = $derived({
    all: allCompetitions.length,
    active: allCompetitions.filter((c) => !c.isDeleted).length,
    unsaved: allCompetitions.filter((c) => c.needsSave).length,
    deleted: allCompetitions.filter((c) => c.isDeleted).length,
  });

  const visibleCompetitions = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return allCompetitions.filter((comp) => {
      if (filter === "active" && comp.isDeleted) return false;
      if (filter === "unsaved" && !comp.needsSave) return false;
      if (filter === "deleted" && !comp.isDeleted) return false;
      if (!q) return true;
      return (
        comp.code.toLowerCase().includes(q) ||
        syncBadge(comp.state).label.toLowerCase().includes(q) ||
        comp.snapshots.some(
          (s) =>
            s.dateLabel.toLowerCase().includes(q) ||
            s.tag.toLowerCase().includes(q) ||
            s.file.fileName.toLowerCase().includes(q),
        )
      );
    });
  });

  const currentScheduleSummary = $derived(
    formatDurationLabel(
      snapshot.settings.ianseoBackupEnabled,
      snapshot.settings.ianseoBackupInterval,
    ),
  );

  const customIntervalDisplay = $derived(
    intervalUnit === "min"
      ? Math.round((backupIntervalSec / 60) * 10) / 10
      : Math.max(0, Math.round(backupIntervalSec)),
  );

  const intervalStepIndex = $derived.by(() => {
    if (intervalCustomMode) return INTERVAL_STEPS.length - 1;
    const idx = INTERVAL_STEPS.findIndex(
      (s) => s.seconds !== null && s.seconds === backupIntervalSec,
    );
    return idx >= 0 ? idx : INTERVAL_STEPS.length - 1;
  });

  const intervalSliderPct = $derived(
    (intervalStepIndex / (INTERVAL_STEPS.length - 1)) * 100,
  );

  const keepStepIndex = $derived.by(() => {
    if (keepCustomMode) return KEEP_STEPS.length - 1;
    const idx = KEEP_STEPS.findIndex((s) => s.value !== null && s.value === backupKeep);
    return idx >= 0 ? idx : KEEP_STEPS.length - 1;
  });

  const keepSliderPct = $derived((keepStepIndex / (KEEP_STEPS.length - 1)) * 100);

  function formatKeepLabel(count: number): string {
    const n = Math.max(0, Math.round(count || 0));
    if (n === 0) return "Historique désactivé";
    if (n === 1) return "1 version";
    return `${n} versions`;
  }

  function selectIntervalStep(index: number) {
    const clamped = Math.max(0, Math.min(INTERVAL_STEPS.length - 1, Math.round(index)));
    const step = INTERVAL_STEPS[clamped];
    if (step.seconds === null) {
      intervalCustomMode = true;
      return;
    }
    intervalCustomMode = false;
    backupIntervalSec = step.seconds;
    intervalUnit = step.seconds === 0 || step.seconds % 60 === 0 ? "min" : "sec";
  }

  function selectKeepStep(index: number) {
    const clamped = Math.max(0, Math.min(KEEP_STEPS.length - 1, Math.round(index)));
    const step = KEEP_STEPS[clamped];
    if (step.value === null) {
      keepCustomMode = true;
      return;
    }
    keepCustomMode = false;
    backupKeep = step.value;
  }

  function handleCustomIntervalInput(event: Event) {
    const raw = Number((event.currentTarget as HTMLInputElement).value);
    if (!Number.isFinite(raw) || raw < 0) {
      backupIntervalSec = 0;
      return;
    }
    backupIntervalSec = intervalUnit === "min" ? Math.round(raw * 60) : Math.round(raw);
  }

  function handleUnitChange(event: Event) {
    const nextUnit = (event.currentTarget as HTMLSelectElement).value as IntervalUnit;
    intervalUnit = nextUnit;
  }

  function revertSchedule() {
    backupEnabled = snapshot.settings.ianseoBackupEnabled;
    backupIntervalSec = snapshot.settings.ianseoBackupInterval;
    backupKeep = snapshot.settings.ianseoBackupKeep;
    intervalCustomMode = !isIntervalPreset(snapshot.settings.ianseoBackupInterval);
    keepCustomMode = !isKeepPreset(snapshot.settings.ianseoBackupKeep);
    intervalUnit =
      snapshot.settings.ianseoBackupInterval > 0 &&
      snapshot.settings.ianseoBackupInterval % 60 !== 0
        ? "sec"
        : "min";
    error = null;
  }

  function isExpanded(code: string): boolean {
    return expandedCodes.includes(code);
  }

  function toggleExpand(code: string) {
    if (expandedCodes.includes(code)) {
      expandedCodes = expandedCodes.filter((c) => c !== code);
      if (pendingRestore?.code === code) pendingRestore = null;
    } else {
      expandedCodes = [...expandedCodes, code];
    }
  }

  function snapshotLimitFor(code: string): number {
    return snapshotLimits[code] ?? 8;
  }

  function showMoreSnapshots(code: string) {
    snapshotLimits = {
      ...snapshotLimits,
      [code]: snapshotLimitFor(code) + 12,
    };
  }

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

  async function handleExport(code?: string) {
    busy = true;
    savingCode = code ?? "__all__";
    error = null;
    try {
      overview = await runCompetitionExport(false, code);
      onNotifyDone(
        overview.notice ??
          (code ? `Compétition ${code} sauvegardée.` : "Compétitions sauvegardées."),
      );
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
      savingCode = null;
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
      onNotifyDone(overview.notice ?? "Compétition importée dans Ianseo.");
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

  async function handleSaveSchedule(applyNow: boolean) {
    savingSchedule = true;
    error = null;
    try {
      const nextSettings = {
        ...snapshot.settings,
        ianseoBackupEnabled: backupEnabled,
        ianseoBackupInterval: Math.max(0, Math.round(backupIntervalSec || 0)),
        ianseoBackupKeep: Math.max(0, Math.min(200, Math.round(backupKeep || 0))),
      };
      const next = await saveEnvSettings(nextSettings, applyNow);
      backupEnabled = next.settings.ianseoBackupEnabled;
      backupIntervalSec = next.settings.ianseoBackupInterval;
      backupKeep = next.settings.ianseoBackupKeep;
      lastSyncedScheduleKey = JSON.stringify([
        next.settings.ianseoBackupEnabled,
        next.settings.ianseoBackupInterval,
        next.settings.ianseoBackupKeep,
      ]);
      onUpdated(next);
      onNotifyDone(
        applyNow && stackRunning
          ? "Fréquence de sauvegarde enregistrée et appliquée."
          : "Fréquence de sauvegarde enregistrée.",
      );
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      savingSchedule = false;
    }
  }
</script>

<!-- En-tête compact + actions principales -->
<section class="card">
  <div
    style="display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;"
  >
    <div class="title-row">
      <h1 style="font-size: 1.35rem;">Sauvegardes</h1>
      <InfoTip
        text={`Sauvegarde automatique : ${currentScheduleSummary.toLowerCase()}. Cliquez sur une compétition pour déplier ses anciennes versions et la restaurer. Pour une sauvegarde SQL complète, rendez-vous dans Avancé.`}
      />
    </div>

    <div class="actions-row">
      <button
        type="button"
        class="btn btn-primary btn--sm"
        disabled={isBusy || !overview?.containerRunning}
        onclick={() => handleExport()}
      >
        <Icon name="download" size={15} />
        <span>
          {#if savingCode === "__all__"}
            Sauvegarde…
          {:else if counts.unsaved > 0}
            Tout sauvegarder ({counts.unsaved})
          {:else}
            Sauvegarder
          {/if}
        </span>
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
          class="icon-btn icon-btn--sm"
          aria-label="Ouvrir le dossier des sauvegardes"
          title="Ouvrir le dossier"
          onclick={() => openLocalFolder(overview!.backupRoot)}
        >
          <Icon name="folder" size={15} />
        </button>
      {/if}

      <button
        type="button"
        class="icon-btn icon-btn--sm icon-btn--ghost"
        disabled={isBusy}
        aria-label="Actualiser"
        title="Actualiser"
        onclick={refreshOverview}
      >
        <Icon name="refresh" size={15} />
      </button>
    </div>
  </div>
</section>

{#if error}
  <div class="stack-gap">
    <ErrorCard {error} busy={isBusy} onRetry={refreshOverview} onOpenLogs={onOpenLogs} />
  </div>
{/if}

<!-- Panneau de gestion du temps / fréquence des sauvegardes automatiques -->
<section class="card stack-gap">
  <div class="title-row">
    <Icon name="clock" size={17} />
    <h2 style="font-size: 1.05rem;">Fréquence des sauvegardes automatiques</h2>
    <InfoTip
      text="Définit l’intervalle auquel Ianseo enregistre automatiquement les compétitions modifiées, ainsi que le nombre d’anciennes versions conservées par compétition."
    />
  </div>

  <div class="field" style="margin-top: 12px;">
    <label class="checkbox-row">
      <input type="checkbox" bind:checked={backupEnabled} disabled={isBusy} />
      <span>Activer la sauvegarde automatique des compétitions (.ianseo)</span>
    </label>
  </div>

  <div class={["schedule-sliders", !backupEnabled && "schedule-sliders--disabled"]}>
    <!-- Slider géant 1 : Intervalle entre deux sauvegardes -->
    <div class="giant-slider-block">
      <div class="giant-slider__head">
        <label for="backup-interval-slider" class="giant-slider__label">
          Intervalle entre deux sauvegardes
        </label>
        <span class="giant-slider__value tabular">
          {formatDurationLabel(backupEnabled, Math.max(0, Math.round(backupIntervalSec || 0)))}
        </span>
      </div>

      <div class="giant-slider__track-wrap">
        <div class="giant-slider__ticks" aria-hidden="true">
          {#each INTERVAL_STEPS as _, idx}
            <span
              class={[
                "giant-slider__tick",
                idx <= intervalStepIndex && "giant-slider__tick--filled",
                idx === intervalStepIndex && "giant-slider__tick--active",
              ]}
              style={`left: ${(idx / (INTERVAL_STEPS.length - 1)) * 100}%;`}
            ></span>
          {/each}
        </div>
        <input
          id="backup-interval-slider"
          type="range"
          min="0"
          max={INTERVAL_STEPS.length - 1}
          step="1"
          class="giant-slider__range"
          style={`--slider-pct: ${intervalSliderPct}%;`}
          disabled={!backupEnabled || isBusy}
          value={intervalStepIndex}
          oninput={(e) => selectIntervalStep(Number((e.currentTarget as HTMLInputElement).value))}
        />
      </div>

      <div class="giant-slider__stops" role="group" aria-label="Paliers d’intervalle">
        {#each INTERVAL_STEPS as step, idx}
          <button
            type="button"
            class={[
              "giant-slider__stop",
              idx === 0 && "giant-slider__stop--first",
              idx === INTERVAL_STEPS.length - 1 && "giant-slider__stop--last",
              idx === intervalStepIndex && "giant-slider__stop--active",
            ]}
            style={`left: ${(idx / (INTERVAL_STEPS.length - 1)) * 100}%;`}
            disabled={!backupEnabled || isBusy}
            onclick={() => selectIntervalStep(idx)}
          >
            {step.label}
          </button>
        {/each}
      </div>

      {#if intervalStepIndex === INTERVAL_STEPS.length - 1}
        <div class="giant-slider__custom">
          <div class="schedule-custom-row" style="margin-top: 0;">
            <label for="backup-custom-interval" class="field__hint" style="font-weight: 600;">
              Durée personnalisée :
            </label>
            <input
              id="backup-custom-interval"
              type="number"
              min="0"
              step={intervalUnit === "min" ? 1 : 30}
              class="input tabular"
              disabled={!backupEnabled || isBusy}
              value={customIntervalDisplay}
              oninput={handleCustomIntervalInput}
            />
            <select
              aria-label="Unité de temps"
              class="input"
              disabled={!backupEnabled || isBusy}
              value={intervalUnit}
              onchange={handleUnitChange}
            >
              <option value="min">minutes</option>
              <option value="sec">secondes</option>
            </select>
          </div>
          <span class="field__hint">
            0 = sauvegarde uniquement à l’arrêt du serveur et avant chaque mise à jour.
          </span>
        </div>
      {/if}
    </div>

    <!-- Slider géant 2 : Versions conservées par compétition -->
    <div class="giant-slider-block">
      <div class="giant-slider__head">
        <label for="backup-keep-slider" class="giant-slider__label">
          Versions conservées par compétition
        </label>
        <span class="giant-slider__value tabular">
          {formatKeepLabel(backupKeep)}
        </span>
      </div>

      <div class="giant-slider__track-wrap">
        <div class="giant-slider__ticks" aria-hidden="true">
          {#each KEEP_STEPS as _, idx}
            <span
              class={[
                "giant-slider__tick",
                idx <= keepStepIndex && "giant-slider__tick--filled",
                idx === keepStepIndex && "giant-slider__tick--active",
              ]}
              style={`left: ${(idx / (KEEP_STEPS.length - 1)) * 100}%;`}
            ></span>
          {/each}
        </div>
        <input
          id="backup-keep-slider"
          type="range"
          min="0"
          max={KEEP_STEPS.length - 1}
          step="1"
          class="giant-slider__range"
          style={`--slider-pct: ${keepSliderPct}%;`}
          disabled={!backupEnabled || isBusy}
          value={keepStepIndex}
          oninput={(e) => selectKeepStep(Number((e.currentTarget as HTMLInputElement).value))}
        />
      </div>

      <div class="giant-slider__stops" role="group" aria-label="Paliers de versions conservées">
        {#each KEEP_STEPS as step, idx}
          <button
            type="button"
            class={[
              "giant-slider__stop",
              idx === 0 && "giant-slider__stop--first",
              idx === KEEP_STEPS.length - 1 && "giant-slider__stop--last",
              idx === keepStepIndex && "giant-slider__stop--active",
            ]}
            style={`left: ${(idx / (KEEP_STEPS.length - 1)) * 100}%;`}
            disabled={!backupEnabled || isBusy}
            onclick={() => selectKeepStep(idx)}
          >
            {step.label}
          </button>
        {/each}
      </div>

      {#if keepStepIndex === KEEP_STEPS.length - 1}
        <div class="giant-slider__custom">
          <div class="schedule-custom-row" style="margin-top: 0;">
            <label for="backup-keep-panel" class="field__hint" style="font-weight: 600;">
              Nombre personnalisé :
            </label>
            <input
              id="backup-keep-panel"
              type="number"
              min="0"
              max="200"
              class="input tabular"
              style="width: 110px;"
              disabled={!backupEnabled || isBusy}
              bind:value={backupKeep}
            />
            <span class="field__hint">versions</span>
          </div>
          <span class="field__hint">
            Nombre d’anciennes copies conservées dans l’historique (0 = désactivé, max : 200).
          </span>
        </div>
      {/if}
    </div>
  </div>

  {#if scheduleDirty}
    <div class="schedule-footer">
      <button
        type="button"
        class="btn btn-secondary btn--sm"
        disabled={isBusy}
        onclick={revertSchedule}
      >
        Annuler
      </button>

      <div class="actions-row">
        {#if stackRunning}
          <button
            type="button"
            class="btn btn-secondary btn--sm"
            disabled={isBusy}
            onclick={() => handleSaveSchedule(false)}
          >
            Enregistrer sans redémarrer
          </button>
        {/if}
        <button
          type="button"
          class="btn btn-primary btn--sm"
          disabled={isBusy}
          onclick={() => handleSaveSchedule(true)}
        >
          {#if savingSchedule}
            Application…
          {:else if stackRunning}
            Enregistrer et appliquer
          {:else}
            Enregistrer
          {/if}
        </button>
      </div>
    </div>
  {/if}
</section>

<!-- Liste unifiée par compétition (dépliable pour voir les sauvegardes) -->
<section class="card stack-gap">
  <div class="comp-toolbar">
    <div class="title-row">
      <h2 style="font-size: 1.05rem;">Compétitions</h2>
      <InfoTip
        text="Chaque compétition affiche son état d’enregistrement. Dépliez une ligne pour parcourir ses anciennes sauvegardes et revenir en arrière sans toucher aux autres compétitions."
      />
    </div>

    {#if overview && counts.all > 0}
      <div class="comp-toolbar__controls">
        {#if counts.deleted > 0 || counts.unsaved > 0}
          <div class="filter-group" role="tablist" aria-label="Filtrer les compétitions">
            <button
              type="button"
              role="tab"
              aria-selected={filter === "all"}
              class={["filter-pill", filter === "all" && "filter-pill--active"]}
              onclick={() => (filter = "all")}
            >
              Toutes ({counts.all})
            </button>
            {#if counts.deleted > 0}
              <button
                type="button"
                role="tab"
                aria-selected={filter === "active"}
                class={["filter-pill", filter === "active" && "filter-pill--active"]}
                onclick={() => (filter = "active")}
              >
                Actives ({counts.active})
              </button>
            {/if}
            {#if counts.unsaved > 0}
              <button
                type="button"
                role="tab"
                aria-selected={filter === "unsaved"}
                class={["filter-pill", filter === "unsaved" && "filter-pill--active"]}
                onclick={() => (filter = "unsaved")}
              >
                À sauvegarder ({counts.unsaved})
              </button>
            {/if}
            {#if counts.deleted > 0}
              <button
                type="button"
                role="tab"
                aria-selected={filter === "deleted"}
                class={["filter-pill", filter === "deleted" && "filter-pill--active"]}
                onclick={() => (filter = "deleted")}
              >
                Supprimées ({counts.deleted})
              </button>
            {/if}
          </div>
        {/if}

        {#if counts.all > 3}
          <input
            type="search"
            class="input comp-search"
            aria-label="Rechercher une compétition"
            placeholder="Filtrer par nom ou date…"
            bind:value={search}
          />
        {/if}
      </div>
    {/if}
  </div>

  {#if loading}
    <p class="field__hint">Chargement…</p>
  {:else if !overview || allCompetitions.length === 0}
    <p class="field__hint">Aucune compétition pour le moment.</p>
  {:else if visibleCompetitions.length === 0}
    <p class="field__hint">Aucune compétition ne correspond à ce filtre.</p>
  {:else}
    <div class="comp-list">
      {#each visibleCompetitions as comp (comp.code)}
        <div class="comp-item">
          <div class="comp-item__header">
            <button
              type="button"
              class="comp-item__toggle"
              aria-expanded={isExpanded(comp.code)}
              onclick={() => toggleExpand(comp.code)}
            >
              <span class={["comp-item__chevron", isExpanded(comp.code) && "comp-item__chevron--open"]}>
                <Icon name="chevron-right" size={16} />
              </span>

              <div class="comp-item__info">
                <div class="comp-item__title-row">
                  <span class={["comp-item__code", comp.isDeleted && "comp-item__code--deleted"]}>
                    {comp.code}
                  </span>
                  {#if syncBadge(comp.state).isAlert}
                    <span class={["badge", syncBadge(comp.state).cls]}>
                      <span class="badge__dot"></span>
                      {syncBadge(comp.state).label}
                    </span>
                  {:else}
                    <span class="status-dot-item status-dot-item--muted">
                      <span class={["status-dot", `status-dot--${syncBadge(comp.state).dotTone}`]}></span>
                      <span>{syncBadge(comp.state).label}</span>
                    </span>
                  {/if}
                </div>

                <div class="comp-item__meta tabular">
                  {#if comp.state === "db-only"}
                    Présente dans Ianseo — pas encore enregistrée sur le disque
                  {:else if comp.isDeleted}
                    Archivée{comp.modifiedLabel ? ` (${comp.modifiedLabel})` : ""}{comp.sizeDisplay
                      ? ` · ${comp.sizeDisplay}`
                      : ""}
                  {:else}
                    {#if comp.modifiedLabel}
                      Dernier fichier : {comp.modifiedLabel}
                    {:else}
                      Dans Ianseo
                    {/if}
                    {#if comp.sizeDisplay}
                      · {comp.sizeDisplay}
                    {/if}
                  {/if}
                </div>
              </div>
            </button>

            <div class="comp-item__actions">
              {#if comp.needsSave && overview.containerRunning}
                <button
                  type="button"
                  class="btn btn-primary btn--sm"
                  disabled={isBusy}
                  onclick={(e) => {
                    e.stopPropagation();
                    handleExport(comp.code);
                  }}
                >
                  <Icon name="download" size={14} />
                  <span>{savingCode === comp.code ? "Sauvegarde…" : "Sauvegarder"}</span>
                </button>
              {/if}

              <span class="comp-count-text tabular">
                {#if comp.snapshots.length === 0}
                  0 version
                {:else if comp.snapshots.length === 1}
                  1 version
                {:else}
                  {comp.snapshots.length} versions
                {/if}
              </span>
            </div>
          </div>

          {#if isExpanded(comp.code)}
            <div class="comp-item__body">
              {#if comp.snapshots.length === 0}
                <p class="field__hint">
                  {#if comp.state === "db-only"}
                    Aucune sauvegarde pour le moment. Cliquez sur « Sauvegarder » pour créer la
                    première copie maintenant.
                  {:else}
                    Aucune ancienne version conservée dans l’historique pour cette compétition.
                  {/if}
                </p>
              {:else}
                <div class="comp-item__body-head">
                  <span>Anciennes sauvegardes de <strong class="mono">{comp.code}</strong></span>
                  <span>Une copie de sécurité de l’état actuel est toujours créée avant restauration.</span>
                </div>

                <div class="comp-snapshot-list">
                  {#each comp.snapshots.slice(0, snapshotLimitFor(comp.code)) as snap (snap.category + ":" + snap.file.fileName)}
                    <div class="comp-snapshot-row" title={snap.file.fileName}>
                      <div class="comp-snapshot-row__main">
                        <div class="comp-snapshot-row__meta">
                          <strong class="tabular" style="font-size: 0.85rem;">
                            {snap.dateLabel}
                          </strong>
                          <span class={["snapshot-tag", snap.tagCls]}>
                            · {snap.tag}
                          </span>
                          <span class="field__hint tabular" style="font-size: 0.78rem;">
                            · {formatSize(snap.file.sizeBytes)}
                          </span>
                        </div>

                        <button
                          type="button"
                          class="btn btn-secondary btn--sm"
                          disabled={isBusy}
                          aria-label={`Restaurer ${comp.code} (${snap.dateLabel})`}
                          onclick={() =>
                            (pendingRestore = {
                              code: comp.code,
                              category: snap.category,
                              fileName: snap.file.fileName,
                              label: `${comp.code} du ${snap.dateLabel}`,
                            })}
                        >
                          <Icon name="restart" size={14} />
                          <span>Restaurer</span>
                        </button>
                      </div>

                      {#if pendingRestore?.category === snap.category && pendingRestore?.fileName === snap.file.fileName}
                        <div class="comp-snapshot-row__confirm">
                          <span style="font-size: 0.84rem;">
                            Restaurer <strong>{pendingRestore?.label}</strong> ?
                          </span>
                          <div class="actions-row">
                            <button
                              type="button"
                              class="btn btn-primary btn--sm"
                              disabled={isBusy}
                              onclick={executeRestore}
                            >
                              Confirmer
                            </button>
                            <button
                              type="button"
                              class="btn btn-secondary btn--sm"
                              disabled={isBusy}
                              onclick={() => (pendingRestore = null)}
                            >
                              Annuler
                            </button>
                          </div>
                        </div>
                      {/if}
                    </div>
                  {/each}
                </div>

                {#if comp.snapshots.length > snapshotLimitFor(comp.code)}
                  <div>
                    <button
                      type="button"
                      class="btn btn-secondary btn--sm"
                      onclick={() => showMoreSnapshots(comp.code)}
                    >
                      Afficher plus ({comp.snapshots.length - snapshotLimitFor(comp.code)})
                    </button>
                  </div>
                {/if}
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {/if}

  <!-- Nettoyage RGPD discret en pied de carte -->
  <div class="comp-footer">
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
    <div class="confirm-drawer confirm-drawer--danger" style="margin-bottom: 0;">
      <p style="font-size: 0.85rem; margin-bottom: 8px;">
        Supprimer définitivement l’historique et les archives ? Les compétitions actuelles restent
        intactes.
      </p>
      <div class="actions-row">
        <button type="button" class="btn btn-danger btn--sm" disabled={isBusy} onclick={executePurge}>
          Confirmer
        </button>
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          disabled={isBusy}
          onclick={() => (confirmPurge = false)}
        >
          Annuler
        </button>
      </div>
    </div>
  {/if}
</section>
