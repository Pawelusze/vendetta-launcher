import type { Attachment } from "svelte/attachments";

export const dismiss =
  (close: () => void, active: () => boolean = () => true): Attachment<HTMLElement> =>
  (node) => {
    const onPointerDown = (event: PointerEvent) => {
      if (active() && !node.contains(event.target as Node)) close();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (!active() || event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      close();
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  };
