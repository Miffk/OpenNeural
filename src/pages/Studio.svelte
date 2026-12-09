<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api } from "../lib/api";
  import { app } from "../lib/stores.svelte";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";
  import { errorText, fileName, num } from "../lib/format";
  import ModelSelect from "../lib/components/ModelSelect.svelte";
  import EngineGate from "../lib/components/EngineGate.svelte";
  import NoModels from "../lib/components/NoModels.svelte";
  import FitBadge from "../lib/components/FitBadge.svelte";
  import Progress from "../lib/components/Progress.svelte";
  import Modal from "../lib/components/Modal.svelte";
  import { Wand, Square, Dices, ImagePlus, X, FolderOpen, Trash2, RotateCcw, LoaderCircle } from "@lucide/svelte";
  import type { FitReport, GenMode, GenProgress, GenRequest, HistoryItem } from "../lib/types";

  let { mode }: { mode: GenMode } = $props();

  const kind = $derived(mode === "video" ? "video" : "image");
  let modelId = $state<string | null>(app.pageModel);
  let fit = $state<FitReport | null>(null);
  let prompt = $state("");
  let negative = $state("");
  let width = $state(512);
  let height = $state(512);
  let steps = $state(20);
  let cfg = $state(7);
  let seed = $state(-1);
  let sampler = $state("");
  let batch = $state(1);
  let initImage = $state<string | null>(null);
  let strength = $state(0.75);
  let frames = $state(33);
  let fps = $state(16);
  let flowShift = $state<number | null>(null);
  let offload = $state(false);
  let vaeTiling = $state(false);
  let flashAttn = $state(false);
  let extraFlags = $state<string[]>([]);

  let running = $state(false);
  let progress = $state<GenProgress | null>(null);
  let startedAt = $state(0);
  let history = $state<HistoryItem[]>([]);
  let viewing = $state<HistoryItem | null>(null);

  const model = $derived(app.models.find((m) => m.id === modelId) ?? null);
  const SIZES = $derived(
    mode === "video"
      ? [[832, 480], [480, 832], [640, 640], [1280, 704], [704, 1280]]
      : [[512, 512], [768, 768], [1024, 1024], [832, 1216], [1216, 832], [1344, 768], [768, 1344]],
  );
  const SAMPLERS = ["euler", "euler_a", "heun", "dpm2", "dpm++2s_a", "dpm++2m", "dpm++2mv2", "ipndm", "ipndm_v", "lcm", "ddim_trailing", "tcd"];

  // Apply the model's defaults and the recommender's memory flags when the model changes.
  $effect(() => {
    const m = model;
    if (!m) return;
    const d = m.pipeline?.defaults ?? {};
    width = d.width ?? (mode === "video" ? 832 : 512);
    height = d.height ?? (mode === "video" ? 480 : 512);
    steps = d.steps ?? 20;
    cfg = d.cfgScale ?? (mode === "video" ? 6 : 7);
    sampler = d.sampler ?? "";
    negative = d.negativePrompt ?? "";
    frames = d.frames ?? 33;
    fps = d.fps ?? 16;
    flowShift = d.flowShift ?? null;
    const known = ["--offload-to-cpu", "--vae-tiling", "--diffusion-fa"];
    const flags = d.flags ?? [];
    extraFlags = flags.filter((f) => !known.includes(f));
    offload = flags.includes("--offload-to-cpu");
    vaeTiling = flags.includes("--vae-tiling");
    flashAttn = flags.includes("--diffusion-fa");
    api.modelFit(m.id).then((f) => {
      fit = f;
      if (f.flags.includes("--offload-to-cpu")) offload = true;
      if (f.flags.includes("--vae-tiling")) vaeTiling = true;
    }).catch(() => (fit = null));
  });

  $effect(() => {
    app.historyVersion;
    api.listHistory(kind, 120).then((h) => (history = h)).catch(() => {});
  });

  async function pickInit() {
    const p = await open({ multiple: false, filters: [{ name: "Image", extensions: ["png", "jpg", "jpeg", "webp", "bmp"] }] });
    if (typeof p === "string") initImage = p;
  }

  async function generate() {
    if (!modelId || !prompt.trim() || running) return;
    const flags = [...extraFlags];
    if (offload) flags.push("--offload-to-cpu");
    if (vaeTiling) flags.push("--vae-tiling");
    if (flashAttn) flags.push("--diffusion-fa");
    const req: GenRequest = {
      mode, prompt: prompt.trim(), negativePrompt: negative, width, height, steps, cfgScale: cfg, seed, sampler: sampler || null,
      batch: mode === "video" ? 1 : batch, initImage, strength: initImage ? strength : null,
      frames: mode === "video" ? frames : null, fps: mode === "video" ? fps : null, flowShift, flags,
    };
    if (app.llm) app.toast("info", t("gen.llmUnloaded"));
    running = true;
    progress = { stage: "loading", step: 0, total: 0, speed: null };
    startedAt = Date.now();
    try {
      const items = await api.generateMedia(modelId, req, (p) => (progress = p));
      app.llm = null;
      if (items[0]) viewing = items[0];
    } catch (e) {
      const msg = errorText(e);
      if (!/cancel/i.test(msg)) app.toast("error", msg);
    } finally {
      running = false;
      progress = null;
    }
  }

  function reuse(item: HistoryItem) {
    const r = item.params?.request as GenRequest | undefined;
    if (!r) return;
    prompt = r.prompt; negative = r.negativePrompt; width = r.width; height = r.height; steps = r.steps; cfg = r.cfgScale;
    seed = item.params.seed ?? r.seed; sampler = r.sampler ?? ""; initImage = r.initImage ?? null;
    if (r.frames) frames = r.frames;
    if (r.fps) fps = r.fps;
    if (item.modelId && app.models.some((m) => m.id === item.modelId)) modelId = item.modelId;
    viewing = null;
  }

  async function remove(item: HistoryItem) {
    await app.attempt(() => api.deleteHistory(item.id, true));
    if (viewing?.id === item.id) viewing = null;
  }

  const src = (p: string | null) => (p ? convertFileSrc(p) : "");
</script>

<div class="studio">
  <aside class="controls">
    <h1>{t(mode === "video" ? "nav.video" : "nav.images")}</h1>
    <EngineGate kind="diffusion" />
    {#if !app.modelsOf(kind).length}
      <NoModels />
    {:else}
      <ModelSelect kinds={[kind]} bind:value={modelId} disabled={running} />
      {#if fit}<FitBadge {fit} />{/if}

      <div class="field">
        <label for="g-prompt">{t("gen.prompt")}</label>
        <textarea id="g-prompt" class="input" rows="4" placeholder={t("gen.promptPlaceholder")} bind:value={prompt}
          onkeydown={(e) => e.key === "Enter" && (e.ctrlKey || e.metaKey) && generate()}></textarea>
      </div>
      <div class="field">
        <label for="g-neg">{t("gen.negative")}</label>
        <textarea id="g-neg" class="input" rows="2" bind:value={negative}></textarea>
      </div>

      <div class="field">
        <span class="label">{t("gen.presetSize")}</span>
        <div class="row wrap">
          {#each SIZES as [w, h]}
            <button class="chip size" class:accent={w === width && h === height} onclick={() => ((width = w), (height = h))}>{w}×{h}</button>
          {/each}
        </div>
      </div>
      <div class="grid2">
        <div class="field"><label for="g-w">{t("gen.width")}</label><input id="g-w" class="input" type="number" step="16" min="64" bind:value={width} /></div>
        <div class="field"><label for="g-h">{t("gen.height")}</label><input id="g-h" class="input" type="number" step="16" min="64" bind:value={height} /></div>
        <div class="field"><label for="g-steps">{t("gen.steps")}</label><input id="g-steps" class="input" type="number" min="1" max="150" bind:value={steps} /></div>
        <div class="field"><label for="g-cfg">{t("gen.cfg")}</label><input id="g-cfg" class="input" type="number" step="0.5" min="0" bind:value={cfg} /></div>
        {#if mode === "video"}
          <div class="field"><label for="g-fr">{t("gen.frames")}</label><input id="g-fr" class="input" type="number" min="1" step="4" bind:value={frames} /></div>
          <div class="field"><label for="g-fps">{t("gen.fps")}</label><input id="g-fps" class="input" type="number" min="1" max="60" bind:value={fps} /></div>
        {:else}
          <div class="field"><label for="g-batch">{t("gen.batch")}</label><input id="g-batch" class="input" type="number" min="1" max="8" bind:value={batch} /></div>
        {/if}
        <div class="field">
          <label for="g-seed">{t("gen.seed")}</label>
          <div class="row">
            <input id="g-seed" class="input" type="number" bind:value={seed} title={t("gen.seedRandom")} />
            <button class="btn icon" title={t("gen.seedRandom")} onclick={() => (seed = -1)}><Dices size={15} /></button>
          </div>
        </div>
      </div>

      <div class="field">
        <span class="label">{t("gen.initImage")}</span>
        {#if initImage}
          <div class="row">
            <img class="init" src={src(initImage)} alt="" />
            <div class="grow col" style="gap: 4px">
              <span class="small ellipsis">{fileName(initImage)}</span>
              <label class="small muted" for="g-str">{t("gen.strength")}: {num(strength, 2)}</label>
              <input id="g-str" type="range" min="0.05" max="1" step="0.05" bind:value={strength} />
            </div>
            <button class="btn sm icon ghost" onclick={() => (initImage = null)} aria-label={t("common.remove")}><X size={14} /></button>
          </div>
        {:else}
          <button class="btn" onclick={pickInit}><ImagePlus size={16} />{t("common.browse")}</button>
          <span class="hint">{t("gen.initImageHint")}</span>
        {/if}
      </div>

      <details>
        <summary class="label">{t("common.advanced")}</summary>
        <div class="col" style="margin-top: 10px">
          <div class="field">
            <label for="g-smp">{t("gen.sampler")}</label>
            <select id="g-smp" class="input" bind:value={sampler}>
              <option value="">{t("common.default")}</option>
              {#each SAMPLERS as s}<option value={s}>{s}</option>{/each}
            </select>
          </div>
          {#if mode === "video"}
            <div class="field"><label for="g-fs">Flow shift</label><input id="g-fs" class="input" type="number" step="0.5" placeholder={t("common.auto")} bind:value={flowShift} /></div>
          {/if}
          <span class="label">{t("gen.flags")}</span>
          <label class="check"><input type="checkbox" bind:checked={offload} />{t("gen.offload")}</label>
          <label class="check"><input type="checkbox" bind:checked={vaeTiling} />{t("gen.vaeTiling")}</label>
          <label class="check"><input type="checkbox" bind:checked={flashAttn} />{t("gen.flashAttn")}</label>
        </div>
      </details>

      {#if mode === "video"}<p class="hint">{t("gen.videoHint")}</p>{/if}

      <div class="sticky">
        {#if running}
          {#if progress}
            <div class="col" style="gap: 4px">
              <div class="row small">
                <span class="grow">{t(`gen.stage.${progress.stage}` as MessageKey)}{progress.total ? ` ${progress.step}/${progress.total}` : ""}</span>
                {#if progress.speed}<span class="faint mono">{progress.speed}</span>{/if}
              </div>
              <Progress value={progress.total ? progress.step : 0} max={progress.total || 1} />
            </div>
          {/if}
          <button class="btn" onclick={() => api.cancelGeneration()}><Square size={15} />{t("common.stop")}</button>
        {:else}
          <button class="btn primary big" onclick={generate} disabled={!modelId || !prompt.trim() || !app.engine("diffusion")?.executable}>
            <Wand size={17} />{t("gen.generate")}
          </button>
        {/if}
      </div>
    {/if}
  </aside>

  <section class="gallery">
    <div class="row"><h2 class="grow">{t("gen.history")}</h2></div>
    {#if running}
      <div class="placeholder"><LoaderCircle class="spin" size={28} /><span class="muted">{t("gen.generating")}</span></div>
    {/if}
    {#if !history.length && !running}
      <div class="empty">{t("gen.noHistory")}</div>
    {/if}
    <div class="grid">
      {#each history as item (item.id)}
        <button class="tile" onclick={() => (viewing = item)} title={item.prompt}>
          {#if item.kind === "video"}
            <video src={src(item.outputPath)} muted loop playsinline onmouseenter={(e) => e.currentTarget.play()} onmouseleave={(e) => e.currentTarget.pause()}></video>
          {:else}
            <img src={src(item.outputPath)} alt={item.prompt} loading="lazy" />
          {/if}
        </button>
      {/each}
    </div>
  </section>
</div>

{#if viewing}
  <Modal title={viewing.modelName ?? ""} onclose={() => (viewing = null)} width={1000}>
    <div class="viewer">
      {#if viewing.kind === "video"}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video src={src(viewing.outputPath)} controls autoplay loop></video>
      {:else}
        <img src={src(viewing.outputPath)} alt={viewing.prompt} />
      {/if}
    </div>
    <p>{viewing.prompt}</p>
    <div class="row wrap small faint">
      {#if viewing.params?.request}
        {@const r = viewing.params.request}
        <span class="chip">{r.width}×{r.height}</span><span class="chip">{t("gen.steps")}: {r.steps}</span>
        <span class="chip">CFG {r.cfgScale}</span><span class="chip">{t("gen.seed")}: {viewing.params.seed}</span>
        {#if r.sampler}<span class="chip">{r.sampler}</span>{/if}
      {/if}
      {#if viewing.params?.elapsedSecs}<span class="chip">{t("gen.took", { n: num(viewing.params.elapsedSecs, 1) })}</span>{/if}
    </div>
    {#snippet footer()}
      <button class="btn danger" onclick={() => remove(viewing!)}><Trash2 size={15} />{t("common.delete")}</button>
      <span class="spacer"></span>
      <button class="btn" onclick={() => viewing?.outputPath && revealItemInDir(viewing.outputPath)}><FolderOpen size={15} />{t("common.openFolder")}</button>
      <button class="btn primary" onclick={() => reuse(viewing!)}><RotateCcw size={15} />{t("gen.useSeed")}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .studio { display: flex; height: 100%; }
  .controls {
    width: 360px; flex-shrink: 0; border-right: 1px solid var(--border); overflow-y: auto; padding: 20px 18px 0;
    display: flex; flex-direction: column; gap: 14px;
  }
  .sticky { position: sticky; bottom: 0; background: var(--bg); padding: 12px 0 18px; display: flex; flex-direction: column; gap: 8px; margin-top: auto; }
  .big { height: 42px; font-size: 15px; }
  .size { cursor: pointer; }
  .init { width: 56px; height: 56px; object-fit: cover; border-radius: 6px; border: 1px solid var(--border); }
  summary { cursor: pointer; }
  .gallery { flex: 1; min-width: 0; overflow-y: auto; padding: 20px 24px; display: flex; flex-direction: column; gap: 14px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(180px, 1fr)); gap: 10px; }
  .tile { padding: 0; border: 1px solid var(--border); border-radius: 10px; overflow: hidden; background: var(--bg-sunken); cursor: pointer; aspect-ratio: 1; }
  .tile:hover { border-color: var(--accent); }
  .tile img, .tile video { width: 100%; height: 100%; object-fit: cover; display: block; }
  .placeholder {
    height: 160px; border: 2px dashed var(--border); border-radius: 12px; display: flex; flex-direction: column; gap: 8px;
    align-items: center; justify-content: center; color: var(--text-3);
  }
  .viewer { display: flex; justify-content: center; background: var(--bg-sunken); border-radius: 10px; }
  .viewer img, .viewer video { max-width: 100%; max-height: 62vh; border-radius: 10px; }
</style>
