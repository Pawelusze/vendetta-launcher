<script lang="ts">
  import { untrack } from "svelte";
  import type { Hooks, Instance } from "../../ipc/api";
  import { gigabytes } from "../../utils/format";
  import { t } from "../../i18n/translate.svelte";
  import { instances } from "../../state/instances.svelte";
  import { settings } from "../../state/settings.svelte";
  import { ui } from "../../state/ui.svelte";
  import InstanceVersions from "./InstanceVersions.svelte";
  import MemoryField from "../settings/MemoryField.svelte";
  import Label from "../../ui/Label.svelte";
  import Segmented from "../../ui/Segmented.svelte";

  let { instance }: { instance: Instance } = $props();

  let name = $derived(instance.name);
  let custom = $state(untrack(() => instance.memoryOverride !== null));
  let memory = $state(untrack(() => settings.memoryFor(instance)));
  let hooks = $state<Hooks>(untrack(() => ({ ...instance.hooks })));
  let notes = $state(untrack(() => instance.notes));
  let armed = $state(false);

  const busy = $derived(instances.isBusy(instance.id));
  const hookFields: { key: keyof Hooks; label: "hooks.preLaunch" | "hooks.postExit" | "hooks.wrapper" }[] = [
    { key: "preLaunch", label: "hooks.preLaunch" },
    { key: "postExit", label: "hooks.postExit" },
    { key: "wrapper", label: "hooks.wrapper" },
  ];

  function commitName() {
    if (name.trim() && name !== instance.name) void instances.rename(instance.id, name);
    else name = instance.name;
  }

  function toggleCustom() {
    custom = !custom;
    void instances.setMemory(instance.id, custom ? memory : null);
  }

  function commitHooks() {
    const current = instance.hooks;
    if (hookFields.some(({ key }) => hooks[key].trim() !== current[key])) void instances.saveHooks(instance.id, hooks);
  }

  function commitNotes() {
    if (notes !== instance.notes) void instances.saveNotes(instance.id, notes);
  }

  function erase() {
    if (armed) void instances.remove(instance.id);
    armed = !armed;
  }
</script>

{#snippet heading(label: string)}
  <h3><Label text={label} /></h3>
{/snippet}

<div class="settings">
  <section>
    {@render heading(t("instance.general"))}
    <div class="group">
      <label class="group-row stacked">
        <span>{t("instance.name")}</span>
        <input
          type="text"
          maxlength="48"
          bind:value={name}
          onblur={commitName}
          onkeydown={(event) => event.key === "Enter" && event.currentTarget.blur()}
        />
      </label>
      <div class="group-row stacked"><InstanceVersions {instance} /></div>
      <div class="group-row">
        <span>{t("instance.memory")}</span>
        <span class="value">
          {#if !custom}<b>{gigabytes(settings.memoryFor(instance))} GB</b>{/if}
          <Segmented
            small
            value={custom ? "custom" : "auto"}
            label={t("instance.memory")}
            options={[
              { value: "auto", label: t("memory.auto") },
              { value: "custom", label: t("memory.custom") },
            ]}
            onchange={toggleCustom}
          />
        </span>
      </div>
      {#if custom}
        <div class="group-row stacked">
          <MemoryField bind:value={memory} onchange={() => instances.setMemory(instance.id, memory)} />
        </div>
      {/if}
    </div>
  </section>

  <section>
    {@render heading(t("hooks.title"))}
    <div class="group">
      {#each hookFields as field (field.key)}
        <label class="group-row stacked">
          <span>{t(field.label)}</span>
          <input type="text" placeholder={t("hooks.placeholder")} bind:value={hooks[field.key]} onblur={commitHooks} />
        </label>
      {/each}
    </div>
  </section>

  <section>
    {@render heading(t("notes.title"))}
    <div class="group">
      <div class="group-row stacked">
        <textarea maxlength="20000" placeholder={t("notes.placeholder")} bind:value={notes} onblur={commitNotes}></textarea>
      </div>
    </div>
  </section>

  <section>
    {@render heading(t("instance.backup"))}
    <div class="group">
      <div class="group-row action">
        <span class="label"><b>{t("instance.duplicate")}</b></span>
        <button class="btn outline small" disabled={busy} onclick={() => (ui.duplicating = instance)}>{t("instance.duplicateStart")}</button>
      </div>
      <div class="group-row action">
        <span class="label"><b>{t("instance.exportTitle")}</b></span>
        <span class="pair">
          <button class="btn outline small" disabled={busy} onclick={() => instances.export(instance.id, "zip")}>.zip</button>
          <button class="btn outline small" disabled={busy} onclick={() => instances.export(instance.id, "mrpack")}>.mrpack</button>
        </span>
      </div>
      <div class="group-row action">
        <span class="label"><b>{t("instance.folder")}</b></span>
        <button class="btn outline small" onclick={() => instances.openDirectory(instance.id)}>{t("instance.openShort")}</button>
      </div>
    </div>
  </section>

  <section>
    {@render heading(t("instance.dangerZone"))}
    <div class="group">
      <div class="group-row action">
        <span class="label"><b>{t("instance.delete")}</b><em>{t("instance.deleteHint")}</em></span>
        <button class="btn outline small danger" class:armed disabled={busy} onclick={erase} onblur={() => (armed = false)}>
          {armed ? t("instance.confirmDelete") : t("instance.deleteShort")}
        </button>
      </div>
    </div>
  </section>
</div>

<style>
  .settings {
    display: grid;
    gap: 22px;
    padding: 12px 0 18px;
  }

  section {
    display: grid;
    gap: 10px;
  }

  h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
  }

  .action {
    gap: 12px;
  }

  .label {
    display: grid;
    flex: 1;
    gap: 2px;
    min-width: 0;
  }

  .label b {
    color: var(--text);
    font-size: var(--size-base);
    font-weight: 500;
  }

  .label em {
    color: var(--muted);
    font-size: var(--size-sm);
    font-style: normal;
    font-weight: 400;
  }

  .pair {
    display: flex;
    gap: 6px;
  }

  .small {
    height: 30px;
    padding: 0 14px;
  }

  span {
    color: var(--text);
    font-weight: 500;
  }

  .value {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  b {
    font-size: var(--size-lg);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
</style>
