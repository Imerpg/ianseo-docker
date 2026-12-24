<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    clearBufferedLogs,
    exportDiagnosticReport,
    getBufferedLogs,
    onLogEntry,
    pickSaveDiagnosticPath,
    startLogStream,
    stopLogStream,
  } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type DashboardSnapshot,
    type LogEntry,
    type LogLevel,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";

  interface Props {
    snapshot: DashboardSnapshot;
  }

  let { snapshot }: Props = $props();

  let entries = $state<LogEntry[]>([]);
  let serviceFilter = $state<"all" | "web" | "db">("all");
  let levelFilter = $state<"all" | "warn" | "error">("all");
  let searchQuery = $state("");
  let paused = $state(false);
  let streaming = $state(false);
  let error = $state<AppError | null>(null);
  let infoMessage = $state<string | null>(null);
  let copied = $state(false);
  let exporting = $state(false);

  let viewportEl: HTMLDivElement | null = $state(null);

  const MAX_RENDERED_LINES = 1500;

  function matchesLevel(level: LogLevel, filter: "all" | "warn" | "error"): boolean {
    if (filter === "error") return level === "error";
    if (filter === "warn") return level === "error" || level === "warn";
    return true;
  }

  const filteredEntries = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    return entries.filter((entry) => {
      if (serviceFilter !== "all" && entry.service !== serviceFilter) return false;
      if (!matchesLevel(entry.level, levelFilter)) return false;
      if (q) {
        const hay = `${entry.context ?? ""} ${entry.message} ${entry.raw}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  });

  const visibleEntries = $derived(
    filteredEntries.length > MAX_RENDERED_LINES
      ? filteredEntries.slice(filteredEntries.length - MAX_RENDERED_LINES)
      : filteredEntries,
  );

  const errorCount = $derived(entries.filter((e) => e.level === "error").length);
  const warnCount = $derived(entries.filter((e) => e.level === "warn").length);

  async function scrollToBottom() {
    if (paused || !viewportEl) return;
    await tick();
    if (viewportEl) {
      viewportEl.scrollTop = viewportEl.scrollHeight;
    }
  }

  async function connectStream() {
    error = null;
    infoMessage = null;
    try {
      entries = [];
      await startLogStream();
      streaming = true;
    } catch (e) {
      streaming = false;
      error = normalizeAppError(e);
      try {
        entries = await getBufferedLogs();
      } catch {
        // Ignore buffer read error
      }
    }
  }

  onMount(() => {
    let unlisten: (() => void) | undefined;

    (async () => {
      unlisten = await onLogEntry((entry) => {
        const next = entries.length >= 5000 ? [...entries.slice(-4999), entry] : [...entries, entry];
        entries = next;
        scrollToBottom();
      });
      await connectStream();
    })();

    return () => {
      unlisten?.();
      stopLogStream().catch(() => {});
    };
  });

  async function handleClear() {
    await clearBufferedLogs();
    entries = [];
    infoMessage = null;
  }

  function formatEntryLine(entry: LogEntry): string {
    const ts = entry.timestamp ? entry.timestamp.slice(11, 19) : "--:--:--";
    const svc = entry.service === "web" ? "Serveur" : entry.service === "db" ? "Base" : "Système";
    const ctx = entry.context ? `${entry.context}: ` : "";
    return `[${ts}] [${svc}] [${entry.level.toUpperCase()}] ${ctx}${entry.message}`;
  }

  async function handleCopy() {
    const text = filteredEntries.map(formatEntryLine).join("\n");
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      // Ignore clipboard failures
    }
  }

  async function handleExportReport() {
    error = null;
    infoMessage = null;
    const stamp = new Date().toISOString().slice(0, 16).replace(/[:T]/g, "-");
    const targetPath = await pickSaveDiagnosticPath(`diagnostic-ianseo-${stamp}.txt`);
    if (!targetPath) return;

    exporting = true;
    try {
      const savedPath = await exportDiagnosticReport(
        targetPath,
        serviceFilter,
        levelFilter,
        searchQuery.trim() || null,
      );
      infoMessage = `Rapport d’aide enregistré dans ${savedPath} (tous les mots de passe ont été masqués).`;
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      exporting = false;
    }
  }

  function serviceBadgeText(service: string): string {
    if (service === "web") return "Serveur";
    if (service === "db") return "Base";
    return "Système";
  }

  function levelBadgeText(level: LogLevel): string {
    switch (level) {
      case "error":
        return "ERREUR";
      case "warn":
        return "ALERTE";
      case "ok":
        return "OK";
      case "info":
        return "INFO";
      default:
        return "LOG";
    }
  }
</script>

<div class="card">
  <div
    style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; flex-wrap: wrap; margin-bottom: 16px;"
  >
    <div>
      <div style="display: flex; align-items: center; gap: 10px; flex-wrap: wrap;">
        <h1 style="font-size: 1.45rem;">Journaux en direct</h1>
        <span class={["badge", streaming && !paused ? "badge--healthy" : "badge--stopped"]}>
          <span class="badge__dot"></span>
          {#if !streaming}
            Déconnecté
          {:else if paused}
            Défilement en pause
          {:else}
            En direct
          {/if}
        </span>
      </div>
      <p class="field__hint" style="margin-top: 4px;">
        Suivez l’activité du serveur Ianseo et de la base de données. Les mots de passe sont
        automatiquement masqués.
      </p>
    </div>

    <div class="actions-row">
      <button
        type="button"
        class="btn btn-primary"
        disabled={exporting}
        onclick={handleExportReport}
      >
        {exporting ? "Export…" : "Exporter un rapport d’aide (.txt)"}
      </button>
    </div>
  </div>

  {#if error}
    <div style="margin-bottom: 14px;">
      <ErrorCard {error} onRetry={connectStream} />
    </div>
  {/if}

  {#if infoMessage}
    <div class="alert-success" style="margin-bottom: 14px;" role="status">
      {infoMessage}
    </div>
  {/if}

  {#if snapshot.lifecycle === "stopped"}
    <div class="alert-info" style="margin-bottom: 14px;">
      Le serveur Ianseo est actuellement arrêté. Les derniers journaux disponibles (s’il y en a)
      s’affichent ci-dessous ; démarrez Ianseo depuis le tableau de bord pour voir le flux en direct.
    </div>
  {/if}

  <!-- Filters bar -->
  <div class="logs-toolbar">
    <div class="filter-group" role="group" aria-label="Filtrer par composant">
      <button
        type="button"
        aria-pressed={serviceFilter === "all"}
        class={["filter-pill", serviceFilter === "all" && "filter-pill--active"]}
        onclick={() => (serviceFilter = "all")}
      >
        Tous ({entries.length})
      </button>
      <button
        type="button"
        aria-pressed={serviceFilter === "web"}
        class={["filter-pill", serviceFilter === "web" && "filter-pill--active"]}
        onclick={() => (serviceFilter = "web")}
      >
        Serveur Ianseo
      </button>
      <button
        type="button"
        aria-pressed={serviceFilter === "db"}
        class={["filter-pill", serviceFilter === "db" && "filter-pill--active"]}
        onclick={() => (serviceFilter = "db")}
      >
        Base de données
      </button>
    </div>

    <div class="filter-group" role="group" aria-label="Filtrer par gravité">
      <button
        type="button"
        aria-pressed={levelFilter === "all"}
        class={["filter-pill", levelFilter === "all" && "filter-pill--active"]}
        onclick={() => (levelFilter = "all")}
      >
        Tout
      </button>
      <button
        type="button"
        aria-pressed={levelFilter === "warn"}
        class={["filter-pill", levelFilter === "warn" && "filter-pill--active"]}
        onclick={() => (levelFilter = "warn")}
      >
        Alertes et erreurs ({warnCount + errorCount})
      </button>
      <button
        type="button"
        aria-pressed={levelFilter === "error"}
        class={["filter-pill", levelFilter === "error" && "filter-pill--active"]}
        onclick={() => (levelFilter = "error")}
      >
        Erreurs ({errorCount})
      </button>
    </div>

    <input
      type="search"
      class="input"
      style="flex: 1; min-width: 200px; padding: 7px 12px;"
      aria-label="Rechercher dans les journaux"
      placeholder="Rechercher un mot-clé…"
      bind:value={searchQuery}
    />
  </div>

  <!-- Secondary controls -->
  <div
    style="display: flex; justify-content: space-between; align-items: center; gap: 10px; flex-wrap: wrap; margin-bottom: 10px;"
  >
    <span class="field__hint">
      {filteredEntries.length} ligne(s) affichée(s)
      {#if filteredEntries.length > MAX_RENDERED_LINES}
        (les {MAX_RENDERED_LINES} plus récentes sont affichées — tout est inclus dans l’export)
      {/if}
    </span>

    <div class="actions-row">
      <button
        type="button"
        class="btn btn-secondary"
        style="padding: 6px 12px; font-size: 0.85rem;"
        onclick={() => {
          paused = !paused;
          if (!paused) scrollToBottom();
        }}
      >
        {paused ? "Reprendre le défilement" : "Mettre en pause"}
      </button>
      <button
        type="button"
        class="btn btn-secondary"
        style="padding: 6px 12px; font-size: 0.85rem;"
        onclick={connectStream}
      >
        Reconnecter
      </button>
      <button
        type="button"
        class="btn btn-secondary"
        style="padding: 6px 12px; font-size: 0.85rem;"
        disabled={filteredEntries.length === 0}
        onclick={handleCopy}
      >
        {copied ? "Copié ✓" : "Copier"}
      </button>
      <button
        type="button"
        class="btn btn-secondary"
        style="padding: 6px 12px; font-size: 0.85rem;"
        disabled={entries.length === 0}
        onclick={handleClear}
      >
        Vider
      </button>
    </div>
  </div>

  <!-- Log console viewport -->
  <div class="log-viewport" bind:this={viewportEl}>
    {#if visibleEntries.length === 0}
      <div class="log-empty">
        {#if entries.length === 0}
          En attente de journaux…
        {:else}
          Aucune ligne ne correspond à vos filtres actuels.
        {/if}
      </div>
    {:else}
      {#each visibleEntries as entry (entry.id)}
        <div class={["log-row", `log-row--${entry.level}`]}>
          <span class="log-ts">
            {entry.timestamp ? entry.timestamp.slice(11, 19) : "--:--:--"}
          </span>
          <span class={["log-svc", `log-svc--${entry.service}`]}>
            {serviceBadgeText(entry.service)}
          </span>
          <span class={["log-lvl", `log-lvl--${entry.level}`]}>
            {levelBadgeText(entry.level)}
          </span>
          <span class="log-msg">
            {#if entry.context}
              <strong class="log-ctx">{entry.context}:</strong>
            {/if}
            {entry.message}
          </span>
        </div>
      {/each}
    {/if}
  </div>
</div>
