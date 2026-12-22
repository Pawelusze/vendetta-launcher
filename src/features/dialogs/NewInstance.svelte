<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import type { LoaderKind } from "../../ipc/api";
  import { backgroundFor } from "../../render/art";
  import { t } from "../../i18n/translate.svelte";
  import { instances } from "../../state/instances.svelte";
  import { ui } from "../../state/ui.svelte";
  import { loaderNames } from "../../i18n/describe";
  import Checkbox from "../../ui/Checkbox.svelte";
  import Icon from "../../ui/Icon.svelte";
  import Label from "../../ui/Label.svelte";
  import Segmented from "../../ui/Segmented.svelte";
  import Select from "../../ui/Select.svelte";

  type Choice = LoaderKind | "vanilla";

  const choices: { value: Choice; label: string }[] = [
    { value: "vanilla", label: "Vanilla" },
    ...(Object.entries(loaderNames) as [LoaderKind, string][]).map(([value, label]) => ({ value, label })),
  ];

  let name = $state("");
  let version = $state(instances.catalog?.latest.release ?? "");
  let loader = $state<Choice>("vanilla");
  let snapshots = $state(false);
  let saving = $state(false);

  instances.ensureCatalog();

  const versions = $derived((instances.catalog?.versions ?? []).filter((entry) => snapshots || entry.kind === "release").map((entry) => entry.id));
  const index = $derived(versions.indexOf(version));
  const older = $derived(versions.map((id) => ({ value: id, label: id })));
  const art = $derived(backgroundFor(version || "26.4", null));
  const placeholder = $derived(version ? t("new.placeholder", { version }) : t("new.name"));

  $effect(() => {
    const first = versions[0];
    if (first && !versions.includes(version)) version = first;
  });

  const close = () => (ui.creating = false);

  function step(delta: number) {
    const next = versions[Math.min(versions.length - 1, Math.max(0, index + delta))];
    if (next) version = next;
  }

  let lastWheel = 0;

  function onWheel(event: WheelEvent) {
    const now = performance.now();
    if (now - lastWheel < 90 || Math.abs(event.deltaY) < 2) return;
    lastWheel = now;
    step(event.deltaY > 0 ? 1 : -1);
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    saving = true;
    await instances.create(name.trim() || t("new.placeholder", { version }), version, loader === "vanilla" ? null : loader);
    saving = false;
  }

  async function pickFile() {
    const path = await open({ multiple: false, filters: [{ name: "Minecraft", extensions: ["mrpack", "zip"] }] });
    if (typeof path === "string") await instances.importArchive(path);
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    event.preventDefault();
    close();
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="overlay backdrop" role="presentation" onclick={(event) => event.target === event.currentTarget && close()}>
  <form aria-label={t("new.title")} onsubmit={submit}>
    <div class="banner">
      {#key art}
        <img src={art} alt="" decoding="async" />
      {/key}
      <button type="button" class="close circle" aria-label={t("common.close")} onclick={close}><Icon name="close" /></button>
      <!-- svelte-ignore a11y_autofocus -->
      <input class="name" type="text" maxlength="48" {placeholder} autofocus bind:value={name} aria-label={t("new.name")} />
    </div>

    <div class="content">
      <div class="field">
        <span class="label"><Label text={t("new.version")} /></span>
        <div class="version-bar">
          <div class="stepper" onwheel={onWheel}>
            <button type="button" class="arrow" aria-label={t("new.newer")} disabled={index <= 0} onclick={() => step(-1)}>
              <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M7.5 3 4.5 6l3 3" /></svg>
            </button>
            <div class="picker">
              <Select quiet bind:value={version} options={older} label={t("new.allVersions")} display={version || "…"} />
            </div>
            <button type="button" class="arrow" aria-label={t("new.older")} disabled={index >= versions.length - 1} onclick={() => step(1)}>
              <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M4.5 3 7.5 6l-3 3" /></svg>
            </button>
          </div>
          <div class="snapshots">
            <Checkbox bind:checked={snapshots} label={t("new.snapshots")} />
          </div>
        </div>
      </div>

      <div class="field">
        <span class="label"><Label text={t("new.loader")} /></span>
        <Segmented bind:value={loader} label={t("new.loader")} options={choices} />
      </div>

      <div class="actions">
        <div class="secondary">
          <button type="button" class="alt" onclick={() => ui.discover()}>{t("new.pack")}</button>
          <span class="dot" aria-hidden="true"></span>
          <button type="button" class="alt" onclick={pickFile}>{t("new.import")}</button>
        </div>
        <button type="submit" class="btn primary" disabled={saving || !version}>
          {saving ? t("new.creating") : t("new.create")}
        </button>
      </div>
    </div>
  </form>
</div>

<style>
  .backdrop {
    z-index: 30;
  }

  form {
    display: grid;
    width: min(528px, calc(100vw - 32px));
    overflow: hidden;
    border-radius: var(--r-xl);
    background: var(--bg);
    box-shadow:
      inset 0 0 0 1px var(--edge),
      0 24px 64px rgb(0 0 0 / 60%);
  }

  .banner {
    position: relative;
    height: 148px;
    overflow: hidden;
  }

  .banner img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    animation: fade-in 400ms ease-out;
  }

  .banner::after {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      180deg,
      rgb(3 0 0 / 8%) 0%,
      rgb(3 0 0 / 42%) 42%,
      rgb(3 0 0 / 88%) 78%,
      var(--bg) 100%
    );
    content: "";
  }

  .close {
    position: absolute;
    z-index: 2;
    top: 14px;
    right: 14px;
    background: rgb(8 6 7 / 55%);
    -webkit-backdrop-filter: blur(12px);
    backdrop-filter: blur(12px);
  }

  .name,
  .name:focus {
    position: absolute;
    z-index: 1;
    right: 22px;
    bottom: 10px;
    left: 22px;
    height: 44px;
    padding: 0;
    background: none;
    box-shadow: none;
    color: var(--text);
    font-family: var(--display);
    font-size: var(--size-2xl);
    font-weight: 600;
    letter-spacing: var(--tight);
  }

  .name::placeholder {
    color: var(--muted);
  }

  .content {
    display: grid;
    gap: 18px;
    padding: 14px 22px 20px;
    background: var(--bg);
  }

  .field {
    display: grid;
    grid-template-columns: 72px minmax(0, 1fr);
    align-items: center;
    gap: 12px;
  }

  .label {
    opacity: 0.55;
  }

  .version-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-width: 0;
  }

  .stepper {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    height: 36px;
    padding: 0 4px;
    border-radius: var(--r-pill);
    corner-shape: round;
    background: var(--raised);
    box-shadow: var(--rim);
  }

  .arrow {
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    corner-shape: round;
    color: var(--muted);
    transition:
      background-color 140ms var(--ease),
      color 140ms var(--ease);
  }

  .arrow:hover:enabled {
    background: var(--raised-hover);
    color: var(--text);
  }

  .arrow:disabled {
    opacity: 0.25;
  }

  .arrow svg {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .picker :global(.trigger) {
    height: 28px;
    padding: 0 8px 0 10px;
    border-radius: var(--r-pill);
    corner-shape: round;
    color: var(--text);
    font-size: var(--size-base);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }

  .snapshots {
    display: flex;
    flex: none;
    align-items: center;
  }

  .snapshots :global(button) {
    color: var(--soft);
    font-size: var(--size-md);
  }

  .snapshots :global(button:hover) {
    color: var(--text);
  }

  .actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 4px;
    padding-top: 16px;
    border-top: 1px solid var(--edge);
  }

  .secondary {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .alt {
    padding: 4px 0;
    color: var(--muted);
    font-size: var(--size-md);
    font-weight: 500;
    white-space: nowrap;
    transition: color 140ms var(--ease);
  }

  .alt:hover {
    color: var(--text);
  }

  .dot {
    width: 3px;
    height: 3px;
    flex: none;
    border-radius: 50%;
    corner-shape: round;
    background: var(--faint);
  }

  .actions .btn {
    min-width: 108px;
  }
</style>
