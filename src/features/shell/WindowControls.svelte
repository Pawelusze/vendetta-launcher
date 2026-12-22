<script lang="ts">
  import Icon from "../../ui/Icon.svelte";
  import { t } from "../../i18n/translate.svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";

  const appWindow = getCurrentWindow();
</script>

<div class="controls">
  <button aria-label={t("window.minimize")} onclick={() => appWindow.minimize()}>
    <Icon name="minimize" scale={1.5} />
  </button>
  <button aria-label={t("window.maximize")} onclick={() => appWindow.toggleMaximize()}>
    <Icon name="maximize" scale={1.5} />
  </button>
  <button class="close" aria-label={t("common.close")} onclick={() => appWindow.close()}>
    <Icon name="close" scale={1.5} />
  </button>
</div>

<style>
  .controls {
    display: flex;
    gap: 2px;
    margin-left: 12px;
  }

  button {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: var(--r-s);
    color: var(--muted);
  }

  button:hover {
    background: var(--raised);
    color: var(--text);
  }

  .close:hover {
    background: var(--danger);
    color: white;
  }
</style>
