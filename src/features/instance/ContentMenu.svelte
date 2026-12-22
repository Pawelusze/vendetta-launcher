<script lang="ts">
  import { api, type ContentItem } from "../../ipc/api";
  import { t } from "../../i18n/translate.svelte";
  import ContextMenu from "../../ui/ContextMenu.svelte";

  let {
    item,
    instance,
    locked,
    x,
    y,
    ontoggle,
    onremove,
    onclose,
  }: {
    item: ContentItem;
    instance: string;
    locked: boolean;
    x: number;
    y: number;
    ontoggle: () => void;
    onremove: () => void;
    onclose: () => void;
  } = $props();

  let armed = $state(false);

  const height = $derived((item.projectId ? 4 : 3) * 34 + 21);

  function act(run: () => void) {
    run();
    onclose();
  }

  function uninstall() {
    if (armed) act(onremove);
    else armed = true;
  }
</script>

<ContextMenu label={item.title} {x} {y} width={230} {height} {onclose}>
  <span class="title">{item.title}</span>
  {#if item.projectId}
    {@const project = item.projectId}
    <button role="menuitem" onclick={() => act(() => void api.openModrinthProject(project))}>{t("contentMenu.modrinth")}</button>
  {/if}
  <button role="menuitem" onclick={() => act(() => void api.revealContent(instance, item.file))}>{t("contentMenu.reveal")}</button>
  <button role="menuitem" disabled={locked} onclick={() => act(ontoggle)}>{item.enabled ? t("contentMenu.disable") : t("contentMenu.enable")}</button>
  <hr />
  <button role="menuitem" class="danger" class:armed disabled={locked} onclick={uninstall}>
    {armed ? t("contentMenu.confirm") : t("contentMenu.uninstall")}
  </button>
</ContextMenu>

<style>
  .title {
    overflow: hidden;
    padding: 4px 10px 6px;
    color: var(--muted);
    font-size: var(--size-sm);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  button:disabled {
    opacity: 0.45;
  }
</style>
