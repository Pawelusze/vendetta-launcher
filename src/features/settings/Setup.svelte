<script lang="ts">
  import { untrack } from "svelte";
  import { gigabytes } from "../../utils/format";
  import { languages, setLocale, t } from "../../i18n/translate.svelte";
  import { accounts } from "../../state/accounts.svelte";
  import { settings } from "../../state/settings.svelte";
  import Checkbox from "../../ui/Checkbox.svelte";
  import MemoryField from "./MemoryField.svelte";
  import Label from "../../ui/Label.svelte";
  import Segmented from "../../ui/Segmented.svelte";

  const STEPS = 4;

  let step = $state(0);
  let saving = $state(false);
  let language = $state(untrack(() => settings.current.language));
  let memoryAuto = $state(untrack(() => settings.current.memoryAuto));
  let memory = $state(untrack(() => settings.current.memoryMb));
  let openConsole = $state(untrack(() => settings.current.openConsole));
  let minimizeOnLaunch = $state(untrack(() => settings.current.minimizeOnLaunch));
  let gameTheme = $state(untrack(() => settings.current.gameTheme));
  let gameWidth = $state(untrack(() => settings.current.gameWidth || ""));
  let gameHeight = $state(untrack(() => settings.current.gameHeight || ""));

  const account = $derived(accounts.active && !accounts.active.demo ? accounts.active : null);
  const pixels = (value: string | number) => Number.parseInt(String(value), 10) || 0;

  const save = () =>
    settings.save({
      ...settings.current,
      language,
      memoryAuto,
      memoryMb: memory,
      openConsole,
      minimizeOnLaunch,
      gameTheme,
      gameWidth: pixels(gameWidth),
      gameHeight: pixels(gameHeight),
    });

  function chooseLanguage(value: string) {
    language = value;
    setLocale(value);
  }

  function chooseMemory(value: string) {
    memoryAuto = value === "auto";
    if (!memoryAuto) memory = settings.memoryAdvice.standard;
  }

  async function next() {
    if (saving) return;
    saving = true;
    await save();
    saving = false;
    if (step < STEPS - 1) step += 1;
  }

  async function finish() {
    if (saving) return;
    saving = true;
    await save();
    await settings.completeSetup();
    saving = false;
  }
</script>

<div class="backdrop" data-tauri-drag-region>
  <div class="card" role="dialog" aria-modal="true" aria-label={t("setup.welcome")}>
    <header>
      <svg class="logo" viewBox="0 0 64 64" aria-hidden="true">
        <g stroke-linejoin="round" stroke-width="2.4">
          <path d="M32 10.9 48.6 20.5 32 30.1 15.4 20.5z" fill="var(--text)" fill-opacity=".2" stroke="var(--text)" />
          <path d="M30.45 32.95 13.85 23.35v19.2l16.6 9.6z" fill="var(--text)" fill-opacity=".1" stroke="var(--text)" />
          <path d="M35.15 33.85v14.1l12.2-7.1V26.75z" fill="var(--text)" stroke="var(--text)" />
        </g>
      </svg>
      <div class="steps" aria-hidden="true">
        {#each Array(STEPS) as _, index (index)}
          <span class:done={index <= step}></span>
        {/each}
      </div>
    </header>

    {#if step === 0}
      <section>
        <h2><Label text={t("setup.welcome")} scale={3} /></h2>
        <p>{t("setup.welcomeBody")}</p>
        <div class="group">
          <div class="group-row">
            <span>{t("settings.language")}</span>
            <Segmented
              small
              value={language}
              label={t("settings.language")}
              options={languages}
              onchange={chooseLanguage}
            />
          </div>
        </div>
      </section>
    {:else if step === 1}
      <section>
        <h2><Label text={t("settings.memory")} scale={3} /></h2>
        <p>{t("setup.memoryBody")}</p>
        <div class="group">
          <div class="group-row">
            <div class="group-label">
              <span>{memoryAuto ? `${gigabytes(settings.memoryAdvice.standard)} GB` : `${gigabytes(memory)} GB`}</span>
              {#if memoryAuto}
                <small>
                  {t("setup.memoryAuto", {
                    standard: gigabytes(settings.memoryAdvice.standard),
                    modpack: gigabytes(settings.memoryAdvice.modpack),
                  })}
                </small>
              {/if}
            </div>
            <Segmented
              small
              value={memoryAuto ? "auto" : "custom"}
              label={t("settings.memory")}
              options={[
                { value: "auto", label: t("memory.auto") },
                { value: "custom", label: t("memory.custom") },
              ]}
              onchange={chooseMemory}
            />
          </div>
          {#if !memoryAuto}
            <div class="group-row stacked"><MemoryField bind:value={memory} /></div>
          {/if}
        </div>
      </section>
    {:else if step === 2}
      <section>
        <h2><Label text={t("setup.gameTitle")} scale={3} /></h2>
        <div class="group">
          <div class="group-row">
            <span>{t("settings.gameWindow")}</span>
            <div class="size">
              <input type="text" inputmode="numeric" maxlength="4" placeholder="854" aria-label={t("settings.gameWindow")} bind:value={gameWidth} />
              ×
              <input type="text" inputmode="numeric" maxlength="4" placeholder="480" aria-label={t("settings.gameWindow")} bind:value={gameHeight} />
            </div>
          </div>
          <div class="group-row"><Checkbox bind:checked={openConsole} label={t("settings.openConsole")} /></div>
          <div class="group-row"><Checkbox bind:checked={minimizeOnLaunch} label={t("settings.minimize")} /></div>
          <div class="group-row"><Checkbox bind:checked={gameTheme} label={t("settings.gameTheme")} /></div>
        </div>
      </section>
    {:else}
      <section>
        <h2><Label text={t("setup.accountTitle")} scale={3} /></h2>
        <p>{t("setup.accountBody")}</p>
        {#if account}
          <div class="group">
            <div class="group-row"><span>{t("setup.signedIn", { name: account.name })}</span></div>
          </div>
        {:else}
          <button class="btn primary wide" disabled={accounts.signingIn} onclick={() => accounts.signIn()}>{t("setup.signIn")}</button>
        {/if}
      </section>
    {/if}

    <footer>
      {#if step > 0}
        <button class="btn" onclick={() => (step -= 1)}>{t("setup.back")}</button>
      {:else}
        <span></span>
      {/if}
      {#if step < STEPS - 1}
        <button class="btn primary" disabled={saving} onclick={next}>{t("setup.next")}</button>
      {:else}
        <div class="end">
          {#if !account}<button class="btn" disabled={saving} onclick={finish}>{t("setup.skip")}</button>{/if}
          <button class="btn primary" disabled={saving || (!account && accounts.signingIn)} onclick={finish}>{t("setup.finish")}</button>
        </div>
      {/if}
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    z-index: 60;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 24px;
    background:
      radial-gradient(65% 55% at 50% 0%, rgb(255 255 255 / 4%), transparent 70%),
      var(--bg);
    animation: fade-in 220ms ease-out;
  }

  .card {
    display: grid;
    gap: 22px;
    width: min(460px, 100%);
    padding: 26px 28px 24px;
    border-radius: var(--r-xl);
    background: var(--bg);
    box-shadow:
      inset 0 0 0 1px var(--edge),
      0 24px 64px rgb(0 0 0 / 60%);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .logo {
    width: 38px;
    height: 38px;
  }

  .steps {
    display: flex;
    gap: 6px;
  }

  .steps span {
    width: 22px;
    height: 4px;
    border-radius: var(--r-xs);
    background: var(--surface);
    transition: background-color 200ms ease;
  }

  .steps span.done {
    background: var(--accent);
  }

  section {
    display: grid;
    gap: 14px;
    min-height: 178px;
    align-content: start;
  }

  h2 {
    margin: 0;
  }

  p {
    margin: 0;
    color: var(--muted);
    line-height: 1.45;
  }

  .size {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
  }

  .size input {
    width: 72px;
    height: 32px;
    text-align: center;
  }

  .wide {
    justify-self: start;
  }

  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .end {
    display: flex;
    gap: 8px;
  }
</style>
