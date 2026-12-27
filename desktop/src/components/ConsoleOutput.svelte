<script lang="ts">
  import { levelLabel, serviceLabel } from "../lib/format";
  import {
    parseConsoleLine,
    type ConsoleServiceKind,
    type ParsedConsoleRow,
  } from "../lib/console";

  interface Props {
    lines?: string[];
    text?: string | null;
    maxHeight?: string;
    follow?: boolean;
    compact?: boolean;
    defaultService?: ConsoleServiceKind;
    emptyText?: string;
  }

  let {
    lines,
    text = null,
    maxHeight = "220px",
    follow = false,
    compact = false,
    defaultService = "other",
    emptyText = "Aucune sortie pour le moment.",
  }: Props = $props();

  let viewportEl = $state<HTMLDivElement | null>(null);

  const parsedRows = $derived.by((): ParsedConsoleRow[] => {
    const rawList =
      lines !== undefined
        ? lines
        : (text ?? "")
            .split("\n")
            .map((l) => l.replace(/\r$/, ""));

    const nonEmpty = rawList.filter((l) => l.trim().length > 0);
    return nonEmpty.map((raw, idx) => parseConsoleLine(raw, idx, defaultService));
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
  class={["log-viewport", "log-viewport--embedded", compact && "log-viewport--compact"]}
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
        {#if !compact || row.service !== "other"}
          <span class={["log-svc", `log-svc--${row.service}`]}>
            {serviceLabel(row.service)}
          </span>
        {/if}
        <span class={["log-lvl", `log-lvl--${row.level}`]}>
          {levelLabel(row.level)}
        </span>
        <span class="log-msg">
          {#if row.context}
            <strong class="log-ctx">{row.context}</strong>
          {/if}
          {row.message}
        </span>
      </div>
    {/each}
  {/if}
</div>
