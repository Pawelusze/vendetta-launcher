<script lang="ts">
  import { tick } from "svelte";
  import { gigabytes } from "../../utils/format";
  import { t } from "../../i18n/translate.svelte";

  const MIN_GB = 1;
  const MAX_GB = 32;

  let { value = $bindable(), onchange }: { value: number; onchange?: () => void } = $props();

  let editing = $state(false);
  let draft = $state("");
  let field = $state<HTMLInputElement>();

  async function edit() {
    draft = gigabytes(value);
    editing = true;
    await tick();
    field?.select();
  }

  function commit() {
    if (!editing) return;
    editing = false;
    const parsed = Number.parseFloat(draft.replace(",", "."));
    if (Number.isNaN(parsed)) return;
    const rounded = Math.round(Math.max(MIN_GB, Math.min(MAX_GB, parsed)) * 100) / 100;
    value = Math.round(rounded * 1024);
    onchange?.();
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key === "Enter") commit();
    if (event.key === "Escape") {
      event.stopPropagation();
      editing = false;
    }
  }
</script>

<div class="memory">
  <div class="amount">
    {#if editing}
      <input
        bind:this={field}
        type="text"
        inputmode="decimal"
        maxlength="5"
        bind:value={draft}
        onblur={commit}
        onkeydown={onKeydown}
      />
    {:else}
      <button title={t("memory.edit")} onclick={edit}>{gigabytes(value)}</button>
    {/if}
    <span>GB</span>
  </div>
  <input type="range" min="2048" max="16384" step="512" bind:value {onchange} />
</div>

<style>
  .memory {
    display: grid;
    gap: 6px;
  }

  .amount {
    display: flex;
    align-items: baseline;
    gap: 5px;
    height: 28px;
    font-size: var(--size-xl);
    font-weight: 600;
  }

  .amount button {
    font-weight: inherit;
    letter-spacing: inherit;
    cursor: text;
  }

  .amount input,
  .amount input:focus {
    width: 62px;
    height: 28px;
    padding: 0;
    background: none;
    font-weight: inherit;
    letter-spacing: inherit;
  }

  span {
    color: var(--muted);
    font-size: var(--size-base);
    font-weight: 500;
  }
</style>
