<script lang="ts">
  import Icon from "../../ui/Icon.svelte";
  import { t } from "../../i18n/translate.svelte";
  import { notices } from "../../state/notices.svelte";

  const AUTO_HIDE_MS = 7000;

  const notice = $derived(notices.current);

  $effect(() => {
    if (!notice || notice.action) return;
    const timer = setTimeout(() => notices.dismiss(), AUTO_HIDE_MS);
    return () => clearTimeout(timer);
  });
</script>

{#if notice}
  <div class="notice liquid" role="alert">
    <span>{notice.message}</span>
    {#if notice.action}
      <button class="action" onclick={notice.action.run}>{notice.action.label}</button>
    {/if}
    <button class="close" aria-label={t("common.close")} onclick={() => notices.dismiss()}>
      <Icon name="close" scale={1.5} />
    </button>
  </div>
{/if}

<style>
  .notice {
    position: fixed;
    z-index: 40;
    bottom: 20px;
    left: 0;
    right: 0;
    display: flex;
    width: fit-content;
    margin-inline: auto;
    align-items: center;
    gap: 14px;
    max-width: min(620px, calc(100% - 40px));
    padding: 12px 12px 12px 20px;
    border-radius: var(--r-m);
    user-select: text;
    -webkit-user-select: text;
  }

  .action {
    flex: none;
    color: var(--text);
    font-weight: 600;
  }

  .close {
    display: grid;
    flex: none;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    corner-shape: round;
    color: var(--muted);
  }

  .close:hover {
    color: var(--text);
  }
</style>
