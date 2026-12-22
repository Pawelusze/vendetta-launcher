<script lang="ts">
  import { seededBlock } from "../../render/blocks";
  import BlockThumb from "../../ui/BlockThumb.svelte";

  let { seed, url = null, size = 40 }: { seed: string; url?: string | null; size?: number } = $props();

  let broken = $state(false);
</script>

{#if url && !broken}
  <img class="framed" src={url} alt="" width={size} height={size} loading="lazy" decoding="async" onerror={() => (broken = true)} />
{:else}
  <BlockThumb block={seededBlock(seed)} {size} />
{/if}

<style>
  img {
    display: block;
    flex: none;
    border-radius: var(--r-s);
    background: var(--surface);
    object-fit: cover;
  }
</style>
