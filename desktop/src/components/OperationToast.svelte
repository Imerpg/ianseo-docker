<script lang="ts">
  import Icon from "./Icon.svelte";
  import type { ActiveOperation, ProgressEvent } from "../lib/types";

  interface Props {
    activeOperation: ActiveOperation | null;
    progress: ProgressEvent | null;
    detailLines: string[];
    doneMessage: string | null;
    onDismiss: () => void;
  }

  let { activeOperation, progress, detailLines, doneMessage, onDismiss }: Props = $props();

  let expanded = $state(false);

  const isRunning = $derived(activeOperation !== null);
  const visible = $derived(isRunning || doneMessage !== null);
  const titleText = $derived(
    progress?.label ?? activeOperation?.label ?? doneMessage ?? "Opération en cours…",
  );
  const percent = $derived(
    isRunning ? (progress?.percent ?? 30) : 100,
  );
</script>

{#if visible}
  <aside
    class={["op-toast", !isRunning && "op-toast--done"]}
    role="status"
    aria-live="polite"
    aria-label="Activité en cours"
  >
    <div class="op-toast__header">
      <div class="op-toast__title-wrap">
        <span class={["op-toast__dot", isRunning ? "op-toast__dot--busy" : "op-toast__dot--done"]}></span>
        <span class="op-toast__title">{titleText}</span>
      </div>

      <div class="op-toast__controls">
        {#if isRunning}
          <span class="mono tabular op-toast__pct">{percent} %</span>
        {/if}
        {#if detailLines.length > 0}
          <button
            type="button"
            class="icon-btn icon-btn--xs"
            aria-expanded={expanded}
            aria-label={expanded ? "Masquer la console" : "Afficher la console"}
            title={expanded ? "Masquer les détails" : "Voir la console"}
            onclick={() => (expanded = !expanded)}
          >
            <Icon name={expanded ? "chevron-down" : "terminal"} size={14} />
          </button>
        {/if}
        {#if !isRunning}
          <button
            type="button"
            class="icon-btn icon-btn--xs"
            aria-label="Fermer la notification"
            title="Fermer"
            onclick={() => {
              expanded = false;
              onDismiss();
            }}
          >
            <Icon name="x" size={14} />
          </button>
        {/if}
      </div>
    </div>

    <div class="op-toast__track">
      <div class="op-toast__fill" style="width: {percent}%;"></div>
    </div>

    {#if expanded && detailLines.length > 0}
      <pre class="op-toast__console">{detailLines.slice(-80).join("\n")}</pre>
    {/if}
  </aside>
{/if}
