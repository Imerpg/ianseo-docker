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
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";
  import { pushToast } from "../lib/toasts.svelte";
  import { levelLabel, serviceLabel } from "../lib/format";

  interface Props {
    snapshot: DashboardSnapshot;
    embedded?: boolean;
  }

  let { snapshot, embedded = false }: Props = $props();

  let entries = $state<LogEntry[]>([]);
  let serviceFilter = $state<"all" | "web" | "db">("all");
  let levelFilter = $state<"all" | "warn" | "error">("all");
  let searchQuery = $state("");
  let paused = $state(false);
  let streaming = $state(false);
  let error = $state<AppError | null>(null);
  let copied = $state(false);
  let exporting = $state(false);

  let viewportEl: HTMLDivElement | null = $state(null);

  const MAX_RENDERED_LINES = 1500;
  const MAX_BUFFERED_ENTRIES = 5000;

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
  const hasActiveFilter = $derived(
    serviceFilter !== "all" || levelFilter !== "all" || searchQuery.trim().length > 0,
  );

  async function scrollToBottom() {
    if (paused || !viewportEl) return;
    await tick();
    if (viewportEl) {
      viewportEl.scrollTop = viewportEl.scrollHeight;
    }
  }

  async function connectStream() {
    error = null;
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
    let pendingQueue: LogEntry[] = [];
    let rafId: number | null = null;

    const flushLogs = () => {
      rafId = null;
      if (pendingQueue.length === 0) return;
      const batch = pendingQueue;
      pendingQueue = [];
      const combined = entries.concat(batch);
      entries =
        combined.length > MAX_BUFFERED_ENTRIES
          ? combined.slice(combined.length - MAX_BUFFERED_ENTRIES)
          : combined;
      scrollToBottom();
    };

    (async () => {
      unlisten = await onLogEntry((entry) => {
        pendingQueue.push(entry);
        if (rafId === null) {
          rafId = window.requestAnimationFrame(flushLogs);
        }
      });
      await connectStream();
    })();

    return () => {
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      unlisten?.();
      stopLogStream().catch(() => {});
    };
  });

  async function handleClear() {
    await clearBufferedLogs();
    entries = [];
  }

  function formatEntryLine(entry: LogEntry): string {
    const ts = entry.timestamp ? entry.timestamp.slice(11, 19) : "--:--:--";
    const svc = serviceLabel(entry.service);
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
      pushToast({
        tone: "warning",
        message: "Impossible de copier les journaux dans le presse-papiers.",
      });
    }
  }

  async function handleExportReport() {
    error = null;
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
      pushToast({
        tone: "success",
        title: "Rapport d’aide enregistré",
        message: `${savedPath} (mots de passe masqués).`,
      });
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      exporting = false;
    }
  }
</script>

<!-- En-tête harmonisé (style Sauvegardes / Mise à jour) -->
<section class="card">
  <div class="page-head">
    <div class="title-row">
      <h1 style="font-size: 1.35rem;">{embedded ? "Journaux" : "Journaux en direct"}</h1>
      <InfoTip
        label="Aide : Journaux"
        text="Flux en direct du serveur Ianseo et de la base de données MySQL. Les mots de passe sont automatiquement masqués dans l’affichage et dans le rapport exporté."
      />
    </div>

    <div class="page-head__meta">
      <span class="status-dot-item status-dot-item--muted">
        <span
          class={[
            "status-dot",
            streaming && !paused
              ? "status-dot--healthy status-dot--pulse"
              : paused
                ? "status-dot--busy"
                : "status-dot--stopped",
          ]}
        ></span>
        <span>
          {#if !streaming}
            Déconnecté
          {:else if paused}
            En pause
          {:else}
            En direct
          {/if}
        </span>
      </span>

      <button
        type="button"
        class="btn btn-primary btn--sm"
        disabled={exporting}
        onclick={handleExportReport}
      >
        <Icon name="download" size={14} />
        <span>{exporting ? "Export…" : "Exporter un rapport (.txt)"}</span>
      </button>
    </div>
  </div>
</section>

{#if error}
  <div class="stack-gap">
    <ErrorCard {error} onRetry={connectStream} />
  </div>
{/if}

<!-- Carte console + filtres -->
<section class="card stack-gap">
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
        Serveur
      </button>
      <button
        type="button"
        aria-pressed={serviceFilter === "db"}
        class={["filter-pill", serviceFilter === "db" && "filter-pill--active"]}
        onclick={() => (serviceFilter = "db")}
      >
        Base SQL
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
        Alertes ({warnCount + errorCount})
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

    <div class="activity-search" style="flex: 1; min-width: 190px;">
      <Icon name="search" size={14} />
      <input
        type="search"
        class="activity-search__input"
        aria-label="Rechercher dans les journaux"
        placeholder="Rechercher un mot-clé…"
        bind:value={searchQuery}
      />
      {#if searchQuery}
        <button
          type="button"
          class="sonner-toast__close"
          style="width: 22px; height: 22px;"
          aria-label="Effacer la recherche"
          onclick={() => (searchQuery = "")}
        >
          <Icon name="x" size={12} />
        </button>
      {/if}
    </div>
  </div>

  <!-- Cadre console unifié -->
  <div class="console-frame">
    <div class="console-bar">
      <div class="console-bar__meta">
        <Icon name="terminal" size={14} />
        <span class="tabular">
          {#if hasActiveFilter}
            {filteredEntries.length} / {entries.length} lignes
          {:else}
            {entries.length} {entries.length > 1 ? "lignes" : "ligne"}
          {/if}
        </span>
        {#if filteredEntries.length > MAX_RENDERED_LINES}
          <span style="color: #94a3b8; font-size: 0.74rem;">
            ({MAX_RENDERED_LINES} plus récentes affichées)
          </span>
        {/if}
      </div>

      <div class="actions-row" style="gap: 6px;">
        <button
          type="button"
          class={["console-bar__btn", paused && "console-bar__btn--active"]}
          onclick={() => {
            paused = !paused;
            if (!paused) scrollToBottom();
          }}
        >
          <Icon name={paused ? "play" : "pause"} size={13} />
          <span>{paused ? "Reprendre" : "Pause"}</span>
        </button>

        <button type="button" class="console-bar__btn" onclick={connectStream}>
          <Icon name="refresh" size={13} />
          <span>Reconnecter</span>
        </button>

        <button
          type="button"
          class="console-bar__btn"
          disabled={filteredEntries.length === 0}
          onclick={handleCopy}
        >
          <Icon name={copied ? "check" : "copy"} size={13} />
          <span>{copied ? "Copié" : "Copier"}</span>
        </button>

        <button
          type="button"
          class="console-bar__btn"
          disabled={entries.length === 0}
          onclick={handleClear}
        >
          <Icon name="trash" size={13} />
          <span>Vider</span>
        </button>
      </div>
    </div>

    <div class="log-viewport" bind:this={viewportEl}>
      {#if visibleEntries.length === 0}
        <div class="log-empty">
          {#if entries.length === 0}
            {snapshot.lifecycle === "stopped"
              ? "Serveur arrêté — démarrez Ianseo depuis l’Accueil pour voir le flux en direct."
              : "En attente de journaux…"}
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
              {serviceLabel(entry.service)}
            </span>
            <span class={["log-lvl", `log-lvl--${entry.level}`]}>
              {levelLabel(entry.level)}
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
</section>
