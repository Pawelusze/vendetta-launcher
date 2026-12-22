<script lang="ts">
  import { t } from "../../i18n/translate.svelte";
  import { api } from "../../ipc/api";
  import { instances } from "../../state/instances.svelte";
  import { settings } from "../../state/settings.svelte";
  import { ui } from "../../state/ui.svelte";
  import ProfileMenu from "../accounts/ProfileMenu.svelte";
  import Segmented from "../../ui/Segmented.svelte";
  import WindowControls from "./WindowControls.svelte";

  const nativeControls = navigator.userAgent.includes("Mac");

  function openConsole() {
    if (instances.selected) void api.openConsole(instances.selected.id);
  }
</script>

<header data-tauri-drag-region>
  <Segmented
    bind:value={ui.view}
    label={t("nav.start")}
    options={[
      { value: "home", label: t("nav.start") },
      { value: "discover", label: t("nav.modpacks") },
    ]}
  />
  <div class="actions">
    <button class="icon" aria-label={t("nav.update")} title={t("nav.update")} onclick={() => settings.checkForUpdates()}>
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M4 13.5v2.8A3.7 3.7 0 0 0 7.7 20h8.6a3.7 3.7 0 0 0 3.7-3.7v-2.8" />
        <path d="M12 3.8v10.4M7.9 10.3l4.1 4.1 4.1-4.1" />
      </svg>
    </button>
    <button class="icon" aria-label={t("nav.console")} title={t("nav.console")} disabled={!instances.selected} onclick={openConsole}>
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <rect x="3" y="4.2" width="18" height="15.6" rx="4.2" />
        <path d="m7.6 9.6 2.8 2.4-2.8 2.4" />
        <rect class="solid" x="12.6" y="13.4" width="4.4" height="2" rx="1" />
      </svg>
    </button>
    <button class="icon" aria-label={t("nav.settings")} title={t("nav.settings")} onclick={() => (ui.settingsOpen = true)}>
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <rect x="3" y="3.8" width="18" height="7" rx="3.5" />
        <rect x="3" y="13.2" width="18" height="7" rx="3.5" />
        <circle class="solid" cx="17.5" cy="7.3" r="2" />
        <circle class="solid" cx="6.5" cy="16.7" r="2" />
      </svg>
    </button>
    <ProfileMenu />
    {#if !nativeControls}
      <WindowControls />
    {/if}
  </div>
</header>

<style>
  header {
    position: relative;
    z-index: 5;
    display: flex;
    align-items: center;
    gap: 22px;
    padding: 0 22px 0 28px;
  }

  :global(html[data-platform="mac"]) header {
    padding-left: 92px;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-left: auto;
  }

  .icon {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    corner-shape: round;
    color: var(--soft);
    transition:
      color 140ms var(--ease),
      background-color 140ms var(--ease),
      box-shadow 140ms var(--ease);
  }

  .icon:hover:enabled {
    background: var(--raised);
    box-shadow: var(--rim);
    color: var(--text);
  }

  .icon:disabled {
    color: var(--faint);
  }

  .icon:last-of-type {
    margin-right: 4px;
  }

  svg {
    width: 20px;
    height: 20px;
    overflow: visible;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .solid {
    fill: currentColor;
    stroke: none;
  }
</style>
