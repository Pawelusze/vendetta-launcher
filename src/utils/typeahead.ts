import type { Attachment } from "svelte/attachments";
import { ui } from "../state/ui.svelte";

export const typeahead: Attachment<HTMLInputElement> = (node) => {
  const onKeydown = (event: KeyboardEvent) => {
    if (event.metaKey || event.ctrlKey || event.key.length !== 1 || event.key === " ") return;
    if (ui.settingsOpen || ui.creating || ui.profilesOpen) return;
    if (node.offsetParent === null || document.querySelector("[aria-modal='true']")) return;
    const active = document.activeElement;
    if (active instanceof HTMLInputElement || active instanceof HTMLTextAreaElement) return;
    node.focus();
  };
  window.addEventListener("keydown", onKeydown);
  return () => window.removeEventListener("keydown", onKeydown);
};
