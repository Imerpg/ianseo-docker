const FOCUSABLE_SELECTOR = [
  "a[href]",
  "button:not([disabled])",
  "input:not([disabled]):not([type='hidden'])",
  "select:not([disabled])",
  "textarea:not([disabled])",
  "[tabindex]:not([tabindex='-1'])",
].join(", ");

function getFocusableElements(container: HTMLElement): HTMLElement[] {
  return Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
    (el) => !el.hasAttribute("inert") && el.getClientRects().length > 0,
  );
}

/**
 * Svelte attachment trapping keyboard focus inside a modal dialog (`role="dialog"` + `aria-modal="true"`)
 * and restoring focus to the triggering element on unmount (WCAG 2.4.3 / WAI-ARIA APG).
 */
export function focusTrap(node: HTMLElement) {
  const previouslyFocused =
    document.activeElement instanceof HTMLElement ? document.activeElement : null;

  const ensureInitialFocus = () => {
    if (!node.isConnected) return;
    const focusables = getFocusableElements(node);
    const preferred =
      focusables.find((el) => el.hasAttribute("autofocus")) ?? focusables[0] ?? null;
    if (preferred) {
      preferred.focus();
    } else {
      if (!node.hasAttribute("tabindex")) {
        node.setAttribute("tabindex", "-1");
      }
      node.focus();
    }
  };

  const rafId = window.requestAnimationFrame(ensureInitialFocus);

  function handleKeydown(event: KeyboardEvent) {
    if (event.key !== "Tab" || !node.isConnected) return;
    const focusables = getFocusableElements(node);
    if (focusables.length === 0) {
      event.preventDefault();
      node.focus();
      return;
    }

    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const active = document.activeElement as HTMLElement | null;

    if (event.shiftKey) {
      if (!active || active === first || !node.contains(active)) {
        event.preventDefault();
        last.focus();
      }
    } else if (!active || active === last || !node.contains(active)) {
      event.preventDefault();
      first.focus();
    }
  }

  document.addEventListener("keydown", handleKeydown);

  return () => {
    window.cancelAnimationFrame(rafId);
    document.removeEventListener("keydown", handleKeydown);
    if (previouslyFocused && previouslyFocused.isConnected) {
      previouslyFocused.focus();
    }
  };
}
