<script lang="ts">
  // Per-mode generation settings, opened from the composer.
  import { api } from "../api";
  import { app } from "../stores.svelte";
  import { sessions, type GenPrefs } from "../sessions.svelte";
  import { t } from "../i18n/index.svelte";
  import { num } from "../format";
  import Icon from "./Icon.svelte";
  import Popover from "./Popover.svelte";
  import Modal from "./Modal.svelte";
  import type { SessionKind } from "../types";

  let { kind, disabled = false }: { kind: SessionKind; disabled?: boolean } = $props();

  let open = $state(false);
  let systemPrompt = $state("");
  let logs = $state<string[] | null>(null);

  const gen = $derived<GenPrefs | null>(
    kind === "image" ? sessions.prefs.image : kind === "video" ? sessions.prefs.video
      : kind === "compare" && sessions.prefs.compareKind === "image" ? sessions.prefs.compareImage : null,
  );
  const video = $derived(kind === "video");
  const sizes = $derived(
    video
      ? [[832, 480], [480, 832], [640, 640], [1280, 704], [704, 1280]]
      : [[512, 512], [768, 768], [1024, 1024], [832, 1216], [1216, 832], [1344, 768], [768, 1344], [1536, 1024], [1024, 1536], [2048, 2048]],
  );
  const modelId = $derived(kind === "image" ? sessions.modelFor("image") : null);
  /** Edits from reference images: the output takes the first reference's size. */
  const refMode = $derived(kind === "image" && sessions.editMode(modelId) === "reference");
  const editing = $derived(refMode && sessions.draft.refs.length > 0);
  const magic = $derived(kind === "image" && sessions.hasMagicPrompt(modelId));
  const SAMPLERS = ["euler", "euler_a", "heun", "dpm2", "dpm++2s_a", "dpm++2m", "dpm++2mv2", "ipndm", "ipndm_v", "lcm", "ddim_trailing", "tcd"];
  const LANGS = ["auto", "en", "ru", "uk", "de", "fr", "es", "pt", "it", "pl", "nl", "tr", "zh", "ja", "ko", "ar", "hi", "cs", "sv", "fi", "kk", "be"];

  // Load the session's own system prompt when the panel opens.
  $effect(() => {
    if (open) systemPrompt = sessions.current?.systemPrompt ?? sessions.prefs.systemPrompt;
  });

  function langName(code: string) {
    if (code === "auto") return t("common.auto");
    try {
      return new Intl.DisplayNames([document.documentElement.lang || "en"], { type: "language" }).of(code) ?? code;
    } catch {
      return code;
    }
  }

  function save() {
    sessions.savePrefs();
  }

  async function saveSystemPrompt() {
    await sessions.setSystemPrompt(systemPrompt);
  }

  async function openLogs() {
    logs = await api.llmLogs().catch(() => []);
  }
</script>

<Popover bind:open placement="up" align="start" width={kind === "chat" || kind === "speech" ? 340 : 400}>
  {#snippet trigger(toggle, isOpen)}
    <button class="tool" class:open={isOpen} onclick={toggle} {disabled} title={t("params.title")}>
      <Icon name="sliders" size={17} /><span class="lbl">{t("params.title")}</span>
    </button>
  {/snippet}
  {#snippet children()}
    <div class="panel" oninput={save} onchange={save} role="group">
      {#if kind === "chat" || (kind === "compare" && sessions.prefs.compareKind === "llm")}
        <div class="field">
          <label for="p-sys">{t("chat.systemPrompt")}</label>
          <textarea id="p-sys" class="input" rows="4" bind:value={systemPrompt} onblur={saveSystemPrompt} placeholder={t("params.systemHint")}></textarea>
        </div>
        {#if kind === "chat"}
          <div class="field">
            <label for="p-temp">{t("settings.temperature")}: {sessions.prefs.temperature == null ? t("common.default") : num(sessions.prefs.temperature, 2)}</label>
            <div class="row">
              <input id="p-temp" type="range" min="0" max="2" step="0.05" value={sessions.prefs.temperature ?? 0.8}
                oninput={(e) => (sessions.prefs.temperature = Number(e.currentTarget.value))} />
              <button class="btn sm ghost icon" title={t("common.reset")} onclick={() => { sessions.prefs.temperature = null; save(); }}><Icon name="reset" size={14} /></button>
            </div>
          </div>
          {#if app.llm}
            <div class="loaded">
              <div class="grow col" style="gap: 0">
                <span class="small">{t("chat.loaded", { name: app.llm.modelName })}</span>
                <span class="faint small">{t("chat.contextHint", { ctx: app.llm.options.context, ngl: app.llm.options.gpuLayers })}</span>
              </div>
              <button class="btn sm ghost icon" title={t("chat.logs")} onclick={openLogs}><Icon name="terminal" size={15} /></button>
              <button class="btn sm" onclick={() => app.unloadLlm()} disabled={sessions.engineBusy("chat")}><Icon name="power" size={14} />{t("chat.unload")}</button>
            </div>
          {/if}
        {/if}
      {:else if kind === "speech"}
        <div class="field">
          <label for="p-lang">{t("speech.language")}</label>
          <select id="p-lang" class="input" bind:value={sessions.prefs.speech.language}>
            {#each LANGS as l}<option value={l}>{langName(l)}</option>{/each}
          </select>
        </div>
        <label class="check"><input type="checkbox" bind:checked={sessions.prefs.speech.translate} />{t("speech.translate")}</label>
        <label class="check"><input type="checkbox" bind:checked={sessions.prefs.speech.useGpu} />{t("speech.useGpu")}</label>
        <p class="hint">{t("speech.ffmpegHint")}</p>
      {/if}

      {#if gen && editing}
        <p class="hint">{t("gen.sizeFromReference")}</p>
      {/if}
      {#if gen && !editing}
        <div class="field">
          <span class="label">{t("gen.presetSize")}</span>
          <div class="sizes">
            {#each sizes as [w, h]}
              <button class="size" class:on={w === gen.width && h === gen.height} onclick={() => { gen.width = w; gen.height = h; save(); }}>
                <span class="ratio" style:aspect-ratio="{w} / {h}"></span>{w}×{h}
              </button>
            {/each}
          </div>
        </div>
      {/if}
      {#if gen}
        <div class="grid2">
          {#if !editing}
            <div class="field"><label for="p-w">{t("gen.width")}</label><input id="p-w" class="input" type="number" step="16" min="64" bind:value={gen.width} /></div>
            <div class="field"><label for="p-h">{t("gen.height")}</label><input id="p-h" class="input" type="number" step="16" min="64" bind:value={gen.height} /></div>
          {/if}
          <div class="field"><label for="p-steps">{t("gen.steps")}</label><input id="p-steps" class="input" type="number" min="1" max="150" bind:value={gen.steps} /></div>
          <div class="field"><label for="p-cfg">{t("gen.cfg")}</label><input id="p-cfg" class="input" type="number" step="0.5" min="0" bind:value={gen.cfg} /></div>
          {#if video}
            <div class="field"><label for="p-fr">{t("gen.frames")}</label><input id="p-fr" class="input" type="number" min="1" step="4" bind:value={gen.frames} /></div>
            <div class="field"><label for="p-fps">{t("gen.fps")}</label><input id="p-fps" class="input" type="number" min="1" max="60" bind:value={gen.fps} /></div>
          {:else if kind === "image"}
            <div class="field"><label for="p-batch">{t("gen.batch")}</label><input id="p-batch" class="input" type="number" min="1" max="8" bind:value={gen.batch} /></div>
          {/if}
          <div class="field">
            <label for="p-seed">{t("gen.seed")}</label>
            <div class="row" style="gap: 4px">
              <input id="p-seed" class="input" type="number" bind:value={gen.seed} title={t("gen.seedRandom")} />
              <button class="btn icon" title={t("gen.seedRandom")} onclick={() => { gen.seed = -1; save(); }}><Icon name="dice" size={16} /></button>
            </div>
          </div>
        </div>
        {#if kind !== "compare"}
          <div class="field">
            <label for="p-neg">{t("gen.negative")}</label>
            <textarea id="p-neg" class="input" rows="2" bind:value={gen.negative}></textarea>
          </div>
          {#if magic || refMode}
            <div class="col" style="gap: 4px">
              {#if magic}
                <label class="check"><input type="checkbox" bind:checked={gen.magicPrompt} />{t("gen.magicPrompt")}</label>
                <p class="hint">{t(refMode ? "gen.magicPromptEditHint" : "gen.magicPromptHint")}</p>
              {/if}
              {#if refMode}
                <label class="check"><input type="checkbox" bind:checked={gen.snapback} />Snapback</label>
                <p class="hint">{t("gen.snapbackHint")}</p>
              {/if}
            </div>
          {/if}
          {#if sessions.draft.file && !refMode}
            <div class="field">
              <label for="p-str">{t("gen.strength")}: {num(gen.strength, 2)}</label>
              <input id="p-str" type="range" min="0.05" max="1" step="0.05" bind:value={gen.strength} />
            </div>
          {/if}
          <details>
            <summary class="label">{t("common.advanced")}</summary>
            <div class="col" style="margin-top: 10px">
              <div class="field">
                <label for="p-smp">{t("gen.sampler")}</label>
                <select id="p-smp" class="input" bind:value={gen.sampler}>
                  <option value="">{t("common.default")}</option>
                  {#each SAMPLERS as s}<option value={s}>{s}</option>{/each}
                </select>
              </div>
              {#if video}
                <div class="field"><label for="p-fs">Flow shift</label><input id="p-fs" class="input" type="number" step="0.5" placeholder={t("common.auto")} bind:value={gen.flowShift} /></div>
              {/if}
              <span class="label">{t("gen.flags")}</span>
              <label class="check"><input type="checkbox" bind:checked={gen.offload} />{t("gen.offload")}</label>
              <label class="check"><input type="checkbox" bind:checked={gen.vaeTiling} />{t("gen.vaeTiling")}</label>
              <label class="check"><input type="checkbox" bind:checked={gen.flashAttn} />{t("gen.flashAttn")}</label>
            </div>
          </details>
          {#if video}<p class="hint">{t("gen.videoHint")}</p>{/if}
        {/if}
      {/if}
    </div>
  {/snippet}
</Popover>

{#if logs}
  <Modal title={t("chat.logs")} onclose={() => (logs = null)} width={900}>
    <pre class="logs">{logs.join("\n") || "—"}</pre>
  </Modal>
{/if}

<style>
  .tool {
    display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 9px; border-radius: 9px; border: 0;
    background: transparent; color: var(--text-2); cursor: pointer; font-weight: 500;
  }
  .tool:hover:not(:disabled), .tool.open { background: var(--bg-hover); color: var(--text); }
  .tool:disabled { opacity: .5; cursor: default; }
  @media (max-width: 1100px) { .lbl { display: none; } }
  .panel { display: flex; flex-direction: column; gap: 12px; padding: 8px 8px 10px; }
  .sizes { display: flex; flex-wrap: wrap; gap: 6px; }
  .size {
    display: inline-flex; align-items: center; gap: 6px; padding: 5px 9px; border-radius: 8px; border: 1px solid var(--border);
    background: var(--bg-elev); cursor: pointer; font-size: 12.5px; font-variant-numeric: tabular-nums; color: var(--text-2);
  }
  .size.on { border-color: var(--accent); color: var(--accent); background: var(--accent-soft); }
  .ratio { height: 13px; border: 1.5px solid currentColor; border-radius: 2px; max-width: 22px; }
  .loaded { display: flex; align-items: center; gap: 6px; padding: 8px 10px; border-radius: 10px; background: var(--bg-sunken); }
  summary { cursor: pointer; }
  .logs { max-height: 60vh; overflow: auto; background: var(--bg-sunken); padding: 10px; border-radius: 8px; margin: 0; white-space: pre-wrap; font-size: 12px; }
</style>
