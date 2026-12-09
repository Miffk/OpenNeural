<script lang="ts">
  let { value, max = 1, tone = "accent", height = 6 }: { value: number; max?: number; tone?: string; height?: number } = $props();
  const pct = $derived(max > 0 ? Math.min(100, Math.max(0, (value / max) * 100)) : 0);
</script>

<div class="bar" style:height="{height}px">
  <div class="fill" style:width="{pct}%" style:background="var(--{tone})"></div>
</div>

<style>
  .bar { width: 100%; background: var(--bg-sunken); border-radius: 999px; overflow: hidden; }
  .fill { height: 100%; border-radius: 999px; transition: width .25s ease-out; }
</style>
