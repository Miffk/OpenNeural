<script lang="ts">
  // A finished transcription: text or timed segments, with export.
  import { save } from "@tauri-apps/plugin-dialog";
  import { api } from "../api";
  import { app } from "../stores.svelte";
  import { t } from "../i18n/index.svelte";
  import { fileName, num, timestamp } from "../format";
  import Icon from "./Icon.svelte";
  import type { ChatMessage, Transcript } from "../types";

  let { message, source }: { message: ChatMessage; source: string | null } = $props();

  const transcript = $derived(message.stats?.transcript as Transcript | undefined);
  let view = $state<"text" | "segments">("text");
  let copied = $state(false);

  function langName(code: string) {
    try {
      return new Intl.DisplayNames([document.documentElement.lang || "en"], { type: "language" }).of(code) ?? code;
    } catch {
      return code;
    }
  }

  async function exportAs(format: "txt" | "srt" | "vtt") {
    if (!transcript) return;
    const base = source ? fileName(source).replace(/\.[^.]+$/, "") : "transcript";
    const path = await save({ defaultPath: `${base}.${format}`, filters: [{ name: format.toUpperCase(), extensions: [format] }] });
    if (!path) return;
    const text = await api.renderTranscript(transcript, format);
    if ((await app.attempt(() => api.saveTextFile(path, text))) !== undefined) app.toast("success", t("speech.saved"));
  }

  async function copy() {
    await navigator.clipboard.writeText(transcript?.text ?? message.content);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

<div class="transcript">
  <div class="head">
    <Icon name="speech" size={16} />
    <span class="grow small muted">{[transcript?.language ? t("speech.detected", { l: langName(transcript.language) }) : "", transcript ? t("speech.took", { n: num(transcript.elapsedSecs, 1) }) : ""].filter(Boolean).join(" · ")}</span>
    {#if transcript?.segments.length}
      <div class="seg">
        <button class:active={view === "text"} onclick={() => (view = "text")}>{t("speech.result")}</button>
        <button class:active={view === "segments"} onclick={() => (view = "segments")}>{t("speech.segments")}</button>
      </div>
    {/if}
  </div>
  {#if view === "segments" && transcript}
    <div class="segments">
      {#each transcript.segments as s}
        <div class="segment"><span class="time mono">{timestamp(s.startMs)}</span><span>{s.text}</span></div>
      {/each}
    </div>
  {:else}
    <div class="text">{transcript?.text ?? message.content}</div>
  {/if}
  <div class="actions">
    <button class="btn sm ghost" onclick={copy}><Icon name={copied ? "check" : "copy"} size={14} />{copied ? t("common.copied") : t("common.copy")}</button>
    <span class="spacer"></span>
    <button class="btn sm" onclick={() => exportAs("txt")}>TXT</button>
    <button class="btn sm" onclick={() => exportAs("srt")}>SRT</button>
    <button class="btn sm" onclick={() => exportAs("vtt")}>VTT</button>
  </div>
</div>

<style>
  .transcript { border: 1px solid var(--border); border-radius: 16px; background: var(--bg-elev); overflow: hidden; }
  .head { display: flex; align-items: center; gap: 8px; padding: 10px 14px; border-bottom: 1px solid var(--border); color: var(--text-2); }
  .text { padding: 14px 16px; white-space: pre-wrap; line-height: 1.65; max-height: 420px; overflow-y: auto; }
  .segments { max-height: 420px; overflow-y: auto; padding: 6px 0; }
  .segment { display: flex; gap: 14px; padding: 5px 16px; }
  .segment:hover { background: var(--bg-hover); }
  .time { color: var(--accent); flex-shrink: 0; font-size: 12px; padding-top: 2px; }
  .actions { display: flex; align-items: center; gap: 6px; padding: 8px 10px; border-top: 1px solid var(--border); background: var(--bg-sunken); }
  .seg { display: flex; gap: 2px; padding: 2px; background: var(--bg-sunken); border-radius: 8px; }
  .seg button { border: 0; background: transparent; padding: 3px 9px; border-radius: 6px; cursor: pointer; font-size: 12.5px; color: var(--text-2); }
  .seg button.active { background: var(--bg-elev); color: var(--text); box-shadow: var(--shadow); }
</style>
