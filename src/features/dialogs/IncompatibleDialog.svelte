<script lang="ts">
  import { t } from "../../i18n/translate.svelte";
  import { content } from "../../state/content.svelte";
  import { ui } from "../../state/ui.svelte";

  const report = $derived(ui.incompatible);
  const dismiss = () => (ui.incompatible = null);

  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || !report) return;
    event.preventDefault();
    dismiss();
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if report}
  <div class="overlay backdrop" role="presentation" onclick={(event) => event.target === event.currentTarget && dismiss()}>
    <div class="dialog liquid" role="alertdialog" aria-modal="true" aria-labelledby="incompatible-title">
      <h2 id="incompatible-title">{t("incompatible.title")}</h2>
      <p>{t("incompatible.body")}</p>
      <ul>
        {#each report.names as name (name)}
          <li>{name}</li>
        {/each}
      </ul>
      <div class="actions">
        <button class="btn outline" onclick={dismiss}>{t("common.cancel")}</button>
        <button class="btn primary" onclick={() => content.disableIncompatibleAndPlay()}>{t("incompatible.confirm")}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    z-index: 40;
  }

  .dialog {
    display: grid;
    gap: 12px;
    width: min(420px, calc(100vw - 32px));
    padding: 22px 22px 18px;
    border-radius: var(--r-l);
  }

  h2 {
    margin: 0;
    font-size: var(--size-xl);
    font-weight: 600;
  }

  p {
    margin: 0;
    color: var(--soft);
    font-size: var(--size-base);
    line-height: 1.45;
  }

  ul {
    display: grid;
    gap: 6px;
    max-height: 180px;
    margin: 0;
    padding: 10px 14px;
    overflow-y: auto;
    border-radius: var(--r-m);
    background: var(--well);
    box-shadow: var(--rim);
    list-style: none;
  }

  li {
    color: var(--warning);
    font-weight: 600;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 6px;
  }
</style>
