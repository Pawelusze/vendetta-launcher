<script lang="ts">
  import { t } from "../../i18n/translate.svelte";
  import Icon from "../../ui/Icon.svelte";
  import { dismiss } from "../../utils/dismiss";

  const ALL = "";

  let { value = $bindable(), options }: { value: string; options: { value: string; label: string }[] } = $props();

  let open = $state(false);

  const current = $derived(value === ALL ? t("category.all") : (options.find((option) => option.value === value)?.label ?? value));

  function pick(next: string) {
    value = next;
    open = false;
  }
</script>

<div class="picker" {@attach dismiss(() => (open = false), () => open)}>
  <button
    type="button"
    class="trigger"
    class:filtered={value !== ALL}
    class:open
    aria-expanded={open}
    aria-label={t("drawer.category")}
    onclick={() => (open = !open)}
  >
    <span>{current}</span>
    <span class="caret" aria-hidden="true"><Icon name="chevron" scale={1.5} /></span>
  </button>
  {#if value !== ALL}
    <button type="button" class="clear" aria-label={t("category.all")} onclick={() => pick(ALL)}>
      <Icon name="close" scale={1.2} />
    </button>
  {/if}
  {#if open}
    <div class="deck" role="listbox" tabindex="-1" aria-label={t("drawer.category")}>
      {#each [{ value: ALL, label: t("category.all") }, ...options] as option (option.value)}
        <button
          type="button"
          role="option"
          class="item"
          class:active={value === option.value}
          aria-selected={value === option.value}
          onclick={() => pick(value === option.value ? ALL : option.value)}
        >
          {option.label}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .picker {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .trigger {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 32px;
    padding: 0 10px 0 13px;
    border-radius: var(--r-pill);
    corner-shape: round;
    background: var(--raised);
    box-shadow: var(--rim);
    color: var(--soft);
    font-size: var(--size-md);
    font-weight: 500;
    transition:
      background-color 140ms var(--ease),
      box-shadow 140ms var(--ease),
      color 140ms var(--ease);
  }

  .trigger:hover,
  .trigger.open {
    background: rgb(255 255 255 / 8%);
    box-shadow: inset 0 0 0 1px var(--edge-strong);
    color: var(--text);
  }

  .trigger.filtered {
    background: var(--accent-tint);
    box-shadow: inset 0 0 0 1px var(--accent-line);
    color: var(--text);
  }

  .caret {
    display: inline-flex;
    color: var(--muted);
    transition: transform 160ms var(--ease);
  }

  .trigger.open .caret {
    transform: rotate(180deg);
    color: var(--text);
  }

  .clear {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    corner-shape: round;
    color: var(--muted);
    transition:
      background-color 140ms var(--ease),
      color 140ms var(--ease);
  }

  .clear:hover {
    background: rgb(255 255 255 / 8%);
    color: var(--text);
  }

  .deck {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    z-index: 25;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 3px;
    width: 340px;
    padding: 8px;
    border-radius: var(--r-m);
    background: #141213;
    box-shadow:
      inset 0 0 0 1px var(--edge-strong),
      0 20px 48px rgb(0 0 0 / 82%);
    animation: deck-in 120ms var(--ease);
  }

  @keyframes deck-in {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }

  .item {
    display: flex;
    align-items: center;
    min-width: 0;
    height: 34px;
    padding: 0 12px;
    border-radius: var(--r-s);
    color: var(--muted);
    font-size: var(--size-md);
    font-weight: 500;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition:
      background-color 120ms var(--ease),
      color 120ms var(--ease);
  }

  .item:hover {
    background: rgb(255 255 255 / 6%);
    color: var(--text);
  }

  .item.active {
    background: var(--accent-tint);
    box-shadow: inset 0 0 0 1px var(--accent-line);
    color: var(--text);
  }
</style>
