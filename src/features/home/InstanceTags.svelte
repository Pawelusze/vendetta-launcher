<script lang="ts">
  import type { Instance } from "../../ipc/api";
  import { loaderNames } from "../../i18n/describe";
  import Label from "../../ui/Label.svelte";

  let { instance }: { instance: Instance } = $props();

  const text = $derived(
    [`Minecraft ${instance.gameVersion}`, instance.loader ? loaderNames[instance.loader.kind] : null, instance.pack?.versionName]
      .filter(Boolean)
      .join("/"),
  );
</script>

<span class="tags"><Label {text} fit /></span>

<style>
  .tags {
    display: block;
    min-width: 0;
    overflow: hidden;
  }
</style>
