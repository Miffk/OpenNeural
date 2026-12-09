<script lang="ts">
  // Side-by-side results of a comparison, live or finished.
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { t } from "../i18n/index.svelte";
  import { ms, num } from "../format";
  import { renderMarkdown } from "../markdown";
  import { genPercent, type Lane } from "../sessions.svelte";
  import Icon from "./Icon.svelte";
  import GenerationCanvas from "./GenerationCanvas.svelte";
  
  let { lanes, mode, width = 512, height = 512 }: { lanes: Lane[]; mode: "llm" | "image"; width?: number; height?: number } = $props();

  const fastest = $derived.by(() => {
    const done = lanes.filter((l) => l.result?.stats?.tokensPerSec);
    if (done.length < 2) return null;
    return done.reduce((a, b) => ((a.result!.stats!.tokensPerSec ?? 0) > (b.result!.stats!.tokensPerSec ?? 0) ? a : b)).modelId;
  });

</script>

<div class="lanes" style:--cols={Math.min(lanes.length, mode === "llm" ? 3 : 4)}>
  {#each lanes as lane (lane.modelId)}
    <div class="lane" class:best={fastest === lane.modelId}>
      <div class="lane-head">
        <span class="name ellipsis grow" title={lane.name}>{lane.name}</span>
        {#if lane.status === "waiting"}<span class="faint small">{t("compare.waiting")}</span>
        {:else if lane.status === "loading" || lane.status === "running"}<Icon name="loader" size={14} />
        {:else if lane.status === "done"}<Icon name="success" size={15} class="ok" />
        {:else}<Icon name="error" size={15} class="bad" />{/if}
      </div>
      <div class="lane-body">
        {#if lane.error}
          <p class="err small">{lane.error}</p>
        {:else if mode === "llm"}
          {#if lane.text}<div class="md">{@html renderMarkdown(lane.text)}</div>{:else if lane.status !== "waiting"}<div class="typing"><span></span><span></span><span></span></div>{/if}
        {:else if lane.result?.outputs[0]}
          <img src={convertFileSrc(lane.result.outputs[0])} alt="" />
        {:else if lane.status !== "waiting"}
          <GenerationCanvas {width} {height} percent={genPercent(lane.progress)} maxHeight={260}
            label={t(lane.status === "loading" ? "gen.stage.loading" : "media.creatingImage")}
            detail={lane.progress?.total ? `${lane.progress.step}/${lane.progress.total}` : ""} />
        {/if}
      </div>
      {#if lane.result && !lane.error}
        <div class="lane-stats">
          {#if lane.result.stats}
            <span title={t("compare.speed")}><Icon name="gauge" size={13} />{num(lane.result.stats.tokensPerSec, 1)} tok/s</span>
            {#if lane.result.stats.ttftMs != null}<span>{t("compare.ttft", { n: Math.round(lane.result.stats.ttftMs) })}</span>{/if}
            <span>{lane.result.stats.completionTokens} {t("compare.tokens").toLowerCase()}</span>
          {:else}
            <span><Icon name="clock" size={13} />{ms(lane.result.elapsedSecs * 1000)}</span>
          {/if}
          {#if lane.loadSecs != null}<span>{t("compare.loadTime", { n: num(lane.loadSecs, 1) })}</span>{/if}
          {#if fastest === lane.modelId}<span class="badge">{t("compare.fastest")}</span>{/if}
        </div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .lanes { display: grid; grid-template-columns: repeat(var(--cols), minmax(0, 1fr)); gap: 10px; }
  .lane { border: 1px solid var(--border); border-radius: 16px; background: var(--bg-elev); display: flex; flex-direction: column; min-width: 0; }
  .lane.best { border-color: var(--green); }
  .lane-head { display: flex; align-items: center; gap: 8px; padding: 10px 12px; border-bottom: 1px solid var(--border); }
  .name { font-weight: 600; font-size: 13px; }
  .lane-body { padding: 12px; flex: 1; max-height: 480px; overflow-y: auto; }
  .lane-body img { width: 100%; border-radius: 12px; display: block; }
  .lane-stats { display: flex; flex-wrap: wrap; gap: 4px 10px; padding: 8px 12px; border-top: 1px solid var(--border); font-size: 12px; color: var(--text-3); }
  .lane-stats span { display: inline-flex; align-items: center; gap: 4px; }
  .badge { color: var(--green) !important; font-weight: 600; }
  .err { color: var(--red); }
  .lane-head :global(.ok) { color: var(--green); }
  .lane-head :global(.bad) { color: var(--red); }
  .typing { display: flex; gap: 4px; padding: 6px 0; }
  .typing span { width: 7px; height: 7px; border-radius: 50%; background: var(--text-3); animation: blink 1.2s infinite; }
  .typing span:nth-child(2) { animation-delay: .2s; }
  .typing span:nth-child(3) { animation-delay: .4s; }
  @keyframes blink { 0%, 80%, 100% { opacity: .25; } 40% { opacity: 1; } }
</style>
