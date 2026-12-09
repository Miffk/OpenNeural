<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { api } from "../lib/api";
  import { app } from "../lib/stores.svelte";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";
  import { errorText, ms, num } from "../lib/format";
  import { renderMarkdown, handleLinkClick } from "../lib/markdown";
  import EngineGate from "../lib/components/EngineGate.svelte";
  import Progress from "../lib/components/Progress.svelte";
  import { Scale, Square, LoaderCircle, Check, CircleAlert, Info } from "@lucide/svelte";
  import type { CompareResult, GenProgress, ModelKind } from "../lib/types";

  type Lane = {
    modelId: string; name: string; status: "waiting" | "loading" | "running" | "done" | "error";
    text: string; progress: GenProgress | null; result: CompareResult | null; error: string | null; loadSecs: number | null;
  };

  let mode = $state<"llm" | "image">("llm");
  let selected = $state<string[]>([]);
  let prompt = $state("");
  let running = $state(false);
  let lanes = $state<Lane[]>([]);
  // Media settings (shared by all models so the comparison is fair).
  let width = $state(512);
  let height = $state(512);
  let steps = $state(20);
  let cfg = $state(7);
  let seed = $state(42);

  const kind = $derived<ModelKind>(mode === "llm" ? "llm" : "image");
  const models = $derived(app.modelsOf(kind));

  $effect(() => {
    mode;
    selected = [];
    lanes = [];
  });

  function toggle(id: string) {
    selected = selected.includes(id) ? selected.filter((x) => x !== id) : [...selected, id];
  }

  async function run() {
    if (selected.length < 2 || !prompt.trim() || running) return;
    running = true;
    lanes = selected.map((id) => ({
      modelId: id, name: app.models.find((m) => m.id === id)?.name ?? id, status: "waiting",
      text: "", progress: null, result: null, error: null, loadSecs: null,
    }));
    const onEvent = (e: any) => {
      const lane = lanes[e.index];
      if (!lane) return;
      switch (e.type) {
        case "loading": lane.status = "loading"; break;
        case "loaded": lane.status = "running"; lane.loadSecs = e.loadSecs; break;
        case "token": lane.status = "running"; lane.text += e.text; break;
        case "progress": lane.status = "running"; lane.progress = e.progress; break;
        case "done": lane.status = e.result.error ? "error" : "done"; lane.result = e.result; lane.error = e.result.error; break;
        case "error": lane.status = "error"; lane.error = e.message; break;
      }
    };
    try {
      if (mode === "llm") {
        await api.compareLlms({ modelIds: selected, prompt: prompt.trim(), systemPrompt: null, params: {} }, onEvent);
      } else {
        await api.compareMedia(
          {
            modelIds: selected,
            request: { mode: "image", prompt: prompt.trim(), negativePrompt: "", width, height, steps, cfgScale: cfg, seed, batch: 1, flags: [] },
          },
          onEvent,
        );
      }
      await app.refreshLlm();
    } catch (e) {
      const msg = errorText(e);
      if (!/cancel/i.test(msg)) app.toast("error", msg);
    } finally {
      running = false;
    }
  }

  const fastest = $derived.by(() => {
    const done = lanes.filter((l) => l.result?.stats?.tokensPerSec);
    if (done.length < 2) return null;
    return done.reduce((a, b) => ((a.result!.stats!.tokensPerSec ?? 0) > (b.result!.stats!.tokensPerSec ?? 0) ? a : b)).modelId;
  });
</script>

<div class="page">
  <div class="page-head">
    <div class="grow">
      <h1>{t("compare.title")}</h1>
      <p class="sub">{t("compare.subtitle")}</p>
    </div>
    <div class="tabs">
      <button class:active={mode === "llm"} onclick={() => (mode = "llm")} disabled={running}>{t("compare.mode.llm")}</button>
      <button class:active={mode === "image"} onclick={() => (mode = "image")} disabled={running}>{t("compare.mode.image")}</button>
    </div>
  </div>

  <EngineGate kind={mode === "llm" ? "llama" : "diffusion"} />

  <section class="card col">
    <span class="label">{t("compare.pickModels")}</span>
    {#if !models.length}
      <p class="muted">{t("common.noModels")}</p>
    {:else}
      <div class="row wrap">
        {#each models as m (m.id)}
          <button class="pick" class:on={selected.includes(m.id)} onclick={() => toggle(m.id)} disabled={running}>
            {#if selected.includes(m.id)}<Check size={14} />{/if}{m.name}
          </button>
        {/each}
      </div>
    {/if}
    <div class="field">
      <label for="c-prompt">{t("compare.prompt")}</label>
      <textarea id="c-prompt" class="input" rows="3" bind:value={prompt} placeholder={mode === "llm" ? "" : t("gen.promptPlaceholder")}></textarea>
    </div>
    {#if mode === "image"}
      <div class="grid5">
        <div class="field"><label for="c-w">{t("gen.width")}</label><input id="c-w" class="input" type="number" step="64" bind:value={width} /></div>
        <div class="field"><label for="c-h">{t("gen.height")}</label><input id="c-h" class="input" type="number" step="64" bind:value={height} /></div>
        <div class="field"><label for="c-s">{t("gen.steps")}</label><input id="c-s" class="input" type="number" bind:value={steps} /></div>
        <div class="field"><label for="c-c">{t("gen.cfg")}</label><input id="c-c" class="input" type="number" step="0.5" bind:value={cfg} /></div>
        <div class="field"><label for="c-seed">{t("gen.seed")}</label><input id="c-seed" class="input" type="number" bind:value={seed} /></div>
      </div>
    {/if}
    <div class="row">
      <span class="hint row grow"><Info size={13} />{t("compare.sequential")}</span>
      {#if running}
        <button class="btn" onclick={() => api.cancelCompare()}><Square size={15} />{t("common.stop")}</button>
      {:else}
        <button class="btn primary" onclick={run} disabled={selected.length < 2 || !prompt.trim()} title={selected.length < 2 ? t("compare.atLeastTwo") : ""}>
          <Scale size={16} />{t("compare.run")}
        </button>
      {/if}
    </div>
  </section>

  {#if lanes.length}
    <div class="lanes" style:grid-template-columns="repeat({Math.min(lanes.length, 3)}, minmax(0, 1fr))">
      {#each lanes as lane, i (lane.modelId)}
        <section class="card col lane">
          <div class="row">
            <h3 class="grow ellipsis">{lane.name}</h3>
            {#if lane.status === "waiting"}<span class="chip">{t("compare.waiting")}</span>
            {:else if lane.status === "loading"}<span class="chip accent"><LoaderCircle size={11} class="spin" />{t("common.loading")}</span>
            {:else if lane.status === "running"}<span class="chip accent"><LoaderCircle size={11} class="spin" />{t("compare.running")}</span>
            {:else if lane.status === "done"}<span class="chip green"><Check size={11} /></span>
            {:else}<span class="chip red"><CircleAlert size={11} /></span>{/if}
          </div>

          {#if lane.error}<div class="alert error small">{lane.error}</div>{/if}

          {#if mode === "llm"}
            <div class="md out" onclick={handleLinkClick} role="presentation">{@html renderMarkdown(lane.result?.output ?? lane.text)}</div>
          {:else}
            {#if lane.status === "running" && lane.progress}
              <div class="small muted">{t(`gen.stage.${lane.progress.stage}` as MessageKey)} {lane.progress.total ? `${lane.progress.step}/${lane.progress.total}` : ""}</div>
              <Progress value={lane.progress.step} max={lane.progress.total || 1} />
            {/if}
            {#each lane.result?.outputs ?? [] as out}<img class="img" src={convertFileSrc(out)} alt="" />{/each}
          {/if}

          <div class="stats">
            {#if lane.loadSecs != null}<div><span class="faint">{t("compare.loadTime", { n: num(lane.loadSecs, 1) })}</span></div>{/if}
            {#if lane.result?.stats}
              {@const s = lane.result.stats}
              <div class:best={fastest === lane.modelId}><span class="faint">{t("compare.speed")}</span> <b>{num(s.tokensPerSec, 1)}</b> tok/s</div>
              <div><span class="faint">{t("compare.tokens")}</span> {s.completionTokens}</div>
              {#if s.ttftMs != null}<div><span class="faint">{t("compare.ttft", { n: num(s.ttftMs) })}</span></div>{/if}
            {/if}
            {#if lane.result}<div><span class="faint">{t("compare.total")}</span> {ms(lane.result.elapsedSecs * 1000)}</div>{/if}
          </div>
        </section>
      {/each}
    </div>
  {/if}
</div>

<style>
  .pick {
    display: inline-flex; align-items: center; gap: 6px; padding: 5px 12px; border-radius: 999px; border: 1px solid var(--border);
    background: var(--bg-elev); cursor: pointer; font-size: 13px;
  }
  .pick.on { background: var(--accent-soft); border-color: var(--accent); color: var(--accent); }
  .grid5 { display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); gap: 10px; }
  .lanes { display: grid; gap: 12px; }
  .lane { min-height: 200px; }
  .out { flex: 1; max-height: 60vh; overflow-y: auto; }
  .img { width: 100%; border-radius: 8px; border: 1px solid var(--border); }
  .stats { display: flex; flex-wrap: wrap; gap: 4px 14px; font-size: 12.5px; border-top: 1px solid var(--border); padding-top: 8px; }
  .best b { color: var(--green); }
</style>
