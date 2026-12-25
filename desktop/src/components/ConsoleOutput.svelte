<script lang="ts">
  import type { LogLevel } from "../lib/types";

  interface Props {
    lines?: string[];
    text?: string | null;
    maxHeight?: string;
    follow?: boolean;
    defaultService?: "web" | "db" | "other";
    emptyText?: string;
  }

  let {
    lines,
    text = null,
    maxHeight = "220px",
    follow = false,
    defaultService = "other",
    emptyText = "Aucune sortie pour le moment.",
  }: Props = $props();

  type ServiceKind = "web" | "db" | "other";

  interface ParsedConsoleRow {
    index: number;
    ts: string | null;
    service: ServiceKind;
    level: LogLevel;
    context: string | null;
    message: string;
  }

  let viewportEl = $state<HTMLDivElement | null>(null);

  const ANSI_RE = /\x1b\[[0-9;?]*[A-Za-z]/g;

  function serviceLabel(service: ServiceKind): string {
    if (service === "web") return "Serveur";
    if (service === "db") return "Base";
    return "Système";
  }

  function levelLabel(level: LogLevel): string {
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

  function parseRawLine(raw: string, index: number, fallbackSvc: ServiceKind): ParsedConsoleRow {
    let line = raw.replace(ANSI_RE, "").replace(/\r$/, "");
    let ts: string | null = null;
    let service: ServiceKind = fallbackSvc;
    let level: LogLevel = "other";
    let context: string | null = null;

    // 1. Optional Docker Compose prefix: "web-1  | ..." or "ianseo-db-1 | ..."
    const composeMatch = line.match(/^([a-z0-9_.-]+)\s*\|\s*(.*)$/i);
    if (composeMatch) {
      const svcRaw = composeMatch[1].toLowerCase();
      if (svcRaw.includes("web") || svcRaw.includes("apache") || svcRaw.includes("ianseo")) {
        service = "web";
      } else if (svcRaw.includes("db") || svcRaw.includes("mysql") || svcRaw.includes("mariadb")) {
        service = "db";
      }
      line = composeMatch[2];
    }

    // 2. Optional leading timestamp: ISO-8601 ("2026-12-25T10:07:42Z") or "[HH:MM:SS]" / "HH:MM:SS"
    const isoMatch = line.match(
      /^(\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?Z?)\s+(.*)$/,
    );
    if (isoMatch) {
      ts = isoMatch[1].slice(11, 19);
      line = isoMatch[2];
    } else {
      const hmsMatch = line.match(/^\[?(\d{2}:\d{2}:\d{2})\]?\s+(.*)$/);
      if (hmsMatch) {
        ts = hmsMatch[1];
        line = hmsMatch[2];
      }
    }

    // 3. Optional explicit level tag: "[ERROR]", "[WARN]", "[OK]", "[INFO]", "[LOG]"
    const tagMatch = line.match(/^\[(ERROR|ERREUR|WARN|WARNING|ALERTE|OK|INFO|LOG)\]\s*(.*)$/i);
    if (tagMatch) {
      const tag = tagMatch[1].toUpperCase();
      if (tag === "ERROR" || tag === "ERREUR") level = "error";
      else if (tag === "WARN" || tag === "WARNING" || tag === "ALERTE") level = "warn";
      else if (tag === "OK") level = "ok";
      else if (tag === "INFO") level = "info";
      else level = "other";
      line = tagMatch[2];
    }

    // 4. Optional context prefix: "ianseo_backup: ..." or "main (backup): ..." or "doUpdate: ..."
    const ctxMatch = line.match(/^([A-Za-z0-9_./-]+(?:\s*\([^)]{1,40}\))?):\s+(.*)$/);
    if (ctxMatch && !ctxMatch[1].startsWith("http")) {
      context = ctxMatch[1];
      line = ctxMatch[2];
    }

    // 5. Infer level from content when no explicit tag was present
    if (level === "other") {
      const lower = `${context ?? ""} ${line}`.toLowerCase();
      if (
        lower.includes("error") ||
        lower.includes("erreur") ||
        lower.includes("fatal") ||
        lower.includes("failed") ||
        lower.includes("échec") ||
        lower.includes("unknown option") ||
        lower.includes("cannot ") ||
        lower.includes("denied")
      ) {
        level = "error";
      } else if (
        lower.includes("warn") ||
        lower.includes("alerte") ||
        lower.includes("timeout") ||
        lower.includes("retry")
      ) {
        level = "warn";
      } else if (
        lower.includes("healthy") ||
        lower.includes("is ready") ||
        lower.includes("started") ||
        lower.includes("done") ||
        lower.includes("✓")
      ) {
        level = "ok";
      } else if (
        line.startsWith("=>") ||
        lower.includes("building") ||
        lower.includes("pulling") ||
        lower.includes("creating") ||
        lower.includes("starting") ||
        lower.includes("waiting") ||
        lower.includes("checking")
      ) {
        level = "info";
      }
    }

    return {
      index,
      ts,
      service,
      level,
      context,
      message: line,
    };
  }

  const parsedRows = $derived.by((): ParsedConsoleRow[] => {
    const rawList =
      lines !== undefined
        ? lines
        : (text ?? "")
            .split("\n")
            .map((l) => l.replace(/\r$/, ""));

    // Drop leading/trailing empty lines while keeping inner non-empty lines
    const nonEmpty = rawList.filter((l) => l.trim().length > 0);
    return nonEmpty.map((raw, idx) => parseRawLine(raw, idx, defaultService));
  });

  const hasAnyTimestamp = $derived(parsedRows.some((r) => r.ts !== null));

  $effect(() => {
    const count = parsedRows.length;
    if (follow && count > 0 && viewportEl) {
      queueMicrotask(() => {
        if (viewportEl) {
          viewportEl.scrollTop = viewportEl.scrollHeight;
        }
      });
    }
  });
</script>

<div
  class="log-viewport log-viewport--embedded"
  style="max-height: {maxHeight};"
  bind:this={viewportEl}
>
  {#if parsedRows.length === 0}
    <div class="log-empty log-empty--compact">{emptyText}</div>
  {:else}
    {#each parsedRows as row (row.index)}
      <div class={["log-row", `log-row--${row.level}`]}>
        {#if hasAnyTimestamp}
          <span class="log-ts">{row.ts ?? "--:--:--"}</span>
        {/if}
        <span class={["log-svc", `log-svc--${row.service}`]}>
          {serviceLabel(row.service)}
        </span>
        <span class={["log-lvl", `log-lvl--${row.level}`]}>
          {levelLabel(row.level)}
        </span>
        <span class="log-msg">
          {#if row.context}
            <strong class="log-ctx">{row.context}:</strong>
          {/if}
          {row.message}
        </span>
      </div>
    {/each}
  {/if}
</div>
