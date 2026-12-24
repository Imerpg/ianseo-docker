<script lang="ts">
  interface Props {
    text: string;
    label?: string;
    align?: "left" | "right";
  }

  let { text, label = "Aide", align = "left" }: Props = $props();

  let open = $state(false);
  let wrapperEl: HTMLSpanElement | null = $state(null);

  function handleWindowClick(event: MouseEvent) {
    if (open && wrapperEl && !wrapperEl.contains(event.target as Node)) {
      open = false;
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && open) {
      open = false;
    }
  }
</script>

<svelte:window onclick={handleWindowClick} onkeydown={handleKeydown} />

<span class="infotip" bind:this={wrapperEl}>
  <button
    type="button"
    class="infotip__trigger"
    aria-label={label}
    aria-expanded={open}
    title={text}
    onclick={(e) => {
      e.stopPropagation();
      open = !open;
    }}
  >
    ?
  </button>

  {#if open}
    <span
      class={["infotip__popover", align === "right" && "infotip__popover--right"]}
      role="tooltip"
    >
      {text}
    </span>
  {/if}
</span>
