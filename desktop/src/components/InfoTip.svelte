<script lang="ts">
  import { tick } from "svelte";

  interface Props {
    text: string;
    label?: string;
    align?: "left" | "right";
  }

  let { text, label = "Aide", align = "left" }: Props = $props();

  const tipId = $props.id();
  let open = $state(false);
  let wrapperEl: HTMLSpanElement | null = $state(null);
  let popoverEl: HTMLSpanElement | null = $state(null);
  let shiftX = $state(0);

  async function clampToViewport() {
    shiftX = 0;
    await tick();
    if (!popoverEl) return;
    const rect = popoverEl.getBoundingClientRect();
    const margin = 10;
    if (rect.right > window.innerWidth - margin) {
      shiftX = Math.round(window.innerWidth - margin - rect.right);
    } else if (rect.left < margin) {
      shiftX = Math.round(margin - rect.left);
    }
  }

  function toggleOpen(event: MouseEvent) {
    event.stopPropagation();
    open = !open;
    if (open) {
      clampToViewport();
    } else {
      shiftX = 0;
    }
  }

  function handleWindowClick(event: MouseEvent) {
    if (open && wrapperEl && !wrapperEl.contains(event.target as Node)) {
      open = false;
      shiftX = 0;
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && open) {
      open = false;
      shiftX = 0;
    }
  }

  function handleResize() {
    if (open) clampToViewport();
  }
</script>

<svelte:window onclick={handleWindowClick} onkeydown={handleKeydown} onresize={handleResize} />

<span class="infotip" bind:this={wrapperEl}>
  <button
    type="button"
    class="infotip__trigger"
    aria-label={label}
    aria-expanded={open}
    aria-controls={tipId}
    aria-describedby={open ? tipId : undefined}
    onclick={toggleOpen}
  >
    ?
  </button>

  {#if open}
    <span
      id={tipId}
      bind:this={popoverEl}
      class={["infotip__popover", align === "right" && "infotip__popover--right"]}
      style={shiftX !== 0 ? `transform: translateX(${shiftX}px);` : undefined}
      role="tooltip"
    >
      {text}
    </span>
  {/if}
</span>
