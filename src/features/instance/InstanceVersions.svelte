<script lang="ts">
  import { untrack } from "svelte";
  import { api, type Compatibility, type Instance, type LoaderKind, type LwjglVersions } from "../../ipc/api";
  import { t } from "../../i18n/translate.svelte";
  import { instances } from "../../state/instances.svelte";
  import { loaderNames } from "../../i18n/describe";
  import Select from "../../ui/Select.svelte";

  type Choice = LoaderKind | "vanilla";

  const VANILLA = "vanilla";
  const AUTO = "";

  let { instance }: { instance: Instance } = $props();

  instances.ensureCatalog();

  let game = $state(untrack(() => instance.gameVersion));
  let kind = $state<Choice>(untrack(() => instance.loader?.kind ?? VANILLA));
  let loaderVersion = $state(untrack(() => instance.loader?.version ?? ""));
  let lwjgl = $state(untrack(() => instance.lwjgl ?? AUTO));
  let loaderOptions = $state<string[]>([]);
  let lwjglInfo = $state<LwjglVersions | null>(null);
  let report = $state<Compatibility | null>(null);
  let checking = $state(false);
  let unreachable = $state(false);
  let applying = $state(false);

  const versions = $derived(instances.catalog?.versions ?? []);
  const gameOptions = $derived(
    versions
      .filter((entry) => entry.kind === "release" || entry.id === instance.gameVersion)
      .map((entry) => ({ value: entry.id, label: entry.id })),
  );
  const kindOptions: { value: Choice; label: string }[] = [
    { value: VANILLA, label: "Vanilla" },
    ...(Object.entries(loaderNames) as [LoaderKind, string][]).map(([value, label]) => ({ value, label })),
  ];
  const loaderSelect = $derived(loaderOptions.map((value) => ({ value, label: value })));
  const lwjglSelect = $derived([
    { value: AUTO, label: t("versions.default", { version: lwjglInfo?.default ?? "" }) },
    ...(lwjglInfo?.options ?? []).filter((value) => value !== lwjglInfo?.default).map((value) => ({ value, label: value })),
  ]);

  const chosenLoader = $derived<LoaderKind | null>(kind === VANILLA ? null : kind);
  const missingLoader = $derived(chosenLoader !== null && loaderOptions.length === 0 && !checking && !unreachable);
  const dirty = $derived(
    game !== instance.gameVersion ||
      kind !== (instance.loader?.kind ?? VANILLA) ||
      (chosenLoader !== null && loaderVersion !== instance.loader?.version) ||
      lwjgl !== (instance.lwjgl ?? AUTO),
  );
  const older = $derived(
    versions.findIndex((entry) => entry.id === game) > versions.findIndex((entry) => entry.id === instance.gameVersion),
  );
  const busy = $derived(instances.isBusy(instance.id));

  let ticket = 0;

  $effect(() => {
    const targetGame = game;
    const targetLoader = chosenLoader;
    const id = untrack(() => instance.id);
    const current = ++ticket;
    checking = true;
    report = null;
    void (async () => {
      const [available, checked, libraries] = await Promise.all([
        targetLoader ? api.loaderVersions(targetLoader, targetGame).catch(() => null) : Promise.resolve<string[]>([]),
        api.checkCompatibility(id, targetGame, targetLoader).catch(() => null),
        api.lwjglVersions(targetGame).catch(() => null),
      ]);
      if (current !== ticket) return;
      const installed = untrack(() => instance.loader);
      const same = targetGame === untrack(() => instance.gameVersion) && targetLoader === (installed?.kind ?? null);
      const listed = available ?? [];
      const keeps = same && installed && !listed.includes(installed.version);
      loaderOptions = keeps ? [installed.version, ...listed] : listed;
      unreachable = available === null;
      if (!loaderOptions.includes(untrack(() => loaderVersion))) loaderVersion = loaderOptions[0] ?? "";
      lwjglInfo = libraries;
      if (untrack(() => lwjgl) !== AUTO && !libraries?.options.includes(untrack(() => lwjgl))) lwjgl = AUTO;
      report = checked;
      checking = false;
    })();
  });

  async function apply() {
    applying = true;
    await instances.changeVersions(
      instance.id,
      game,
      chosenLoader ? { kind: chosenLoader, version: loaderVersion } : null,
      lwjgl || null,
    );
    applying = false;
  }
</script>

<div class="versions">
  <div class="row">
    <span>Minecraft</span>
    <div class="picker"><Select bind:value={game} options={gameOptions} label="Minecraft" /></div>
  </div>
  <div class="row">
    <span>{t("versions.loader")}</span>
    <div class="picker"><Select bind:value={kind} options={kindOptions} label={t("versions.loader")} /></div>
  </div>
  {#if chosenLoader && loaderSelect.length > 0}
    <div class="row">
      <span>{t("versions.loaderVersion")}</span>
      <div class="picker"><Select bind:value={loaderVersion} options={loaderSelect} label={t("versions.loaderVersion")} /></div>
    </div>
  {/if}
  {#if lwjglInfo?.default}
    <div class="row">
      <span>LWJGL</span>
      {#if lwjglSelect.length > 1}
        <div class="picker"><Select bind:value={lwjgl} options={lwjglSelect} label="LWJGL" /></div>
      {:else}
        <b>{lwjglInfo.default}</b>
      {/if}
    </div>
  {/if}

  <div class="status">
    {#if !checking && missingLoader && chosenLoader}
      <p class="note"><span>{t("versions.noLoader", { loader: loaderNames[chosenLoader], version: game })}</span></p>
    {/if}
    {#if older && dirty}
      <p class="muted">{t("versions.older")}</p>
    {/if}
  </div>

  {#if dirty}
    <button
      class="apply btn primary"
      disabled={busy || applying || checking || missingLoader || unreachable}
      onclick={apply}
    >
      {applying ? t("versions.applying") : t("versions.apply", { version: game })}
    </button>
  {/if}
</div>

<style>
  .versions {
    display: grid;
    gap: 2px;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 40px;
  }

  span {
    color: var(--muted);
    font-weight: 500;
  }

  b {
    padding-right: 6px;
    font-weight: 500;
  }

  .picker {
    width: 210px;
  }

  .status {
    display: grid;
    gap: 3px;
    margin-top: 6px;
  }

  p {
    margin: 0;
    font-size: var(--size-md);
    font-weight: 500;
  }

  .muted {
    color: var(--muted);
    font-weight: 400;
  }

  .note {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--soft);
    font-weight: 400;
  }

  .apply {
    justify-self: start;
    margin-top: 12px;
  }
</style>
