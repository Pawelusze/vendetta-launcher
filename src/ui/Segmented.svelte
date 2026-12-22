<script lang="ts" generics="T extends string">
  interface Props {
    value: T;
    options: { value: T; label: string }[];
    label: string;
    small?: boolean;
    plain?: boolean;
    onchange?: (value: T) => void;
  }

  let { value = $bindable(), options, label, small = false, plain = false, onchange }: Props = $props();

  let buttons = $state<HTMLButtonElement[]>([]);
  let place = $state({ left: 0, width: 0 });
  let ready = $state(false);

  $effect(() => {
    if (plain) return;
    const index = options.findIndex((option) => option.value === value);
    const button = buttons[index];
    if (!button) return;
    const measure = () => {
      const left = button.offsetLeft;
      const width = button.offsetWidth;
      if (place.left !== left || place.width !== width) place = { left, width };
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(button);
    let raf = 0;
    if (!ready) raf = requestAnimationFrame(() => (ready = true));
    return () => {
      if (raf) cancelAnimationFrame(raf);
      observer.disconnect();
    };
  });

  function choose(next: T) {
    if (next === value) return;
    value = next;
    onchange?.(next);
  }
</script>

<div class="segmented" class:small class:plain role="tablist" aria-label={label}>
  <span class="thumb" class:ready style:transform="translateX({place.left}px)" style:width="{place.width}px" aria-hidden="true"></span>
  {#each options as option, index (option.value)}
    <button
      type="button"
      bind:this={buttons[index]}
      role="tab"
      aria-selected={option.value === value}
      class:active={option.value === value}
      onclick={() => choose(option.value)}
    >
      {option.label}
    </button>
  {/each}
</div>

<style>
  .segmented {
    position: relative;
    display: inline-flex;
    flex: none;
    max-width: 100%;
    padding: 3px;
    border-radius: var(--r-pill);
    corner-shape: round;
    background: var(--well);
    box-shadow: var(--rim);
  }

  .thumb {
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 0;
    border-radius: var(--r-pill);
    corner-shape: round;
    background: var(--accent-tint);
    box-shadow: inset 0 0 0 1px var(--accent-line);
  }

  .thumb.ready {
    transition:
      transform 280ms cubic-bezier(0.3, 0.7, 0.2, 1),
      width 280ms cubic-bezier(0.3, 0.7, 0.2, 1);
  }

  button {
    position: relative;
    height: 30px;
    padding: 0 14px;
    border-radius: var(--r-pill);
    corner-shape: round;
    color: var(--muted);
    font-family: var(--display);
    font-size: var(--size-md);
    font-weight: 500;
    letter-spacing: -0.01em;
    white-space: nowrap;
    transition: color 140ms var(--ease);
  }

  button:hover,
  button.active {
    color: var(--text);
  }

  .plain {
    padding: 0;
    background: none;
    box-shadow: none;
  }

  .plain .thumb {
    display: none;
  }

  .plain button {
    padding: 0 9px;
    font-size: var(--size-sm);
  }

  .plain button:first-of-type {
    padding-left: 0;
  }

  .small button {
    height: 26px;
    padding: 0 12px;
    font-size: var(--size-sm);
  }
</style>
