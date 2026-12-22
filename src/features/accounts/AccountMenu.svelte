<script lang="ts">
  import { untrack } from "svelte";
  import type { Account } from "../../ipc/api";
  import { t } from "../../i18n/translate.svelte";
  import { accounts } from "../../state/accounts.svelte";
  import ContextMenu from "../../ui/ContextMenu.svelte";

  const NAME = /^[A-Za-z0-9_]{3,16}$/;

  let { account, x, y, onclose }: { account: Account; x: number; y: number; onclose: () => void } = $props();

  let renaming = $state(false);
  let name = $state(untrack(() => account.name));
  let armed = $state(false);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!NAME.test(name)) return;
    await accounts.rename(account.id, name);
    onclose();
  }

  function erase() {
    if (armed) {
      void accounts.signOut(account.id);
      onclose();
    }
    armed = true;
  }
</script>

<ContextMenu label={account.name} {x} {y} height={120} {onclose}>
  {#if renaming}
    <form onsubmit={save}>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="text" maxlength="16" autofocus bind:value={name} aria-label={t("profile.rename")} />
    </form>
  {:else}
    {#if account.demo}
      <button role="menuitem" onclick={() => (renaming = true)}>{t("profile.rename")}</button>
    {/if}
    <button role="menuitem" class="danger" class:armed onclick={erase}>
      {armed ? t("profile.confirmDelete") : t("profile.delete")}
    </button>
  {/if}
</ContextMenu>

<style>
  form input {
    width: 100%;
    height: 34px;
  }
</style>
