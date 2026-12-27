import type { LogLevel } from "./types.ts";

export type ConsoleServiceKind = "web" | "db" | "other";

export interface ParsedConsoleRow {
  index: number;
  ts: string | null;
  service: ConsoleServiceKind;
  level: LogLevel;
  context: string | null;
  message: string;
}

const ANSI_RE = /\x1b\[[0-9;?]*[A-Za-z]/g;

function inferServiceFromName(raw: string): ConsoleServiceKind | null {
  const lower = raw.toLowerCase();
  if (lower.includes("web") || lower.includes("apache") || lower.includes("ianseo-web")) {
    return "web";
  }
  if (lower.includes("db") || lower.includes("mysql") || lower.includes("mariadb")) {
    return "db";
  }
  return null;
}

export function parseConsoleLine(
  raw: string,
  index: number,
  fallbackSvc: ConsoleServiceKind = "other",
): ParsedConsoleRow {
  let line = raw.replace(ANSI_RE, "").replace(/\r$/, "").trimEnd();
  let ts: string | null = null;
  let service: ConsoleServiceKind = fallbackSvc;
  let level: LogLevel = "other";
  let context: string | null = null;

  // 1. Optional Docker Compose stream prefix: "web-1  | ..." or "ianseo-db-1 | ..."
  const composeMatch = line.match(/^([a-z0-9_.-]+)\s*\|\s*(.*)$/i);
  if (composeMatch) {
    service = inferServiceFromName(composeMatch[1]) ?? service;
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

  // 4. Docker BuildKit lines:
  //    "#12 [stage-0  8/11] COPY web/web_prep.sh /usr/local/bin/web_prep.sh"
  //    "#12 CACHED" / "#12 DONE 0.3s" / "#0 building with ..."
  const bkStageMatch = line.match(/^#(\d+)\s+\[([^\]]+)\]\s+(.*)$/);
  if (bkStageMatch) {
    const stepNum = bkStageMatch[1];
    const stageRaw = bkStageMatch[2].replace(/\s+/g, " ").trim();
    const fracMatch = stageRaw.match(/(\d+\/\d+)$/);
    context = fracMatch ? `#${stepNum} · ${fracMatch[1]}` : `#${stepNum} · ${stageRaw}`;
    line = bkStageMatch[3].trim();
    if (level === "other") {
      if (/^(COPY|ADD|RUN|FROM|WORKDIR|ENV|EXPOSE|CMD|ENTRYPOINT|ARG|LABEL)\b/i.test(line)) {
        level = "info";
      } else if (/^(load|transferring|resolve|exporting|naming|unpacking)/i.test(line)) {
        level = "info";
      }
    }
  } else {
    const bkStepMatch = line.match(/^#(\d+)\s+(.*)$/);
    if (bkStepMatch) {
      context = `#${bkStepMatch[1]}`;
      line = bkStepMatch[2].trim();
      if (level === "other") {
        if (/^(CACHED|DONE\b)/i.test(line)) {
          level = "ok";
        } else if (/^ERROR\b/i.test(line)) {
          level = "error";
        } else if (/^(building|writing|exporting|naming|sha256:)/i.test(line)) {
          level = "info";
        }
      }
    }
  }

  // 5. Docker Compose lifecycle status lines: "Container ianseo-web-1  Started"
  const lifecycleMatch = line.match(
    /^(Container|Network|Volume|Image)\s+([^\s]+)\s+(.+)$/i,
  );
  if (lifecycleMatch && !context) {
    const kind = lifecycleMatch[1];
    const target = lifecycleMatch[2];
    const status = lifecycleMatch[3].trim();
    service = inferServiceFromName(target) ?? service;
    context = target;
    line = `${kind} · ${status}`;
    if (level === "other") {
      const lowerStatus = status.toLowerCase();
      if (
        /\b(started|running|healthy|built|created|removed|stopped|recreated)\b/.test(lowerStatus)
      ) {
        level = "ok";
      } else if (
        /\b(starting|creating|building|pulling|stopping|waiting|recreating|removing)\b/.test(
          lowerStatus,
        )
      ) {
        level = "info";
      } else if (/\b(unhealthy|error|failed|exited)\b/.test(lowerStatus)) {
        level = "error";
      }
    }
  }

  // 6. Optional generic context prefix: "ianseo_backup: ..." or "main (backup): ..."
  if (!context) {
    const ctxMatch = line.match(/^([A-Za-z0-9_./-]+(?:\s*\([^)]{1,40}\))?):\s+(.*)$/);
    if (ctxMatch && !ctxMatch[1].startsWith("http")) {
      context = ctxMatch[1];
      line = ctxMatch[2];
    }
  }

  // 7. Infer level from content when no explicit tag or BuildKit status was present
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
      lower.includes("cached") ||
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
