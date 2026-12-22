<script lang="ts">
  import type { Instance } from "../../ipc/api";
  import { t } from "../../i18n/translate.svelte";
  import { instances } from "../../state/instances.svelte";
  import { ui } from "../../state/ui.svelte";
  import ContextMenu from "../../ui/ContextMenu.svelte";

  let {
    instance,
    x,
    y,
    onrename,
    onclose,
    manage: showManage = true,
  }: { instance: Instance; x: number; y: number; onrename: () => void; onclose: () => void; manage?: boolean } = $props();

  let armed = $state(false);

  const busy = $derived(instances.isBusy(instance.id));

  function act(run: () => void) {
    run();
    onclose();
  }

  function manage() {
    instances.select(instance.id);
    ui.drawer = true;
  }

  function rename() {
    instances.select(instance.id);
    onrename();
  }

  function erase() {
    if (armed) {
      void instances.remove(instance.id);
      onclose();
    }
    armed = true;
  }
</script>

<ContextMenu label={instance.name} {x} {y} height={192} {onclose}>
  {#if showManage}
    <button role="menuitem" onclick={() => act(manage)}>{t("menu.manage")}</button>
  {/if}
  <button role="menuitem" onclick={() => act(rename)}>{t("menu.rename")}</button>
  <button role="menuitem" onclick={() => act(() => (ui.duplicating = instance))}>{t("instance.duplicate")}</button>
  <button role="menuitem" onclick={() => act(() => instances.openDirectory(instance.id))}>{t("instance.openFolder")}</button>
  <hr />
  <button role="menuitem" class="danger" class:armed disabled={busy} onclick={erase}>
    {armed ? t("instance.confirmDelete") : t("instance.delete")}
  </button>
</ContextMenu>
