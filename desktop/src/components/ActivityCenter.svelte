<script lang="ts">
  import { onMount } from "svelte";
  import { focusTrap } from "../lib/focusTrap";
  import ConsoleOutput from "./ConsoleOutput.svelte";
  import Icon from "./Icon.svelte";
  import {
    clearToastHistory,
    getToastHistory,
    getUnreadHistoryCount,
    markHistoryRead,
    type ToastHistoryEntry,
    type ToastTone,
  } from "../lib/toasts.svelte";
  import type { ActiveOperation, ProgressEvent } from "../lib/types";

  interface Props {
    activeOperation: ActiveOperation | null;
    progress: ProgressEvent | null;
    detailLines: string[];
  }

  let { activeOperation, progress, detailLines }: Props = $props();

  const RECENT_LIMIT = 8;

  type ToneFilter = "all" | ToastTone;

  let open = $state(false);
  let expanded = $state(false);
  let focusedId = $state<number | "live" | null>(null);
  let searchQuery = $state("");
  let toneFilter = $state<ToneFilter>("all");
  let nowTick = $state(Date.now());
  let copiedConsole = $state(false);

  let triggerEl = $state<HTMLButtonElement | null>(null);
  let trayEl = $state<HTMLDivElement | null>(null);

  async function copyConsoleLines(linesToCopy: string[]) {
    if (linesToCopy.length === 0) return;
    try {
      await navigator.clipboard.writeText(linesToCopy.join("\n"));
      copiedConsole = true;
      setTimeout(() => (copiedConsole = false), 1800);
    } catch {
      // Ignore clipboard failure
    }
  }

  const isRunning = $derived(activeOperation !== null);
  const history = $derived(getToastHistory());
  const unreadCount = $derived(getUnreadHistoryCount());
  const recentEntries = $derived(history.slice(0, RECENT_LIMIT));

  const liveLabel = $derived(progress?.label ?? activeOperation?.label ?? "Opération en cours…");
  const livePercent = $derived(progress?.percent ?? null);

  const focusedEntry = $derived(
    typeof focusedId === "number" ? (history.find((e) => e.id === focusedId) ?? null) : null,
  );

  const filteredHistory = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    return history.filter((entry) => {
      if (toneFilter !== "all" && entry.tone !== toneFilter) return false;
      if (!q) return true;
      const hay = `${entry.title ?? ""} ${entry.message}`.toLowerCase();
      return hay.includes(q);
    });
  });

  const groupedHistory = $derived.by(() => {
    const groups: { dayKey: string; label: string; entries: ToastHistoryEntry[] }[] = [];
    const byKey = new Map<string, { dayKey: string; label: string; entries: ToastHistoryEntry[] }>();
    const today = new Date(nowTick);
    const yesterday = new Date(nowTick - 86_400_000);

    for (const entry of filteredHistory) {
      const d = new Date(entry.timestamp);
      const dayKey = `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
      let group = byKey.get(dayKey);
      if (!group) {
        let label: string;
        if (
          d.getFullYear() === today.getFullYear() &&
          d.getMonth() === today.getMonth() &&
          d.getDate() === today.getDate()
        ) {
          label = "Aujourd’hui";
        } else if (
          d.getFullYear() === yesterday.getFullYear() &&
          d.getMonth() === yesterday.getMonth() &&
          d.getDate() === yesterday.getDate()
        ) {
          label = "Hier";
        } else {
          label = new Intl.DateTimeFormat("fr-FR", {
            day: "numeric",
            month: "long",
            ...(d.getFullYear() !== today.getFullYear() ? { year: "numeric" } : {}),
          }).format(d);
        }
        group = { dayKey, label, entries: [] };
        byKey.set(dayKey, group);
        groups.push(group);
      }
      group.entries.push(entry);
    }
    return groups;
  });

  $effect(() => {
    if (focusedId === "live" && !isRunning) {
      focusedId = null;
    }
  });

  $effect(() => {
    if (open && unreadCount > 0) {
      markHistoryRead();
    }
  });

  onMount(() => {
    const interval = window.setInterval(() => {
      if (open) nowTick = Date.now();
    }, 30_000);
    return () => window.clearInterval(interval);
  });

  function toggleTray() {
    if (open) {
      closeAll();
    } else {
      nowTick = Date.now();
      open = true;
      expanded = false;
      focusedId = null;
      markHistoryRead();
    }
  }

  function openInspector() {
    nowTick = Date.now();
    open = true;
    expanded = true;
    markHistoryRead();
  }

  export function openOn(target: number | "live" | null = null) {
    nowTick = Date.now();
    open = true;
    expanded = false;
    focusedId = target;
    markHistoryRead();
  }

  function closeAll() {
    open = false;
    expanded = false;
    focusedId = null;
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && open) {
      if (focusedId !== null) {
        focusedId = null;
      } else {
        closeAll();
      }
    }
  }

  function handleWindowPointerDown(event: PointerEvent) {
    if (!open || expanded) return;
    const target = event.target as Node | null;
    if (!target) return;
    if (trayEl?.contains(target) || triggerEl?.contains(target)) return;
    if (target instanceof Element && target.closest(".toast-stack")) return;
    closeAll();
  }

  function formatRelativeTime(ts: number): string {
    const diffSec = Math.max(0, Math.floor((nowTick - ts) / 1000));
    if (diffSec < 45) return "À l’instant";
    const diffMin = Math.floor(diffSec / 60);
    if (diffMin < 60) return `Il y a ${diffMin} min`;
    const diffHours = Math.floor(diffMin / 60);
    if (diffHours < 24) return `Il y a ${diffHours} h`;
    const diffDays = Math.floor(diffHours / 24);
    if (diffDays === 1) return "Hier";
    return new Intl.DateTimeFormat("fr-FR", {
      day: "numeric",
      month: "short",
    }).format(new Date(ts));
  }

  function formatClockTime(ts: number): string {
    return new Intl.DateTimeFormat("fr-FR", {
      hour: "2-digit",
      minute: "2-digit",
    }).format(new Date(ts));
  }

  function formatFullTimestamp(ts: number): string {
    return new Intl.DateTimeFormat("fr-FR", {
      day: "numeric",
      month: "short",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    }).format(new Date(ts));
  }

  function toneIcon(tone: ToastTone): "check-circle" | "alert" | "info" {
    if (tone === "success") return "check-circle";
    if (tone === "warning") return "alert";
    return "info";
  }

  function toneLabel(tone: ToastTone): string {
    if (tone === "success") return "Terminé";
    if (tone === "warning") return "Attention";
    return "Information";
  }

  function handleClear() {
    clearToastHistory();
    if (typeof focusedId === "number") {
      focusedId = null;
    }
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} onpointerdown={handleWindowPointerDown} />

<!-- Déclencheur compact style Arcane dans la sidebar -->
<div class="activity-anchor">
  <button
    bind:this={triggerEl}
    type="button"
    class={[
      "activity-trigger",
      open && "activity-trigger--open",
      isRunning && "activity-trigger--running",
    ]}
    aria-label={isRunning
      ? "Ouvrir le centre d’activité (opération en cours)"
      : unreadCount > 0
        ? `Ouvrir le centre d’activité (${unreadCount} non ${unreadCount > 1 ? "lues" : "lue"})`
        : "Ouvrir le centre d’activité"}
    aria-haspopup="dialog"
    aria-expanded={open}
    onclick={toggleTray}
  >
    <span class={["activity-trigger__glyph", isRunning && "activity-trigger__glyph--running"]}>
      <Icon name="activity" size={14} />
    </span>
    <span class="activity-trigger__label">Activité</span>
    {#if isRunning}
      <span class="activity-trigger__pill activity-trigger__pill--running">En cours</span>
    {:else if unreadCount > 0}
      <span class="activity-trigger__pill tabular">
        {unreadCount > 9 ? "9+" : unreadCount}
      </span>
    {/if}
  </button>

  <!-- Tiroir flottant ancré à droite de la sidebar (comme ActivityCenterTray d'Arcane) -->
  {#if open && !expanded}
    <div
      bind:this={trayEl}
      class="activity-tray"
      role="dialog"
      aria-label="Centre d’activité"
    >
      <div class="activity-panel-header">
        {#if focusedId !== null}
          <button
            type="button"
            class="icon-btn icon-btn--xs icon-btn--ghost"
            aria-label="Retour à la liste"
            title="Retour"
            onclick={() => (focusedId = null)}
          >
            <Icon name="arrow-left" size={15} />
          </button>
          <h2 class="activity-panel-header__title">Détail</h2>
        {:else}
          <h2 class="activity-panel-header__title">Activité</h2>
          {#if isRunning}
            <span class="activity-live-chip">1 en cours</span>
          {/if}
        {/if}

        <div class="activity-panel-header__actions">
          {#if focusedId === null && history.length > 0}
            <button
              type="button"
              class="icon-btn icon-btn--xs icon-btn--ghost"
              aria-label="Effacer l’historique"
              title="Effacer l’historique"
              onclick={handleClear}
            >
              <Icon name="trash" size={14} />
            </button>
          {/if}
          <button
            type="button"
            class="icon-btn icon-btn--xs icon-btn--ghost"
            aria-label="Ouvrir le panneau latéral complet"
            title="Vue complète"
            onclick={openInspector}
          >
            <Icon name="maximize" size={14} />
          </button>
          <button
            type="button"
            class="icon-btn icon-btn--xs icon-btn--ghost"
            aria-label="Fermer"
            title="Fermer"
            onclick={closeAll}
          >
            <Icon name="x" size={14} />
          </button>
        </div>
      </div>

      <div class="activity-tray__body">
        {#if focusedId === "live" && isRunning}
          <div class="activity-detail">
            <div class="activity-detail__head">
              <span class="activity-glyph activity-glyph--running">
                <Icon name="activity" size={15} />
              </span>
              <div style="min-width: 0; flex: 1;">
                <div class="activity-detail__title">{liveLabel}</div>
                <div class="activity-detail__meta">
                  En cours{livePercent !== null ? ` · ${livePercent} %` : ""}
                </div>
              </div>
            </div>

            <div class="op-toast__track">
              {#if livePercent !== null}
                <div class="op-toast__fill" style="width: {livePercent}%;"></div>
              {:else}
                <div class="op-toast__fill op-toast__fill--indeterminate"></div>
              {/if}
            </div>

            {#if detailLines.length > 0}
              <div class="activity-detail__console-block">
                <div class="activity-detail__console-head">
                  <span class="activity-section-label" style="padding: 0;">
                    Sortie console · <span class="tabular">{detailLines.length}</span>
                  </span>
                  <button
                    type="button"
                    class="activity-detail__copy"
                    onclick={() => copyConsoleLines(detailLines)}
                  >
                    <Icon name={copiedConsole ? "check" : "copy"} size={12} />
                    <span>{copiedConsole ? "Copié" : "Copier"}</span>
                  </button>
                </div>
                <ConsoleOutput
                  lines={detailLines.slice(-80)}
                  maxHeight="220px"
                  follow={true}
                  compact={true}
                />
              </div>
            {/if}
          </div>
        {:else if focusedEntry}
          <div class="activity-detail">
            <div class="activity-detail__head">
              <span class={["activity-glyph", `activity-glyph--${focusedEntry.tone}`]}>
                <Icon name={toneIcon(focusedEntry.tone)} size={15} />
              </span>
              <div style="min-width: 0; flex: 1;">
                <div class="activity-detail__title">
                  {focusedEntry.title ?? focusedEntry.message}
                </div>
                <div class="activity-detail__meta tabular">
                  {toneLabel(focusedEntry.tone)} · {formatFullTimestamp(focusedEntry.timestamp)}
                </div>
              </div>
            </div>

            {#if focusedEntry.title}
              <p class="activity-detail__message">{focusedEntry.message}</p>
            {/if}

            {#if focusedEntry.details && focusedEntry.details.length > 0}
              <div class="activity-detail__console-block">
                <div class="activity-detail__console-head">
                  <span class="activity-section-label" style="padding: 0;">
                    Sortie console · <span class="tabular">{focusedEntry.details.length}</span>
                  </span>
                  <button
                    type="button"
                    class="activity-detail__copy"
                    onclick={() => copyConsoleLines(focusedEntry.details ?? [])}
                  >
                    <Icon name={copiedConsole ? "check" : "copy"} size={12} />
                    <span>{copiedConsole ? "Copié" : "Copier"}</span>
                  </button>
                </div>
                <ConsoleOutput
                  lines={focusedEntry.details}
                  maxHeight="220px"
                  compact={true}
                />
              </div>
            {/if}
          </div>
        {:else if !isRunning && history.length === 0}
          <div class="activity-empty">
            <span class="activity-empty__icon">
              <Icon name="activity" size={20} />
            </span>
            <span class="activity-empty__title">Aucune activité récente</span>
            <span class="field__hint" style="font-size: 0.78rem;">
              Les opérations et alertes apparaîtront ici.
            </span>
          </div>
        {:else}
          {#if isRunning}
            <div class="activity-section-label">En cours</div>
            <button
              type="button"
              class="activity-row"
              onclick={() => (focusedId = "live")}
            >
              <span class="activity-glyph activity-glyph--running">
                <Icon name="activity" size={14} />
              </span>
              <span class="activity-row__body">
                <span class="activity-row__title">{liveLabel}</span>
                <span class="op-toast__track" style="margin-top: 4px;">
                  {#if livePercent !== null}
                    <span class="op-toast__fill" style="display: block; width: {livePercent}%;"></span>
                  {:else}
                    <span class="op-toast__fill op-toast__fill--indeterminate" style="display: block;"></span>
                  {/if}
                </span>
              </span>
              <span class="activity-row__time tabular">
                {livePercent !== null ? `${livePercent} %` : "…"}
              </span>
            </button>
          {/if}

          {#if recentEntries.length > 0}
            <div class="activity-section-label">Récent</div>
            {#each recentEntries as entry (entry.id)}
              <button
                type="button"
                class="activity-row"
                onclick={() => (focusedId = entry.id)}
              >
                <span class={["activity-glyph", `activity-glyph--${entry.tone}`]}>
                  <Icon name={toneIcon(entry.tone)} size={14} />
                </span>
                <span class="activity-row__body">
                  <span class="activity-row__title">{entry.title ?? entry.message}</span>
                  {#if entry.title}
                    <span class="activity-row__sub">{entry.message}</span>
                  {:else if entry.details && entry.details.length > 0}
                    <span class="activity-row__sub">{entry.details.length} lignes de console</span>
                  {/if}
                </span>
                <span class="activity-row__time tabular">{formatRelativeTime(entry.timestamp)}</span>
              </button>
            {/each}
          {/if}
        {/if}
      </div>

      {#if focusedId === null && history.length > RECENT_LIMIT}
        <div class="activity-tray__footer">
          <button type="button" class="btn-link" style="font-size: 0.8rem;" onclick={openInspector}>
            Voir tout l’historique ({history.length})
          </button>
        </div>
      {/if}
    </div>
  {/if}
</div>

<!-- Panneau latéral étendu sur le bord droit (comme ActivityCenterInspector d'Arcane) -->
{#if open && expanded}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="activity-inspector-backdrop"
    onclick={(e) => {
      if (e.target === e.currentTarget) closeAll();
    }}
  >
    <div
      class="activity-inspector"
      role="dialog"
      aria-modal="true"
      aria-label="Centre d’activité complet"
      {@attach focusTrap}
    >
      <div class="activity-panel-header">
        {#if focusedId !== null}
          <button
            type="button"
            class="icon-btn icon-btn--xs icon-btn--ghost"
            aria-label="Retour à la liste"
            title="Retour"
            onclick={() => (focusedId = null)}
          >
            <Icon name="arrow-left" size={15} />
          </button>
          <h2 class="activity-panel-header__title">Détail</h2>
        {:else}
          <h2 class="activity-panel-header__title">Centre d’activité</h2>
          {#if isRunning}
            <span class="activity-live-chip">1 en cours</span>
          {/if}
        {/if}

        <div class="activity-panel-header__actions">
          {#if history.length > 0 && focusedId === null}
            <button type="button" class="btn btn-secondary btn--sm" onclick={handleClear}>
              <Icon name="trash" size={13} />
              <span>Effacer</span>
            </button>
          {/if}
          <button
            type="button"
            class="icon-btn icon-btn--sm icon-btn--ghost"
            aria-label="Fermer"
            onclick={closeAll}
          >
            <Icon name="x" size={16} />
          </button>
        </div>
      </div>

      {#if focusedId === "live" && isRunning}
        <div class="activity-inspector__body">
          <div class="activity-detail">
            <div class="activity-detail__head">
              <span class="activity-glyph activity-glyph--running">
                <Icon name="activity" size={16} />
              </span>
              <div style="min-width: 0; flex: 1;">
                <div class="activity-detail__title">{liveLabel}</div>
                <div class="activity-detail__meta">
                  En cours{livePercent !== null ? ` · ${livePercent} %` : ""}
                </div>
              </div>
            </div>
            <div class="op-toast__track">
              {#if livePercent !== null}
                <div class="op-toast__fill" style="width: {livePercent}%;"></div>
              {:else}
                <div class="op-toast__fill op-toast__fill--indeterminate"></div>
              {/if}
            </div>
            {#if detailLines.length > 0}
              <div class="activity-detail__console-block">
                <div class="activity-detail__console-head">
                  <span class="activity-section-label" style="padding: 0;">
                    Sortie console · <span class="tabular">{detailLines.length}</span>
                  </span>
                  <button
                    type="button"
                    class="activity-detail__copy"
                    onclick={() => copyConsoleLines(detailLines)}
                  >
                    <Icon name={copiedConsole ? "check" : "copy"} size={12} />
                    <span>{copiedConsole ? "Copié" : "Copier"}</span>
                  </button>
                </div>
                <ConsoleOutput
                  lines={detailLines}
                  maxHeight="56vh"
                  follow={true}
                  compact={true}
                />
              </div>
            {/if}
          </div>
        </div>
      {:else if focusedEntry}
        <div class="activity-inspector__body">
          <div class="activity-detail">
            <div class="activity-detail__head">
              <span class={["activity-glyph", `activity-glyph--${focusedEntry.tone}`]}>
                <Icon name={toneIcon(focusedEntry.tone)} size={16} />
              </span>
              <div style="min-width: 0; flex: 1;">
                <div class="activity-detail__title">
                  {focusedEntry.title ?? focusedEntry.message}
                </div>
                <div class="activity-detail__meta tabular">
                  {toneLabel(focusedEntry.tone)} · {formatFullTimestamp(focusedEntry.timestamp)}
                </div>
              </div>
            </div>

            {#if focusedEntry.title}
              <p class="activity-detail__message">{focusedEntry.message}</p>
            {/if}

            {#if focusedEntry.details && focusedEntry.details.length > 0}
              <div class="activity-detail__console-block">
                <div class="activity-detail__console-head">
                  <span class="activity-section-label" style="padding: 0;">
                    Sortie console · <span class="tabular">{focusedEntry.details.length}</span>
                  </span>
                  <button
                    type="button"
                    class="activity-detail__copy"
                    onclick={() => copyConsoleLines(focusedEntry.details ?? [])}
                  >
                    <Icon name={copiedConsole ? "check" : "copy"} size={12} />
                    <span>{copiedConsole ? "Copié" : "Copier"}</span>
                  </button>
                </div>
                <ConsoleOutput
                  lines={focusedEntry.details}
                  maxHeight="55vh"
                  compact={true}
                />
              </div>
            {/if}
          </div>
        </div>
      {:else}
        <div class="activity-inspector__filters">
          <div class="activity-search">
            <Icon name="search" size={14} />
            <input
              type="search"
              class="activity-search__input"
              aria-label="Rechercher dans l’activité"
              placeholder="Rechercher une notification…"
              bind:value={searchQuery}
            />
          </div>

          <div class="filter-group" role="group" aria-label="Filtrer par type">
            <button
              type="button"
              aria-pressed={toneFilter === "all"}
              class={["filter-pill", toneFilter === "all" && "filter-pill--active"]}
              onclick={() => (toneFilter = "all")}
            >
              Tout ({history.length})
            </button>
            <button
              type="button"
              aria-pressed={toneFilter === "success"}
              class={["filter-pill", toneFilter === "success" && "filter-pill--active"]}
              onclick={() => (toneFilter = "success")}
            >
              Succès
            </button>
            <button
              type="button"
              aria-pressed={toneFilter === "warning"}
              class={["filter-pill", toneFilter === "warning" && "filter-pill--active"]}
              onclick={() => (toneFilter = "warning")}
            >
              Alertes
            </button>
            <button
              type="button"
              aria-pressed={toneFilter === "info"}
              class={["filter-pill", toneFilter === "info" && "filter-pill--active"]}
              onclick={() => (toneFilter = "info")}
            >
              Infos
            </button>
          </div>
        </div>

        <div class="activity-inspector__body">
          {#if isRunning}
            <div class="activity-section-label">En cours</div>
            <button type="button" class="activity-row" onclick={() => (focusedId = "live")}>
              <span class="activity-glyph activity-glyph--running">
                <Icon name="activity" size={14} />
              </span>
              <span class="activity-row__body">
                <span class="activity-row__title">{liveLabel}</span>
                <span class="op-toast__track" style="margin-top: 4px;">
                  {#if livePercent !== null}
                    <span class="op-toast__fill" style="display: block; width: {livePercent}%;"></span>
                  {:else}
                    <span class="op-toast__fill op-toast__fill--indeterminate" style="display: block;"></span>
                  {/if}
                </span>
              </span>
              <span class="activity-row__time tabular">
                {livePercent !== null ? `${livePercent} %` : "…"}
              </span>
            </button>
          {/if}

          {#if groupedHistory.length === 0}
            <div class="activity-empty">
              <span class="activity-empty__icon">
                <Icon name="activity" size={20} />
              </span>
              <span class="activity-empty__title">
                {history.length === 0 ? "Aucune activité enregistrée" : "Aucun résultat"}
              </span>
            </div>
          {:else}
            {#each groupedHistory as group (group.dayKey)}
              <div class="activity-section-label">{group.label}</div>
              {#each group.entries as entry (entry.id)}
                <button
                  type="button"
                  class="activity-row"
                  onclick={() => (focusedId = entry.id)}
                >
                  <span class={["activity-glyph", `activity-glyph--${entry.tone}`]}>
                    <Icon name={toneIcon(entry.tone)} size={14} />
                  </span>
                  <span class="activity-row__body">
                    <span class="activity-row__title">{entry.title ?? entry.message}</span>
                    {#if entry.title}
                      <span class="activity-row__sub">{entry.message}</span>
                    {:else if entry.details && entry.details.length > 0}
                      <span class="activity-row__sub">{entry.details.length} lignes de console</span>
                    {/if}
                  </span>
                  <span class="activity-row__time tabular">{formatClockTime(entry.timestamp)}</span>
                </button>
              {/each}
            {/each}
          {/if}
        </div>
      {/if}
    </div>
  </div>
{/if}
