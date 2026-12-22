<script lang="ts">
  import { api, type Account } from "../../ipc/api";
  import { dismiss } from "../../utils/dismiss";
  import { t } from "../../i18n/translate.svelte";
  import { accounts } from "../../state/accounts.svelte";
  import { ui } from "../../state/ui.svelte";
  import { accountKind } from "../../i18n/describe";
  import Icon from "../../ui/Icon.svelte";
  import Label from "../../ui/Label.svelte";
  import Avatar from "./Avatar.svelte";

  const SEARCH_FROM = 6;

  let demoName = $state("");
  let prismName = $state<string | null>(null);
  let query = $state("");
  let tint = $state("rgb(60 60 70)");
  let context = $state<{ account: Account; x: number; y: number } | null>(null);

  const active = $derived(accounts.active);
  const others = $derived(accounts.list.entries.filter((entry) => entry.id !== active?.id));
  const needle = $derived(query.trim().toLowerCase());
  const shown = $derived(needle ? others.filter((entry) => entry.name.toLowerCase().includes(needle)) : others);
  const validName = $derived(/^[A-Za-z0-9_]{3,16}$/.test(demoName));

  function close() {
    ui.profilesOpen = false;
    query = "";
  }

  const toggle = () => (ui.profilesOpen ? close() : (ui.profilesOpen = true));

  function openContext(event: MouseEvent, account: Account) {
    event.preventDefault();
    close();
    context = { account, x: event.clientX, y: event.clientY };
  }

  $effect(() => {
    if (!ui.profilesOpen) return;
    void api.prismProfile().then(
      (name) => (prismName = name),
      () => (prismName = null),
    );
  });

  function choose(account: Account) {
    void accounts.select(account.id);
    query = "";
  }

  function addMicrosoft() {
    close();
    void accounts.signIn();
  }

  function addPrism() {
    close();
    void accounts.importPrism();
  }

  async function addDemo(event: SubmitEvent) {
    event.preventDefault();
    if (!validName) return;
    await accounts.addDemo(demoName);
    demoName = "";
  }
</script>

{#if accounts.signingIn}
  <div class="pending">
    <span>{t("profile.finish")}</span>
    <button onclick={() => accounts.cancelSignIn()}>{t("common.cancel")}</button>
  </div>
{:else}
  <div class="profiles" {@attach dismiss(close, () => ui.profilesOpen)}>
    <button class="current" aria-expanded={ui.profilesOpen} onclick={toggle} oncontextmenu={(event) => active && openContext(event, active)}>
      {#if active}
        <Avatar account={active} size={24} />
        <span>{active.name}</span>
      {:else}
        <Icon name="plus" />
        <span>{t("profile.add")}</span>
      {/if}
      <svg class="caret" class:open={ui.profilesOpen} viewBox="0 0 12 12" aria-hidden="true"><path d="M3 4.6 6 7.6l3-3" /></svg>
    </button>

    {#if ui.profilesOpen}
      <div class="panel liquid" role="dialog" aria-label={t("profile.accounts")}>
        {#if active}
          {#await import("./AccountHero.svelte") then { default: AccountHero }}
            <AccountHero account={active} bind:tint />
          {/await}
        {/if}

        {#if others.length > 0}
          <section>
            <div class="heading">
              <Label text={t("profile.others")} />
              <span class="count">{others.length}</span>
            </div>
            {#if others.length >= SEARCH_FROM}
              <input class="find" type="search" placeholder={t("profile.search")} bind:value={query} />
            {/if}
            <ul class="list">
              {#each shown as account (account.id)}
                <li>
                  <button class="account" onclick={() => choose(account)} oncontextmenu={(event) => openContext(event, account)}>
                    <Avatar {account} size={28} />
                    <span class="name">{account.name}</span>
                    <span class="kind">{accountKind(account)}</span>
                    <span class="go">{t("profile.switch")}</span>
                  </button>
                </li>
              {:else}
                <li class="none">{t("profile.noMatch")}</li>
              {/each}
            </ul>
          </section>
        {/if}

        <section>
          <div class="heading"><Label text={t("profile.addTitle")} /></div>
          <div class="sources">
            <button class="source" onclick={addMicrosoft}>
              <svg class="microsoft" viewBox="0 0 21 21" aria-hidden="true"><path fill="#f25022" d="M0 0h10v10H0z" /><path fill="#7fba00" d="M11 0h10v10H11z" /><path fill="#00a4ef" d="M0 11h10v10H0z" /><path fill="#ffb900" d="M11 11h10v10H11z" /></svg>
              Microsoft
            </button>
            {#if prismName}
              <button class="source" title={t("profile.prism", { name: prismName })} onclick={addPrism}>
                <span class="prism" aria-hidden="true"></span>
                <span class="ellipsis">Prism <em class="who">{prismName}</em></span>
              </button>
            {/if}
          </div>
          <form onsubmit={addDemo}>
            <input type="text" maxlength="16" placeholder={t("profile.offlineName")} bind:value={demoName} />
            <button class="btn primary" type="submit" disabled={!validName}>{t("common.add")}</button>
          </form>
        </section>
      </div>
    {/if}
  </div>
{/if}

{#if context}
  {#await import("./AccountMenu.svelte") then { default: AccountMenu }}
    <AccountMenu account={context.account} x={context.x} y={context.y} onclose={() => (context = null)} />
  {/await}
{/if}

<style>
  .profiles {
    position: relative;
  }

  .current,
  .pending {
    display: flex;
    align-items: center;
    height: 38px;
    font-weight: 500;
  }

  .current {
    gap: 8px;
    padding: 0 10px 0 6px;
    border-radius: var(--r-pill);
    corner-shape: round;
    transition: background-color 140ms var(--ease);
  }

  .current:hover,
  .current[aria-expanded="true"] {
    background: var(--raised);
    box-shadow: var(--rim);
  }

  .caret {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: var(--muted);
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 200ms ease;
  }

  .caret.open {
    transform: rotate(180deg);
  }

  .pending {
    gap: 12px;
    padding: 0 8px 0 14px;
  }

  .pending button {
    height: 28px;
    padding: 0 10px;
    border-radius: var(--r-s);
    font-weight: 600;
  }

  .panel {
    position: absolute;
    z-index: 10;
    top: calc(100% + 8px);
    right: 0;
    display: grid;
    gap: 4px;
    width: 316px;
    max-height: calc(100vh - 72px);
    padding: 6px;
    overflow-y: auto;
    border-radius: var(--r-l);
    animation: drop 220ms var(--ease);
    transform-origin: top right;
  }

  section {
    display: grid;
    gap: 6px;
    padding: 8px 6px 6px;
  }

  section + section {
    border-top: 1px solid var(--edge);
  }

  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 6px;
    color: var(--muted);
    font-size: var(--size-sm);
    font-weight: 500;
  }

  .count {
    min-width: 20px;
    padding: 1px 7px;
    border-radius: var(--r-pill);
    corner-shape: round;
    background: var(--well);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  .find,
  .find:focus {
    height: 32px;
    padding: 0 12px;
    border-radius: var(--r-pill);
    corner-shape: round;
    font-size: var(--size-md);
  }

  .list {
    display: grid;
    max-height: 220px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .account {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 44px;
    padding: 0 8px;
    border-radius: var(--r-m);
    text-align: left;
    transition: background-color 140ms var(--ease);
  }

  .account:hover {
    background: var(--raised);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .kind {
    color: var(--muted);
    font-size: var(--size-sm);
  }

  .go {
    display: none;
    color: var(--text);
    font-size: var(--size-sm);
    font-weight: 500;
  }

  .account:hover .kind {
    display: none;
  }

  .account:hover .go {
    display: block;
  }

  .none {
    padding: 10px 8px;
    color: var(--muted);
    font-size: var(--size-md);
  }

  .sources {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 6px;
  }

  .source {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 38px;
    min-width: 0;
    padding: 0 12px;
    border-radius: var(--r-m);
    background: var(--raised);
    box-shadow: var(--rim);
    font-size: var(--size-md);
    font-weight: 500;
    transition: background-color 140ms var(--ease);
  }

  .source:hover {
    background: var(--raised-hover);
  }

  .microsoft {
    flex: none;
    width: 15px;
    height: 15px;
  }

  .prism {
    flex: none;
    width: 14px;
    height: 14px;
    border-radius: var(--r-xs);
    background: conic-gradient(from 200deg, #f4b14b, #e65d5d, #7b6cf0, #3fb7d7, #f4b14b);
  }

  .who {
    color: var(--muted);
    font-style: normal;
    font-weight: 500;
  }

  .ellipsis {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  form {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 6px;
  }

  form input,
  form input:focus {
    height: 36px;
    padding: 0 12px;
    border-radius: var(--r-m);
    font-size: var(--size-md);
  }

  form :global(.btn) {
    height: 36px;
    padding: 0 16px;
  }

  @keyframes drop {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.98);
    }
  }
</style>
