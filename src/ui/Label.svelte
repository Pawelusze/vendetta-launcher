<script lang="ts">
  let {
    text,
    scale = 2,
    color = "white",
    fit = false,
  }: { text: string; scale?: 2 | 3; color?: "white" | "yellow"; fit?: boolean } = $props();
</script>

<span class="label" class:title={scale === 3} class:hot={color === "yellow"} class:fit>{text}</span>

<style>
  .label {
    display: inline-block;
    min-width: 0;
    color: var(--muted);
    font-family: var(--display);
    font-size: var(--size-xs);
    font-weight: 500;
    line-height: 1.3;
    letter-spacing: var(--eyebrow-track);
    text-transform: uppercase;
    white-space: nowrap;
    vertical-align: middle;
  }

  .title {
    color: var(--text);
    font-size: var(--size-2xl);
    font-weight: 600;
    line-height: 1.15;
    letter-spacing: var(--tight);
    text-transform: none;
  }

  .hot {
    color: var(--warning);
  }

  .fit {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
