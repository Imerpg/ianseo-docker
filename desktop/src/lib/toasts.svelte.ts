export type ToastTone = "info" | "warning" | "success";

export interface ToastItem {
  id: number;
  tone: ToastTone;
  title?: string;
  message: string;
  actionLabel?: string;
  onAction?: (id: number) => void;
  persistent?: boolean;
}

export interface ToastInput {
  tone: ToastTone;
  title?: string;
  message: string;
  actionLabel?: string;
  onAction?: (id: number) => void;
  persistent?: boolean;
  durationMs?: number;
  details?: string[];
}

export interface ToastHistoryEntry {
  id: number;
  tone: ToastTone;
  title?: string;
  message: string;
  timestamp: number;
  details?: string[];
  read: boolean;
}

export interface RecordNotificationInput {
  tone: ToastTone;
  title?: string;
  message: string;
  details?: string[];
}

const HISTORY_STORAGE_KEY = "ianseo-docker-toast-history";
const MAX_HISTORY_ENTRIES = 50;

function loadInitialHistory(): ToastHistoryEntry[] {
  try {
    const raw = window.localStorage.getItem(HISTORY_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (item): item is ToastHistoryEntry =>
          item &&
          typeof item === "object" &&
          typeof item.id === "number" &&
          typeof item.message === "string" &&
          typeof item.timestamp === "number",
      )
      .slice(0, MAX_HISTORY_ENTRIES)
      .map((item) => ({
        ...item,
        read: true,
      }));
  } catch {
    return [];
  }
}

function persistHistory(entries: ToastHistoryEntry[]): void {
  try {
    window.localStorage.setItem(
      HISTORY_STORAGE_KEY,
      JSON.stringify(entries.slice(0, MAX_HISTORY_ENTRIES)),
    );
  } catch {
    // Ignore storage errors
  }
}

const initialHistory = typeof window !== "undefined" ? loadInitialHistory() : [];
let nextId = initialHistory.reduce((max, item) => Math.max(max, item.id), 0) + 1;
const timers = new Map<number, number>();
let items = $state<ToastItem[]>([]);
let history = $state<ToastHistoryEntry[]>(initialHistory);

export function getToasts(): ToastItem[] {
  return items;
}

export function getToastHistory(): ToastHistoryEntry[] {
  return history;
}

export function getUnreadHistoryCount(): number {
  let count = 0;
  for (const entry of history) {
    if (!entry.read) count += 1;
  }
  return count;
}

export function markHistoryRead(): void {
  if (!history.some((e) => !e.read)) return;
  history = history.map((entry) => (entry.read ? entry : { ...entry, read: true }));
  persistHistory(history);
}

export function clearToastHistory(): void {
  history = [];
  persistHistory(history);
}

export function recordNotification(input: RecordNotificationInput): number {
  const id = nextId++;
  const trimmedDetails =
    input.details && input.details.length > 0 ? input.details.slice(-40) : undefined;
  const entry: ToastHistoryEntry = {
    id,
    tone: input.tone,
    title: input.title,
    message: input.message,
    timestamp: Date.now(),
    details: trimmedDetails,
    read: false,
  };
  history = [entry, ...history].slice(0, MAX_HISTORY_ENTRIES);
  persistHistory(history);
  return id;
}

export function dismissToast(id: number): void {
  const timer = timers.get(id);
  if (timer !== undefined) {
    window.clearTimeout(timer);
    timers.delete(id);
  }
  items = items.filter((t) => t.id !== id);
}

export function pushToast(input: ToastInput): number {
  const existing = items.find(
    (t) =>
      t.tone === input.tone &&
      (t.title ?? "") === (input.title ?? "") &&
      t.message === input.message,
  );
  if (existing) {
    dismissToast(existing.id);
  }

  const id = recordNotification({
    tone: input.tone,
    title: input.title,
    message: input.message,
    details: input.details,
  });

  const toast: ToastItem = {
    id,
    tone: input.tone,
    title: input.title,
    message: input.message,
    actionLabel: input.actionLabel,
    onAction: input.onAction,
    persistent: input.persistent,
  };
  items = [...items.slice(-3), toast];

  if (!input.persistent) {
    const delay = input.durationMs ?? 4500;
    const timer = window.setTimeout(() => {
      dismissToast(id);
    }, delay);
    timers.set(id, timer);
  }
  return id;
}
