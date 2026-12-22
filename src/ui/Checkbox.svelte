<script lang="ts">
  import Icon from "./Icon.svelte";

  let { checked = $bindable(), label, onchange }: { checked: boolean; label: string; onchange?: () => void } = $props();

  function toggle() {
    checked = !checked;
    onchange?.();
  }
</script>

<button type="button" role="checkbox" aria-checked={checked} onclick={toggle}>
  <span class="box" class:on={checked}>
    {#if checked}
      <Icon name="check" scale={1.5} />
    {/if}
  </span>
  {label}
</button>

<style>
  button {
    display: inline-flex;
    align-items: center;
    gap: 9px;
    color: var(--text);
    font-weight: 500;
    text-align: left;
  }

  .box {
    display: grid;
    flex: none;
    place-items: center;
    width: 17px;
    height: 17px;
    border-radius: var(--r-xs);
    background: var(--well);
    box-shadow: var(--rim), inset 0 0 0 1px var(--edge-strong);
    transition: background-color 140ms var(--ease);
  }

  button:hover .box:not(.on) {
    background: var(--well-hover);
  }

  .box.on {
    box-shadow: none;
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
