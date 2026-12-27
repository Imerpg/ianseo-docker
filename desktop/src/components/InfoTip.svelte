<script module lang="ts">
  // Garantit qu'une seule infobulle d'aide peut être ouverte à la fois dans toute l'application.
  let activeTipId = $state<string | null>(null);
</script>

<script lang="ts">
  import { onDestroy, tick } from "svelte";

  interface Props {
    text: string;
    label?: string;
    align?: "left" | "right";
  }

  let { text, label = "Aide", align = "left" }: Props = $props();

  const tipId = $props.id();
  const open = $derived(activeTipId === tipId);

  let wrapperEl: HTMLSpanElement | null = $state(null);
  let popoverEl: HTMLSpanElement | null = $state(null);
  let shiftX = $state(0);
  let flipUp = $state(false);

  async function clampToViewport() {
    shiftX = 0;
    flipUp = false;
    await tick();
    if (!popoverEl) return;

    const rect = popoverEl.getBoundingClientRect();
    const margin = 10;

    if (rect.bottom > window.innerHeight - margin && rect.top - rect.height - 14 > margin) {
      flipUp = true;
      await tick();
    }

    const updated = popoverEl.getBoundingClientRect();
    if (updated.right > window.innerWidth - margin) {
      shiftX = Math.round(window.innerWidth - margin - updated.right);
    } else if (updated.left < margin) {
      shiftX = Math.round(margin - updated.left);
    }
  }

  function closeSelf() {
    if (activeTipId === tipId) {
      activeTipId = null;
    }
    shiftX = 0;
    flipUp = false;
  }

  function toggleOpen(event: MouseEvent) {
    event.stopPropagation();
    if (open) {
      closeSelf();
    } else {
      activeTipId = tipId;
      clampToViewport();
    }
  }

  function handleWindowClick(event: MouseEvent) {
    if (open && wrapperEl && !wrapperEl.contains(event.target as Node)) {
      closeSelf();
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && open) {
      closeSelf();
    }
  }

  function handleResize() {
    if (open) clampToViewport();
  }

  onDestroy(() => {
    if (activeTipId === tipId) {
      activeTipId = null;
    }
  });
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
      class={[
        "infotip__popover",
        align === "right" && "infotip__popover--right",
        flipUp && "infotip__popover--up",
      ]}
      style={shiftX !== 0 ? `transform: translateX(${shiftX}px);` : undefined}
      role="tooltip"
    >
      {text}
    </span>
  {/if}
</span>
