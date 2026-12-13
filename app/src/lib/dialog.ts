// Action Svelte pour les dialogues modaux : focus initial sur un bouton sans risque, Échap,
// piège de Tab, restitution du focus à la fermeture. Le contenu derrière est rendu `inert`
// par App.svelte.

const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

export interface DialogOptions {
  /** Appelé sur Échap. */
  onescape?: () => void;
}

export function dialog(node: HTMLElement, options: DialogOptions = {}) {
  const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const target = node.querySelector<HTMLElement>("[data-autofocus]") ?? node.querySelector<HTMLElement>(FOCUSABLE);
  target?.focus();

  function onKeydown(e: KeyboardEvent): void {
    if (e.key === "Escape") {
      e.stopPropagation();
      options.onescape?.();
      return;
    }
    if (e.key !== "Tab") return;
    const items = Array.from(node.querySelectorAll<HTMLElement>(FOCUSABLE));
    if (items.length === 0) return;
    const first = items[0];
    const last = items[items.length - 1];
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }

  node.addEventListener("keydown", onKeydown);
  return {
    update(next: DialogOptions) {
      options = next;
    },
    destroy() {
      node.removeEventListener("keydown", onKeydown);
      if (previous?.isConnected) previous.focus();
    },
  };
}
