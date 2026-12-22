<script lang="ts">
  import type { Account } from "../../ipc/api";
  import { accountKind } from "../../i18n/describe";
  import { t } from "../../i18n/translate.svelte";
  import { accounts } from "../../state/accounts.svelte";
  import Label from "../../ui/Label.svelte";
  import SkinBust from "./SkinBust.svelte";

  let { account, tint = $bindable() }: { account: Account; tint: string } = $props();

  let armed = $state(false);

  function remove() {
    if (armed) void accounts.signOut(account.id);
    armed = !armed;
  }
</script>

<header class="hero" style:--tint={tint}>
  <span class="floor" aria-hidden="true"></span>
  <SkinBust {account} size={176} onaverage={(color) => (tint = color)} />
  <div class="identity">
    <b>{account.name}</b>
    <span class="badge"><Label text={accountKind(account)} /></span>
  </div>
  <button class="remove" class:armed title={t("profile.remove", { name: account.name })} onclick={remove} onblur={() => (armed = false)}>
    {armed ? t("profile.confirmDelete") : t("profile.signOut")}
  </button>
</header>

<style>
  .hero {
    position: relative;
    display: grid;
    justify-items: center;
    height: 200px;
    overflow: hidden;
    border-radius: var(--r-l);
    background:
      radial-gradient(70% 70% at 50% 34%, color-mix(in oklab, var(--tint) 70%, transparent), transparent 72%),
      linear-gradient(180deg, color-mix(in oklab, var(--tint) 22%, rgb(16 16 18)), rgb(14 14 16));
    transition: --tint 400ms ease;
  }

  .hero :global(.bust) {
    margin-top: 6px;
  }

  .floor {
    position: absolute;
    top: 150px;
    left: 50%;
    width: 120px;
    height: 18px;
    border-radius: 50%;
    corner-shape: round;
    background: radial-gradient(closest-side, rgb(0 0 0 / 55%), transparent);
    transform: translateX(-50%);
  }

  .identity {
    position: absolute;
    right: 14px;
    bottom: 12px;
    left: 14px;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .identity b {
    overflow: hidden;
    font-family: var(--display);
    font-size: var(--size-xl);
    font-weight: 600;
    letter-spacing: var(--tight);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .badge {
    display: flex;
    flex: none;
    align-items: center;
    padding: 3px 8px;
    border-radius: var(--r-pill);
    corner-shape: round;
    background: var(--edge-strong);
    color: var(--soft);
    font-size: var(--size-xs);
    font-weight: 500;
  }

  .remove {
    position: absolute;
    top: 10px;
    right: 10px;
    height: 26px;
    padding: 0 11px;
    border-radius: var(--r-pill);
    corner-shape: round;
    background: rgb(0 0 0 / 35%);
    color: var(--soft);
    font-size: var(--size-sm);
    font-weight: 500;
    transition:
      background-color 140ms var(--ease),
      color 140ms var(--ease);
  }

  .remove:hover {
    background: rgb(0 0 0 / 55%);
    color: var(--text);
  }

  .remove.armed {
    background: var(--danger);
    color: var(--text);
  }
</style>
