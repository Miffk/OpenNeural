<script lang="ts">
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api } from "../lib/api";
  import { app } from "../lib/stores.svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { date, errorText, fileName, num, timestamp } from "../lib/format";
  import ModelSelect from "../lib/components/ModelSelect.svelte";
  import EngineGate from "../lib/components/EngineGate.svelte";
  import NoModels from "../lib/components/NoModels.svelte";
  import Progress from "../lib/components/Progress.svelte";
  import { FileMusic, AudioLines, Square, Copy, Save, FolderOpen, Trash2, Info } from "@lucide/svelte";
  import type { HistoryItem, Transcript } from "../lib/types";

  let modelId = $state<string | null>(app.pageModel);
  let file = $state<string | null>(null);
  let language = $state("auto");
  let translate = $state(false);
  let useGpu = $state(true);
  let running = $state(false);
  let progress = $state(0);
  let result = $state<Transcript | null>(null);
  let view = $state<"text" | "segments">("text");
  let history = $state<HistoryItem[]>([]);

  const LANGS = [
    "auto", "en", "ru", "uk", "de", "fr", "es", "pt", "it", "pl", "nl", "tr", "zh", "ja", "ko", "ar", "hi", "cs", "sv", "fi", "kk", "be",
  ];
  const langName = (code: string) => {
    if (code === "auto") return t("common.auto");
    try {
      return new Intl.DisplayNames([document.documentElement.lang || "en"], { type: "language" }).of(code) ?? code;
    } catch {
      return code;
    }
  };

  $effect(() => {
    app.historyVersion;
    refreshHistory();
  });

  async function refreshHistory() {
    history = await api.listHistory("transcript", 50).catch(() => []);
  }

  async function pick() {
    const p = await open({
      multiple: false,
      filters: [{ name: "Audio / Video", extensions: ["wav", "mp3", "flac", "ogg", "opus", "m4a", "aac", "mp4", "mkv", "webm", "mov", "avi", "wma"] }],
    });
    if (typeof p === "string") file = p;
  }

  async function start() {
    if (!modelId || !file) return;
    running = true;
    progress = 0;
    result = null;
    try {
      const res = await api.transcribe(modelId, file, { language: language === "auto" ? "" : language, translate, threads: 0, useGpu }, (p) => (progress = p));
      result = res.transcript;
      await refreshHistory();
    } catch (e) {
      const msg = errorText(e);
      if (!/cancel/i.test(msg)) app.toast("error", msg);
    } finally {
      running = false;
    }
  }

  async function exportAs(format: "txt" | "srt" | "vtt") {
    if (!result) return;
    const base = file ? fileName(file).replace(/\.[^.]+$/, "") : "transcript";
    const path = await save({ defaultPath: `${base}.${format}`, filters: [{ name: format.toUpperCase(), extensions: [format] }] });
    if (!path) return;
    const text = await api.renderTranscript(result, format);
    await app.attempt(() => api.saveTextFile(path, text));
  }

  function openItem(item: HistoryItem) {
    const tr = item.params?.transcript as Transcript | undefined;
    if (tr) {
      result = tr;
      file = item.prompt;
    }
  }
</script>

<div class="page">
  <div class="page-head"><h1 class="grow">{t("speech.title")}</h1></div>
  <EngineGate kind="whisper" />

  {#if !app.modelsOf("speech").length}
    <NoModels />
  {:else}
    <div class="layout">
      <section class="card col form">
        <div class="field"><span class="label">{t("nav.library")}</span><ModelSelect kinds={["speech"]} bind:value={modelId} disabled={running} /></div>
        <div class="field">
          <span class="label">{t("speech.file")}</span>
          <button class="drop" onclick={pick} disabled={running}>
            <FileMusic size={22} />
            <span class="ellipsis">{file ? fileName(file) : t("speech.pick")}</span>
          </button>
        </div>
        <div class="field">
          <label for="s-lang">{t("speech.language")}</label>
          <select id="s-lang" class="input" bind:value={language}>
            {#each LANGS as l}<option value={l}>{langName(l)}</option>{/each}
          </select>
        </div>
        <label class="check"><input type="checkbox" bind:checked={translate} />{t("speech.translate")}</label>
        <label class="check"><input type="checkbox" bind:checked={useGpu} />{t("speech.useGpu")}</label>
        <div class="alert info small"><Info size={15} /><span>{t("speech.ffmpegHint")}</span></div>
        {#if running}
          <Progress value={progress} max={100} />
          <button class="btn" onclick={() => api.cancelTranscription()}><Square size={15} />{t("common.stop")} · {progress}%</button>
        {:else}
          <button class="btn primary" onclick={start} disabled={!modelId || !file || !app.engine("whisper")?.executable}>
            <AudioLines size={16} />{t("speech.start")}
          </button>
        {/if}
      </section>

      <section class="card col result">
        <div class="row wrap">
          <h2 class="grow">{t("speech.result")}</h2>
          {#if result}
            <div class="tabs">
              <button class:active={view === "text"} onclick={() => (view = "text")}>{t("speech.result")}</button>
              <button class:active={view === "segments"} onclick={() => (view = "segments")}>{t("speech.segments")}</button>
            </div>
          {/if}
        </div>
        {#if result}
          <div class="row wrap small faint">
            {#if result.language}<span class="chip">{t("speech.detected", { l: langName(result.language) })}</span>{/if}
            <span class="chip">{t("speech.took", { n: num(result.elapsedSecs, 1) })}</span>
          </div>
          {#if view === "text"}
            <div class="text">{result.text}</div>
          {:else}
            <div class="segments">
              {#each result.segments as s}
                <div class="seg"><span class="mono faint">{timestamp(s.startMs)} → {timestamp(s.endMs)}</span><span>{s.text}</span></div>
              {/each}
            </div>
          {/if}
          <div class="row wrap">
            <button class="btn sm" onclick={() => navigator.clipboard.writeText(result!.text).then(() => app.toast("success", t("common.copied")))}>
              <Copy size={14} />{t("common.copy")}
            </button>
            <button class="btn sm" onclick={() => exportAs("txt")}><Save size={14} />{t("speech.exportTxt")}</button>
            <button class="btn sm" onclick={() => exportAs("srt")}><Save size={14} />{t("speech.exportSrt")}</button>
            <button class="btn sm" onclick={() => exportAs("vtt")}><Save size={14} />{t("speech.exportVtt")}</button>
          </div>
        {:else}
          <div class="empty faint"><AudioLines size={28} /></div>
        {/if}
      </section>
    </div>

    {#if history.length}
      <section class="col">
        <h2>{t("gen.history")}</h2>
        <div class="card list">
          {#each history as item (item.id)}
            <div class="hist">
              <button class="grow open" onclick={() => openItem(item)}>
                <span class="ellipsis">{fileName(item.prompt)}</span>
                <span class="faint small">{date(item.createdAt)} · {item.modelName}</span>
              </button>
              <button class="btn sm icon ghost" title={t("common.openFolder")} onclick={() => item.outputPath && revealItemInDir(item.outputPath)}><FolderOpen size={14} /></button>
              <button class="btn sm icon ghost danger" title={t("common.delete")} onclick={() => app.attempt(() => api.deleteHistory(item.id, true)).then(refreshHistory)}><Trash2 size={14} /></button>
            </div>
          {/each}
        </div>
      </section>
    {/if}
  {/if}
</div>

<style>
  .layout { display: grid; grid-template-columns: 340px minmax(0, 1fr); gap: 16px; align-items: start; }
  @media (max-width: 900px) { .layout { grid-template-columns: 1fr; } }
  .form { gap: 14px; }
  .drop {
    display: flex; align-items: center; gap: 10px; padding: 14px; border: 2px dashed var(--border-strong); border-radius: 10px;
    background: var(--bg-sunken); cursor: pointer; color: var(--text-2); min-width: 0;
  }
  .drop:hover { border-color: var(--accent); color: var(--accent); }
  .result { min-height: 360px; }
  .text { white-space: pre-wrap; line-height: 1.65; max-height: 55vh; overflow-y: auto; user-select: text; }
  .segments { max-height: 55vh; overflow-y: auto; display: flex; flex-direction: column; gap: 6px; }
  .seg { display: grid; grid-template-columns: 170px 1fr; gap: 10px; font-size: 13.5px; }
  .list { padding: 4px; }
  .hist { display: flex; align-items: center; gap: 6px; padding: 4px; border-radius: 8px; }
  .hist:hover { background: var(--bg-hover); }
  .open { display: flex; flex-direction: column; align-items: flex-start; border: 0; background: transparent; cursor: pointer; text-align: left; padding: 4px 8px; min-width: 0; }
</style>
