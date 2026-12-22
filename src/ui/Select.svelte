<script lang="ts" generics="T extends string">
  import { tick } from "svelte";
  import { portal } from "../utils/portal";
  import Icon from "./Icon.svelte";

  interface Props {
    value: T;
    options: { value: T; label: string }[];
    label: string;
    onchange?: () => void;
    quiet?: boolean;
    display?: string;
  }

  const MENU_MAX_HEIGHT = 280;
  const MENU_GAP = 6;

  let { value = $bindable(), options, label, onchange, quiet = false, display }: Props = $props();

  let open = $state(false);
  let trigger = $state<HTMLButtonElement>();
  let menu = $state<HTMLElement>();
  let cursor = $state(0);
  let place = $state({ left: 0, top: 0, width: 0 });

  const current = $derived(options.find((option) => option.value === value));

  async function show() {
    if (!trigger) return;
    const box = trigger.getBoundingClientRect();
    const below = window.innerHeight - box.bottom - MENU_GAP;
    const height = Math.min(MENU_MAX_HEIGHT, options.length * 34 + 12);
    const top = below >= height ? box.bottom + MENU_GAP : Math.max(MENU_GAP, box.top - height - MENU_GAP);
    const width = Math.max(box.width, 200);
    place = { left: Math.min(box.left, window.innerWidth - width - MENU_GAP), top, width };
    cursor = Math.max(0, options.findIndex((option) => option.value === value));
    open = true;
    await tick();
    menu?.querySelector(".active")?.scrollIntoView({ block: "nearest" });
  }

  function closeOnLeave(node: HTMLElement) {
    const close = (event: Event) => {
      if (event.target !== node) open = false;
    };
    const onPointerDown = (event: PointerEvent) => {
      const point = event.target as Node;
      if (!node.contains(point) && !trigger?.contains(point)) open = false;
    };
    const onGlobalKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      open = false;
      trigger?.focus();
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onGlobalKeyDown);
    document.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onGlobalKeyDown);
      document.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
    };
  }

  function choose(next: T) {
    value = next;
    open = false;
    onchange?.();
    trigger?.focus();
  }

  function moveCursor(step: number) {
    cursor = (cursor + step + options.length) % options.length;
    void tick().then(() => menu?.querySelector(".cursor")?.scrollIntoView({ block: "nearest" }));
  }

  function onKeydown(event: KeyboardEvent) {
    if (!open) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        void show();
      }
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      event.stopPropagation();
      moveCursor(event.key === "ArrowDown" ? 1 : -1);
    }
    if (event.key === "Enter") {
      event.preventDefault();
      const option = options[cursor];
      if (option) choose(option.value);
    }
    if (event.key === "Escape" && open) {
      event.preventDefault();
      event.stopPropagation();
      open = false;
    }
  }
</script>

<div class="select" class:quiet>
  <button
    bind:this={trigger}
    type="button"
    class="trigger"
    aria-label={label}
    aria-haspopup="listbox"
    aria-expanded={open}
    onclick={() => (open ? (open = false) : void show())}
    onkeydown={onKeydown}
  >
    <span>{display ?? current?.label ?? ""}</span>
    <span class="chevron" class:flipped={open}><Icon name="chevron" scale={1.5} /></span>
  </button>
  {#if open}
    <ul
      bind:this={menu}
      class="menu"
      {@attach portal}
      {@attach closeOnLeave}
      role="listbox"
      aria-label={label}
      style:left="{place.left}px"
      style:top="{place.top}px"
      style:width="{place.width}px"
    >
      {#each options as option, index (option.value)}
        <li role="option" aria-selected={option.value === value}>
          <button
            type="button"
            class:active={option.value === value}
            class:cursor={index === cursor}
            onpointerenter={() => (cursor = index)}
            onclick={() => choose(option.value)}
          >
            {option.label}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .select {
    min-width: 0;
  }

  .trigger {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    height: 36px;
    padding: 0 8px 0 14px;
    border-radius: var(--r-pill);
    corner-shape: round;
    background: var(--raised);
    box-shadow: var(--rim);
    color: var(--text);
    font-weight: 500;
    transition: background-color 140ms var(--ease);
  }

  .trigger:hover,
  .trigger[aria-expanded="true"] {
    background: var(--raised-hover);
  }

  .trigger span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .quiet .trigger {
    width: auto;
    height: 28px;
    padding: 0 6px 0 10px;
    background: none;
    box-shadow: none;
    color: var(--soft);
    font-size: var(--size-md);
  }

  .quiet .trigger:hover,
  .quiet .trigger[aria-expanded="true"] {
    background: var(--raised);
    color: var(--text);
  }

  .chevron {
    flex: none;
    color: var(--muted);
    transition: transform 140ms var(--ease);
  }

  .flipped {
    transform: rotate(180deg);
  }

  .menu {
    position: fixed;
    z-index: 60;
    max-height: 280px;
    margin: 0;
    padding: 6px;
    overflow-y: auto;
    border-radius: var(--r-m);
    background: #141213;
    box-shadow:
      inset 0 0 0 1px var(--edge-strong),
      0 18px 44px rgb(0 0 0 / 80%);
    list-style: none;
    animation: menu-in 110ms ease-out;
  }

  .menu li {
    content-visibility: auto;
    contain-intrinsic-size: auto 34px;
  }

  .menu button {
    display: block;
    width: 100%;
    height: 34px;
    padding: 0 10px;
    overflow: hidden;
    border-radius: var(--r-s);
    color: var(--muted);
    font-weight: 500;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .menu button.cursor {
    background: var(--raised);
    color: var(--text);
  }

  .menu button.active {
    color: var(--text);
    font-weight: 600;
  }
</style>
