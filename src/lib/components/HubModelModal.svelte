<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api } from "../api";
  import { app } from "../stores.svelte";
  import { t, type MessageKey } from "../i18n/index.svelte";
  import { bytes, compact, errorText, num } from "../format";
  import Modal from "./Modal.svelte";
  import FitBadge from "./FitBadge.svelte";
  import Icon from "./Icon.svelte";
  import type { ComponentRole, ModelKind, RatedDetails } from "../types";

  let { repo, onclose }: { repo: string; onclose: () => void } = $props();

  let data = $state<RatedDetails | null>(null);
  let error = $state<string | null>(null);
  let selected = $state<string | null>(null);
  let withVision = $state(true);
  let kind = $state<ModelKind>("image");
  let picks = $state<Record<string, { on: boolean; role: ComponentRole | null }>>({});
  let busy = $state(false);

  const ROLES: ComponentRole[] = [
    "model", "diffusion_model", "high_noise_diffusion_model", "vae", "clip_l", "clip_g", "t5xxl", "llm", "clip_vision",
  ];
  const WEIGHT_EXT = [".gguf", ".safetensors", ".ckpt", ".bin", ".pt", ".sft"];

  function guessRole(path: string): ComponentRole | null {
    const p = path.toLowerCase();
    const b = p.split("/").pop() ?? p;
    if (p.includes("/vae/") || b.includes("vae") || b.startsWith("ae.")) return "vae";
    if (b.includes("clip_vision") || b.includes("clip-vision")) return "clip_vision";
    if (b.includes("clip_l") || b.includes("clip-l")) return "clip_l";
    if (b.includes("clip_g") || b.includes("clip-g")) return "clip_g";
    if (b.includes("t5") ) return "t5xxl";
    if (p.includes("text_encoder") || b.startsWith("qwen")) return "llm";
    if (b.includes("high_noise") || b.includes("high-noise")) return "high_noise_diffusion_model";
    if (p.includes("diffusion_model") || p.includes("/unet/") || /flux|wan|z_image|z-image/.test(b)) return "diffusion_model";
    return null;
  }

  $effect(() => {
    load(repo);
  });

  async function load(r: string) {
    data = null;
    error = null;
    try {
      const d = await api.hubModel(r);
      data = d;
      kind = d.details.suggestedKind === "llm" ? "image" : d.details.suggestedKind;
      if (d.details.variants.length) selected = d.details.variants[d.recommended ?? 0]?.name ?? null;
      const files = d.details.files.filter((f) => WEIGHT_EXT.some((e) => f.path.toLowerCase().endsWith(e)));
      const next: typeof picks = {};
      // A GGUF in an image or video repository is diffusion weights, not a full checkpoint.
      for (const f of files) next[f.path] = { on: false, role: kind === "speech" ? null : guessRole(f.path) ?? (f.path.toLowerCase().endsWith(".gguf") ? "diffusion_model" : null) };
      // Preselect: for speech the smallest file, otherwise one file per role.
      if (kind === "speech") {
        const smallest = [...files].sort((a, b) => a.size - b.size)[0];
        if (smallest) next[smallest.path].on = true;
      }
      picks = next;
    } catch (e) {
      error = errorText(e);
    }
  }

  async function downloadVariant() {
    if (!data || !selected) return;
    busy = true;
    const ok = await app.attempt(() => api.downloadVariant(repo, selected!, withVision && data!.details.mmproj.length > 0));
    busy = false;
    if (ok) {
      app.toast("info", t("discover.queued"));
      onclose();
    }
  }

  async function downloadFiles() {
    const files = Object.entries(picks).filter(([, v]) => v.on).map(([path, v]) => ({ path, role: kind === "speech" ? null : v.role ?? "model" }));
    if (!files.length) return;
    busy = true;
    const ok = await app.attempt(() => api.downloadHubFiles(repo, files, kind));
    busy = false;
    if (ok) {
      app.toast("info", t("discover.queued"));
      onclose();
    }
  }

  // Quantization variants are a language-model download; image and video GGUFs go through the file list.
  const llmVariants = $derived(!!data && data.details.suggestedKind === "llm" && data.details.variants.length > 0);
  const fileList = $derived(data ? data.details.files.filter((f) => f.path in picks) : []);
  const selectedCount = $derived(Object.values(picks).filter((p) => p.on).length);
</script>

<Modal title={repo} {onclose} width={820}>
  {#if error}
    <div class="alert error">{error}</div>
  {:else if !data}
    <div class="empty"><Icon name="loader" size={24} /></div>
  {:else}
    {@const d = data.details}
    <div class="row wrap">
      {#if d.model.pipelineTag}<span class="chip">{d.model.pipelineTag}</span>{/if}
      {#if d.license}<span class="chip">{t("discover.license", { l: d.license })}</span>{/if}
      <span class="chip"><Icon name="download" size={11} />{compact(d.model.downloads)}</span>
      <span class="chip"><Icon name="heart" size={11} />{compact(d.model.likes)}</span>
      {#if d.gguf?.totalParams}<span class="chip">{t("discover.params", { n: num(d.gguf.totalParams / 1e9, 1) })}</span>{/if}
      {#if data.meta?.contextLength}<span class="chip">{t("discover.context", { n: compact(data.meta.contextLength) })}</span>{/if}
      {#if data.meta?.architecture}<span class="chip mono">{data.meta.architecture}</span>{/if}
      <span class="spacer"></span>
      <button class="btn sm ghost" onclick={() => openUrl(`https://huggingface.co/${repo}`)}><Icon name="external" size={14} />{t("discover.openOnHf")}</button>
    </div>

    {#if d.model.gated}
      <div class="alert warn"><Icon name="lock" size={16} /><span>{t("discover.gated")}</span></div>
    {/if}

    {#if llmVariants}
      <div class="col">
        <div class="section-title">{t("discover.variants")}</div>
        <div class="variants">
          <table class="table">
            <thead><tr><th></th><th>{t("discover.variant")}</th><th>{t("discover.size")}</th><th>{t("discover.quality")}</th><th>{t("discover.fit")}</th></tr></thead>
            <tbody>
              {#each d.variants as v, i (v.name)}
                <tr class:selected={selected === v.name} onclick={() => (selected = v.name)}>
                  <td><input type="radio" name="variant" checked={selected === v.name} /></td>
                  <td>
                    <span class="mono">{v.quant ?? v.name}</span>
                    {#if data.recommended === i}<span class="chip accent"><Icon name="sparkle" size={11} />{t("discover.recommendedVariant")}</span>{/if}
                    {#if v.files.length > 1}<span class="chip">{v.files.length} × part</span>{/if}
                  </td>
                  <td class="mono">{bytes(v.size)}</td>
                  <td><div class="quality"><div style:width="{Math.min(100, (v.bits / 8.5) * 100)}%"></div></div></td>
                  <td>{#if data.reports[i]}<FitBadge fit={data.reports[i]} />{/if}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        {#if d.mmproj.length}
          <label class="check"><input type="checkbox" bind:checked={withVision} />{t("discover.withVision")}</label>
        {/if}
        {#if selected}
          {@const i = d.variants.findIndex((v) => v.name === selected)}
          {#if data.reports[i]}<div class="card"><FitBadge fit={data.reports[i]} detailed /></div>{/if}
        {/if}
      </div>
    {:else if fileList.length}
      <div class="col">
        <div class="row">
          <div class="section-title grow">{t("discover.pickFiles")}</div>
          <span class="label">{t("library.kind")}</span>
          <select class="input" style="width: 160px" bind:value={kind}>
            {#each ["image", "video", "speech"] as k}<option value={k}>{t(`library.kind.${k}` as MessageKey)}</option>{/each}
          </select>
        </div>
        {#if data.bundleFit}<div class="card"><FitBadge fit={data.bundleFit} detailed /></div>{/if}
        <div class="variants">
          <table class="table">
            <thead><tr><th></th><th>{t("discover.files")}</th><th>{t("discover.size")}</th>{#if kind !== "speech"}<th>{t("discover.role")}</th>{/if}</tr></thead>
            <tbody>
              {#each fileList as f (f.path)}
                <tr class:selected={picks[f.path].on}>
                  <td><input type="checkbox" bind:checked={picks[f.path].on} /></td>
                  <td class="mono small path">{f.path}</td>
                  <td class="mono">{bytes(f.size)}</td>
                  {#if kind !== "speech"}
                    <td>
                      <select class="input" style="height: 28px" bind:value={picks[f.path].role}>
                        <option value={null}>{t("library.role.model")}</option>
                        {#each ROLES.slice(1) as r}<option value={r}>{t(`library.role.${r}` as MessageKey)}</option>{/each}
                      </select>
                    </td>
                  {/if}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        <p class="hint">{t("discover.hfHint")}</p>
      </div>
    {:else}
      <div class="empty">{t("discover.noResults")}</div>
    {/if}
  {/if}

  {#snippet footer()}
    <button class="btn" onclick={onclose}>{t("common.cancel")}</button>
    {#if llmVariants}
      <button class="btn primary" disabled={!selected || busy} onclick={downloadVariant}><Icon name="download" size={16} />{t("common.download")}</button>
    {:else if data}
      <button class="btn primary" disabled={!selectedCount || busy} onclick={downloadFiles}>
        <Icon name="download" size={16} />{t("discover.downloadSelected")} ({selectedCount})
      </button>
    {/if}
  {/snippet}
</Modal>

<style>
  .variants { max-height: 340px; overflow: auto; border: 1px solid var(--border); border-radius: var(--radius-sm); }
  .variants tr { cursor: pointer; }
  .variants td :global(.chip) { margin-left: 6px; }
  .variants thead th { position: sticky; top: 0; background: var(--bg-elev); }
  .quality { width: 70px; height: 5px; border-radius: 9px; background: var(--bg-sunken); overflow: hidden; }
  .quality div { height: 100%; background: var(--accent); }
  .path { word-break: break-all; }
</style>
