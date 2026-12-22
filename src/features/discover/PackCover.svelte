<script lang="ts">
  let {
    image,
    icon,
    color,
    eager = false,
  }: { image: string | null; icon: string | null; color: number | null; eager?: boolean } = $props();

  let failed = $state<string | null>(null);

  const tone = $derived(
    color === null ? null : `rgb(${(color >> 16) & 255} ${(color >> 8) & 255} ${color & 255})`,
  );
</script>

{#if image && image !== failed}
  <img class="cover" src={image} alt="" loading={eager ? "eager" : "lazy"} decoding="async" onerror={() => (failed = image)} />
{:else}
  <span class="cover tone" style:--tone={tone}>
    {#if icon}
      <img class="mark framed" src={icon} alt="" loading="lazy" decoding="async" />
    {/if}
  </span>
{/if}

<style>
  .cover {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    border-radius: var(--r-m);
    background: var(--raised);
    object-fit: cover;
  }

  .tone {
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--tone, transparent) 34%, black);
  }

  .mark {
    width: 26%;
    aspect-ratio: 1;
    border-radius: 18%;
    object-fit: cover;
  }
</style>
