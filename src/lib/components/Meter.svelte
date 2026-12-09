<script lang="ts">
  import Progress from "./Progress.svelte";
  let { label, value, max, text }: { label: string; value: number; max: number; text: string } = $props();
  const tone = $derived(max > 0 && value / max > 0.9 ? "red" : max > 0 && value / max > 0.75 ? "yellow" : "accent");
</script>

<div class="meter">
  <div class="row small"><span class="muted grow">{label}</span><span class="mono">{text}</span></div>
  <Progress {value} {max} {tone} />
</div>

<style>
  .meter { display: flex; flex-direction: column; gap: 4px; }
</style>
