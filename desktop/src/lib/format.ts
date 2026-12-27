import type { LogLevel } from "./types";

/** Format a byte count into localized French units (o, Ko, Mo, Go). */
export function formatSize(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} Go`;
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} Mo`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} Ko`;
  return `${bytes} o`;
}

/** Normalize English unit strings from container CLI output (`KB`, `MB`, `GB`, `B`) into French. */
export function formatSizeDisplay(raw: string | null | undefined): string | null {
  if (!raw || raw === "-") return null;
  return raw
    .replace(/\bGB\b/gi, "Go")
    .replace(/\bMB\b/gi, "Mo")
    .replace(/\bKB\b/gi, "Ko")
    .replace(/\bB\b/g, "o");
}

export function serviceLabel(service: string): string {
  if (service === "web") return "Serveur";
  if (service === "db") return "Base";
  return "Système";
}

export function levelLabel(level: LogLevel): string {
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

/** Prefix a console detail line with `HH:MM:SS` if it does not already carry a timestamp. */
export function prefixTimestamp(line: string, now: Date = new Date()): string {
  const hasTs =
    /^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}/.test(line) ||
    /^\[?\d{2}:\d{2}:\d{2}\]?\s/.test(line);
  if (hasTs) return line;
  return `${now.toTimeString().slice(0, 8)} ${line}`;
}
