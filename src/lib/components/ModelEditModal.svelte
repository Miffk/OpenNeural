<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "../api";
  import { app } from "../stores.svelte";
  import { t, type MessageKey } from "../i18n/index.svelte";
  import { fileName } from "../format";
  import Modal from "./Modal.svelte";
  import FitBadge from "./FitBadge.svelte";
  import Icon from "./Icon.svelte";
  import type { ComponentRole, FitReport, LibraryModel, ModelKind } from "../types";

  let { model, onclose }: { model: LibraryModel; onclose: () => void } = $props();

  // Work on a deep copy so Cancel discards changes.
  // svelte-ignore state_referenced_locally
  let m = $state<LibraryModel>(structuredClone($state.snapshot(model)) as LibraryModel);
  let fit = $state<FitReport | null>(null);

  const ROLES: ComponentRole[] = ["model", "diffusion_model", "high_noise_diffusion_model", "vae", "clip_l", "clip_g", "t5xxl", "llm", "clip_vision"];
  const KINDS: ModelKind[] = ["llm", "image", "video", "speech", "component"];
  const isMedia = $derived(m.kind === "image" || m.kind === "video");

  $effect(() => {
    const ctx = m.settings.context ?? undefined;
    api.modelFit(model.id, ctx).then((f) => (fit = f)).catch(() => (fit = null));
  });

  $effect(() => {
    if (isMedia && !m.pipeline) ensurePipeline();
  });

  function ensurePipeline() {
    if (!m.pipeline) m.pipeline = { components: { diffusion_model: m.path }, defaults: {} };
    return m.pipeline;
  }

  async function pickComponent(role: ComponentRole) {
    const path = await open({ multiple: false, filters: [{ name: "Model", extensions: ["gguf", "safetensors", "ckpt", "sft", "bin", "pt"] }] });
    if (typeof path === "string") ensurePipeline().components[role] = path;
  }

  async function pickMmproj() {
    const path = await open({ multiple: false, filters: [{ name: "GGUF", extensions: ["gguf"] }] });
    if (typeof path === "string") m.mmproj = path;
  }

  function numOrNull(v: unknown): number | null {
    if (v === "" || v == null) return null;
    const n = Number(v);
    return isFinite(n) ? n : null;
  }

  async function save() {
    const s = m.settings;
    s.context = numOrNull(s.context);
    s.gpuLayers = numOrNull(s.gpuLayers);
    s.temperature = numOrNull(s.temperature);
    s.topP = numOrNull(s.topP);
    if (m.pipeline) {
      const d = m.pipeline.defaults;
      for (const k of ["steps", "cfgScale", "width", "height", "frames", "fps", "flowShift"] as const) d[k] = numOrNull(d[k]);
    }
    const ok = await app.attempt(() => api.updateModel($state.snapshot(m) as LibraryModel));
    if (ok !== undefined) onclose();
  }
</script>

<Modal title={model.name} {onclose} width={720}>
  <div class="grid2">
    <div class="field"><label for="m-name">{t("library.name")}</label><input id="m-name" class="input" bind:value={m.name} /></div>
    <div class="field">
      <label for="m-kind">{t("library.kind")}</label>
      <select id="m-kind" class="input" bind:value={m.kind}>
        {#each KINDS as k}<option value={k}>{t(`library.kind.${k}` as MessageKey)}</option>{/each}
      </select>
    </div>
  </div>
  <div class="field"><span class="label">{t("library.path")}</span><code class="small path">{m.path}</code></div>

  {#if fit}<div class="card"><FitBadge {fit} detailed /></div>{/if}

  {#if m.kind === "llm"}
    <div class="section-title">{t("library.settings")}</div>
    <div class="grid3">
      <div class="field"><label for="s-ctx">{t("settings.contextSize")}</label>
        <input id="s-ctx" class="input" type="number" min="512" step="512" placeholder={String(app.settings?.defaultContext ?? 8192)} bind:value={m.settings.context} /></div>
      <div class="field"><label for="s-ngl">{t("settings.gpuLayers")}</label>
        <input id="s-ngl" class="input" type="number" min="-1" placeholder={t("common.auto")} bind:value={m.settings.gpuLayers} /></div>
      <div class="field"><label for="s-temp">{t("settings.temperature")}</label>
        <input id="s-temp" class="input" type="number" min="0" max="2" step="0.05" placeholder="0.7" bind:value={m.settings.temperature} /></div>
    </div>
    <p class="hint">{t("settings.gpuLayersHint")}</p>
    <div class="field"><label for="s-sys">{t("settings.systemPrompt")}</label>
      <textarea id="s-sys" class="input" rows="3" bind:value={m.settings.systemPrompt}></textarea></div>
    <div class="field">
      <span class="label">{t("library.role.mmproj")}</span>
      <div class="row">
        <code class="small grow ellipsis">{m.mmproj ? fileName(m.mmproj) : t("common.none")}</code>
        <button class="btn sm" onclick={pickMmproj}><Icon name="folder" size={14} />{t("common.browse")}</button>
        {#if m.mmproj}<button class="btn sm icon ghost" onclick={() => (m.mmproj = null)} aria-label={t("common.remove")}><Icon name="close" size={14} /></button>{/if}
      </div>
    </div>
  {/if}

  {#if isMedia}
    <div class="section-title">{t("library.pipeline")}</div>
    <p class="hint">{t("library.pipelineHint")}</p>
    <table class="table">
      <tbody>
        {#each ROLES as role}
          {@const path = m.pipeline?.components[role]}
          <tr>
            <td class="small" style="width: 180px">{t(`library.role.${role}` as MessageKey)}</td>
            <td class="small mono ellipsis" style="max-width: 320px" title={path ?? ""}>{path ? fileName(path) : "—"}</td>
            <td style="width: 1%; white-space: nowrap">
              <button class="btn sm icon ghost" onclick={() => pickComponent(role)} aria-label={t("common.browse")}><Icon name="folder" size={14} /></button>
              {#if path}<button class="btn sm icon ghost" onclick={() => delete ensurePipeline().components[role]} aria-label={t("common.remove")}><Icon name="close" size={14} /></button>{/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if m.pipeline}
    {@const d = m.pipeline.defaults}
    <div class="grid3">
      <div class="field"><label for="d-w">{t("gen.width")}</label><input id="d-w" class="input" type="number" step="64" bind:value={d.width} /></div>
      <div class="field"><label for="d-h">{t("gen.height")}</label><input id="d-h" class="input" type="number" step="64" bind:value={d.height} /></div>
      <div class="field"><label for="d-st">{t("gen.steps")}</label><input id="d-st" class="input" type="number" min="1" bind:value={d.steps} /></div>
      <div class="field"><label for="d-cfg">{t("gen.cfg")}</label><input id="d-cfg" class="input" type="number" step="0.5" bind:value={d.cfgScale} /></div>
      <div class="field"><label for="d-smp">{t("gen.sampler")}</label><input id="d-smp" class="input" placeholder={t("common.default")} bind:value={d.sampler} /></div>
      {#if m.kind === "video"}
        <div class="field"><label for="d-fr">{t("gen.frames")}</label><input id="d-fr" class="input" type="number" min="1" bind:value={d.frames} /></div>
        <div class="field"><label for="d-fps">{t("gen.fps")}</label><input id="d-fps" class="input" type="number" min="1" bind:value={d.fps} /></div>
        <div class="field"><label for="d-fs">Flow shift</label><input id="d-fs" class="input" type="number" step="0.5" bind:value={d.flowShift} /></div>
      {/if}
    </div>
    <div class="field"><label for="d-neg">{t("gen.negative")}</label><textarea id="d-neg" class="input" rows="2" bind:value={d.negativePrompt}></textarea></div>
    {/if}
  {/if}

  {#if m.kind !== "component"}
    <details>
      <summary class="label">{t("common.advanced")}</summary>
      <div class="field" style="margin-top: 8px">
        <label for="s-args">{t("settings.extraArgs")}</label>
        <input id="s-args" class="input mono" placeholder="--flag value" bind:value={m.settings.extraArgs} />
      </div>
    </details>
  {/if}

  {#snippet footer()}
    <button class="btn" onclick={onclose}>{t("common.cancel")}</button>
    <button class="btn primary" onclick={save}>{t("common.save")}</button>
  {/snippet}
</Modal>

<style>
  .path { word-break: break-all; color: var(--text-2); }
  summary { cursor: pointer; }
</style>
