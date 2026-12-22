<script lang="ts">
  import "../../styles/mono.css";
  import { onMount, untrack } from "svelte";
  import { api } from "../../ipc/api";
  import { gigabytes } from "../../utils/format";
  import { glass } from "../../render/glass";
  import { languages, t } from "../../i18n/translate.svelte";
  import { settings } from "../../state/settings.svelte";
  import { ui } from "../../state/ui.svelte";
  import Checkbox from "../../ui/Checkbox.svelte";
  import Icon from "../../ui/Icon.svelte";
  import MemoryField from "./MemoryField.svelte";
  import Label from "../../ui/Label.svelte";
  import Segmented from "../../ui/Segmented.svelte";
  import Select from "../../ui/Select.svelte";

  let memoryAuto = $state(untrack(() => settings.current.memoryAuto));
  let memory = $state(untrack(() => settings.current.memoryMb));
  let jvmArgs = $state(untrack(() => settings.current.jvmArgs));
  let javaPath = $state(untrack(() => settings.current.javaPath));
  let clientId = $state(untrack(() => settings.current.msClientId));
  let language = $state(untrack(() => settings.current.language));
  let openConsole = $state(untrack(() => settings.current.openConsole));
  let minimizeOnLaunch = $state(untrack(() => settings.current.minimizeOnLaunch));
  let gameTheme = $state(untrack(() => settings.current.gameTheme));
  let gameWidth = $state(untrack(() => settings.current.gameWidth || ""));
  let gameHeight = $state(untrack(() => settings.current.gameHeight || ""));
  let version = $state("");
  let instancesPath = $state("");

  const pixels = (value: string | number) => Number.parseInt(String(value), 10) || 0;

  onMount(() => {
    void api.appVersion().then((value) => (version = value));
    void api.instancesPath().then((value) => (instancesPath = value));
  });

  const close = () => (ui.settingsOpen = false);
  const save = () =>
    settings.save({
      memoryAuto,
      memoryMb: memory,
      jvmArgs,
      javaPath,
      msClientId: clientId,
      language,
      openConsole,
      minimizeOnLaunch,
      gameTheme,
      gameWidth: pixels(gameWidth),
      gameHeight: pixels(gameHeight),
    });

  function toggleMemory() {
    memoryAuto = !memoryAuto;
    if (!memoryAuto) memory = settings.memoryAdvice.standard;
    void save();
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    event.preventDefault();
    close();
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="backdrop" role="presentation" onclick={(event) => event.target === event.currentTarget && close()}>
  <aside aria-label={t("settings.title")} {@attach glass({ radius: 26, shade: 0.13 })}>
    <header>
      <div class="title">
        <h2 aria-label={t("settings.title")}><Label text={t("settings.title")} scale={3} /></h2>
        {#if version}<span class="build">Vendetta {version}</span>{/if}
      </div>
      <button class="close circle" aria-label={t("common.close")} onclick={close}><Icon name="close" /></button>
    </header>

    <section>
      <h3><Label text={t("settings.sectionGame")} /></h3>
      <div class="group">
        <div class="group-row">
          <div class="group-label">
            <span>{t("settings.memory")}</span>
            {#if memoryAuto}<small>{t("settings.memoryPacks", { value: gigabytes(settings.memoryAdvice.modpack) })}</small>{/if}
          </div>
          <div class="value">
            {#if memoryAuto}<b>{gigabytes(settings.memoryAdvice.standard)} GB</b>{/if}
            <Segmented
              small
              value={memoryAuto ? "auto" : "custom"}
              label={t("settings.memory")}
              options={[
                { value: "auto", label: t("memory.auto") },
                { value: "custom", label: t("memory.custom") },
              ]}
              onchange={toggleMemory}
            />
          </div>
        </div>
        {#if !memoryAuto}
          <div class="group-row stacked"><MemoryField bind:value={memory} onchange={save} /></div>
        {/if}
        <div class="group-row">
          <span>{t("settings.gameWindow")}</span>
          <div class="size">
            <input type="text" inputmode="numeric" maxlength="4" placeholder="854" aria-label={t("settings.gameWindow")} bind:value={gameWidth} onblur={save} />
            ×
            <input type="text" inputmode="numeric" maxlength="4" placeholder="480" aria-label={t("settings.gameWindow")} bind:value={gameHeight} onblur={save} />
          </div>
        </div>
        <div class="group-row"><Checkbox bind:checked={openConsole} label={t("settings.openConsole")} onchange={save} /></div>
        <div class="group-row"><Checkbox bind:checked={minimizeOnLaunch} label={t("settings.minimize")} onchange={save} /></div>
        <div class="group-row"><Checkbox bind:checked={gameTheme} label={t("settings.gameTheme")} onchange={save} /></div>
      </div>
    </section>

    <section>
      <h3><Label text="Java" /></h3>
      <div class="group">
        <label class="group-row stacked">
          <span>{t("settings.jvmArgs")}</span>
          <input type="text" placeholder={t("settings.jvmPlaceholder")} bind:value={jvmArgs} onblur={save} />
        </label>
        <label class="group-row stacked">
          <span>{t("settings.javaPath")}</span>
          <input type="text" placeholder={t("settings.javaPlaceholder")} bind:value={javaPath} onblur={save} />
        </label>
      </div>
    </section>

    <section>
      <h3><Label text={t("settings.sectionLauncher")} /></h3>
      <div class="group">
        <label class="group-row stacked">
          <span class="split">
            {t("settings.clientId")}
            <button type="button" class="link" onclick={() => api.openMicrosoftSetup()}>{t("settings.howTo")}</button>
          </span>
          <input type="text" placeholder={t("settings.clientPlaceholder")} bind:value={clientId} onblur={save} />
        </label>
        <div class="group-row stacked">
          <span class="split">
            {t("settings.instancesFolder")}
            <button type="button" class="link" onclick={() => api.openInstancesDir()}>{t("settings.open")}</button>
          </span>
          <code>{instancesPath}</code>
        </div>
        <div class="group-row">
          <span>{t("settings.language")}</span>
          <div class="language">
            <Select bind:value={language} options={languages} label={t("settings.language")} onchange={save} />
          </div>
        </div>
        <div class="group-row">
          <span>{t("settings.version")}</span>
          <button class="link" onclick={() => settings.checkForUpdates()}>{t("settings.update")}</button>
        </div>
      </div>
    </section>
  </aside>
</div>

<style>
  .backdrop {
    position: fixed;
    z-index: 25;
    inset: 0;
    display: flex;
    justify-content: flex-end;
    padding: 56px 12px 12px;
    animation: fade-in 180ms ease-out;
  }

  aside {
    display: flex;
    flex-direction: column;
    gap: 26px;
    width: min(440px, 100%);
    padding: 24px 26px 26px;
    overflow-y: auto;
    border-radius: var(--r-xl);
  }

  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
  }

  .title {
    display: grid;
    gap: 6px;
  }

  h2 {
    margin: 0;
    line-height: 1;
  }

  .build {
    color: var(--muted);
    font-size: var(--size-md);
  }

  section {
    display: grid;
    gap: 10px;
  }

  .value {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .value b {
    font-size: var(--size-xl);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .split {
    display: flex;
    justify-content: space-between;
  }

  h3 {
    margin: 0;
  }

  .close {
    width: 30px;
    height: 30px;
    color: var(--muted);
  }

  .close:hover {
    color: var(--text);
  }

  code {
    font-family: var(--mono);
    font-size: var(--size-xs);
    line-height: 1.5;
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }

  .size {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--muted);
  }

  .size input {
    width: 92px;
    text-align: center;
  }

  .language {
    width: 140px;
  }

  .link {
    font-weight: 500;
  }
</style>
