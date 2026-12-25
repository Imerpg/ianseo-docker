export type ToastTone = "info" | "warning" | "success";

export interface ToastItem {
  id: number;
  tone: ToastTone;
  title?: string;
  message: string;
  actionLabel?: string;
  onAction?: () => void;
  persistent?: boolean;
}

export interface ToastInput {
  tone: ToastTone;
  title?: string;
  message: string;
  actionLabel?: string;
  onAction?: () => void;
  persistent?: boolean;
  durationMs?: number;
}

let nextId = 1;
const timers = new Map<number, number>();
let items = $state<ToastItem[]>([]);

export function getToasts(): ToastItem[] {
  return items;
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

  const id = nextId++;
  const toast: ToastItem = {
    id,
    tone: input.tone,
    title: input.title,
    message: input.message,
    actionLabel: input.actionLabel,
    onAction: input.onAction,
    persistent: input.persistent,
  };
  items = [...items.slice(-4), toast];

  if (!input.persistent) {
    const delay = input.durationMs ?? 5500;
    const timer = window.setTimeout(() => {
      dismissToast(id);
    }, delay);
    timers.set(id, timer);
  }
  return id;
}
