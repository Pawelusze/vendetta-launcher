<script lang="ts">
  import type { CopyPart, Instance } from "../../ipc/api";
  import { t, type MessageKey } from "../../i18n/translate.svelte";
  import { instances } from "../../state/instances.svelte";
  import { ui } from "../../state/ui.svelte";
  import Checkbox from "../../ui/Checkbox.svelte";

  let { instance }: { instance: Instance } = $props();

  const parts: { value: CopyPart; label: MessageKey }[] = [
    { value: "worlds", label: "copy.worlds" },
    { value: "servers", label: "copy.servers" },
    { value: "mods", label: "copy.mods" },
    { value: "textures", label: "copy.textures" },
    { value: "shaders", label: "copy.shaders" },
    { value: "settings", label: "copy.settings" },
    { value: "screenshots", label: "copy.screenshots" },
  ];

  let name = $derived(t("instance.copyName", { name: instance.name }));
  let chosen = $state(Object.fromEntries(parts.map((part) => [part.value, true])) as Record<CopyPart, boolean>);

  const close = () => (ui.duplicating = null);

  function submit(event: SubmitEvent) {
    event.preventDefault();
    const selected = parts.filter((part) => chosen[part.value]).map((part) => part.value);
    void instances.duplicate(instance.id, name.trim() || instance.name, selected);
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    event.preventDefault();
    close();
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="overlay backdrop" role="presentation" onclick={(event) => event.target === event.currentTarget && close()}>
  <form class="dialog liquid" aria-label={t("copy.title")} onsubmit={submit}>
    <h2>{t("copy.title")}</h2>
    <!-- svelte-ignore a11y_autofocus -->
    <input type="text" maxlength="48" aria-label={t("instance.name")} autofocus bind:value={name} />
    <div class="group">
      {#each parts as part (part.value)}
        <div class="group-row"><Checkbox bind:checked={chosen[part.value]} label={t(part.label)} /></div>
      {/each}
    </div>
    <div class="actions">
      <button type="button" class="btn outline" onclick={close}>{t("common.cancel")}</button>
      <button type="submit" class="btn primary">{t("instance.duplicate")}</button>
    </div>
  </form>
</div>

<style>
  .backdrop {
    z-index: 40;
  }

  .dialog {
    display: grid;
    gap: 14px;
    width: min(380px, calc(100vw - 32px));
    padding: 22px;
    border-radius: var(--r-l);
  }

  h2 {
    margin: 0;
    font-size: var(--size-xl);
    font-weight: 600;
  }

  .group-row {
    min-height: 42px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
  }
</style>
