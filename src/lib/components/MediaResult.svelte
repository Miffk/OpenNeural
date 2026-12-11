<script lang="ts">
  // Generated images / videos of one turn, with a viewer and quick actions.
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api } from "../api";
  import { sessions } from "../sessions.svelte";
  import { t } from "../i18n/index.svelte";
  import { num } from "../format";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import type { ChatMessage, GenRequest } from "../types";

  let { message, fresh = false, maxHeight = 440 }: { message: ChatMessage; fresh?: boolean; maxHeight?: number } = $props();

  const stats = $derived(message.stats ?? {});
  const req = $derived(stats.request as GenRequest | undefined);
  const video = $derived(req?.mode === "video" || message.outputs.some((p) => /\.(mp4|webm|avi|mov)$/i.test(p)));
  const many = $derived(message.outputs.length > 1);
  let viewing = $state<number | null>(null);

  const src = (p: string) => convertFileSrc(p);

  const modelId = $derived(sessions.current?.modelId ?? (req ? sessions.modelFor(req.mode) : null));
  /** The model edits from references: "Edit" continues from this picture. */
  const refMode = $derived(req?.mode === "image" && sessions.editMode(modelId) === "reference");
  const caption = $derived.by(() => {
    if (typeof stats.caption !== "string") return null;
    try {
      return JSON.stringify(JSON.parse(stats.caption), null, 2);
    } catch {
      return stats.caption as string;
    }
  });
  let showCaption = $state(false);

  async function useAsStart(path: string) {
    await api.allowAsset(path).catch(() => {});
    if (refMode) sessions.draft.refs = [path];
    else sessions.draft.file = path;
    viewing = null;
  }

  function again() {
    if (!req || sessions.runs[message.chatId]) return;
    if (!modelId) return;
    sessions.generate(message.chatId, req.mode, modelId, req.prompt, req.initImage ?? null, { ...req, seed: -1 });
  }

  function onKey(e: KeyboardEvent) {
    if (viewing == null) return;
    if (e.key === "ArrowRight") viewing = (viewing + 1) % message.outputs.length;
    if (e.key === "ArrowLeft") viewing = (viewing - 1 + message.outputs.length) % message.outputs.length;
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="media" class:many class:fresh>
  {#each message.outputs as path, i (path)}
    {#if video}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video src={src(path)} controls loop autoplay muted playsinline style:max-height="{maxHeight}px"></video>
    {:else}
      <button class="tile" onclick={() => (viewing = i)} style:--delay="{i * 90}ms">
        <img src={src(path)} alt={req?.prompt ?? ""} style:max-height="{many ? maxHeight / 2 : maxHeight}px" />
      </button>
    {/if}
  {/each}
</div>
<div class="meta">
  {#if req}
    <span>{req.width}×{req.height}</span><span>·</span><span>{t("gen.steps")} {req.steps}</span>
    {#if stats.seed != null}<span>·</span><span>{t("gen.seed")} {stats.seed}</span>{/if}
  {/if}
  {#if stats.elapsedSecs}<span>·</span><span>{t("gen.took", { n: num(stats.elapsedSecs, 1) })}</span>{/if}
  {#if stats.model}<span>·</span><span class="ellipsis">{stats.model}</span>{/if}
  {#if caption}<span>·</span><button class="link" onclick={() => (showCaption = !showCaption)}>{t("gen.magicPrompt")}</button>{/if}
  <span class="spacer"></span>
  {#if refMode && message.outputs.length === 1}
    <button class="btn sm ghost" onclick={() => useAsStart(message.outputs[0])} disabled={!!sessions.runs[message.chatId]} title={t("media.editHint")}><Icon name="image-add" size={14} />{t("media.edit")}</button>
  {/if}
  {#if req}
    <button class="btn sm ghost" onclick={again} disabled={!!sessions.runs[message.chatId]} title={t("media.againHint")}><Icon name="refresh" size={14} />{t("media.again")}</button>
  {/if}
  {#if message.outputs[0]}
    <button class="btn sm ghost icon" title={t("common.openFolder")} onclick={() => revealItemInDir(message.outputs[0])}><Icon name="folder" size={14} /></button>
  {/if}
</div>

{#if caption && showCaption}
  <div class="caption">
    <pre>{caption}</pre>
    <button class="btn sm ghost icon" title={t("common.copy")} onclick={() => navigator.clipboard.writeText(caption)}><Icon name="copy" size={14} /></button>
  </div>
{/if}

{#if viewing != null}
  {@const path = message.outputs[viewing]}
  <Modal title={req?.prompt ?? ""} onclose={() => (viewing = null)} width={1100}>
    <div class="viewer">
      {#if many}<button class="nav left" onclick={() => (viewing = (viewing! - 1 + message.outputs.length) % message.outputs.length)} aria-label="Previous"><Icon name="chevron-left" size={20} /></button>{/if}
      <img src={src(path)} alt={req?.prompt ?? ""} />
      {#if many}<button class="nav right" onclick={() => (viewing = (viewing! + 1) % message.outputs.length)} aria-label="Next"><Icon name="chevron-right" size={20} /></button>{/if}
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => navigator.clipboard.writeText(req?.prompt ?? "")}><Icon name="copy" size={15} />{t("media.copyPrompt")}</button>
      <span class="spacer"></span>
      {#if req?.mode !== "video"}
        <button class="btn" onclick={() => useAsStart(path)}><Icon name="image-add" size={15} />{t(refMode ? "media.edit" : "media.useAsStart")}</button>
      {/if}
      <button class="btn primary" onclick={() => revealItemInDir(path)}><Icon name="folder" size={15} />{t("common.openFolder")}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .media { display: flex; flex-wrap: wrap; gap: 8px; }
  .media.many { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); max-width: 640px; }
  .tile { padding: 0; border: 0; background: transparent; cursor: zoom-in; border-radius: 16px; overflow: hidden; display: block; }
  .tile img, video { display: block; max-width: 100%; border-radius: 16px; border: 1px solid var(--border); }
  .media.many .tile img { width: 100%; object-fit: cover; aspect-ratio: 1; }
  .fresh .tile img, .fresh video { animation: develop 1.1s cubic-bezier(.2, .7, .2, 1) both; animation-delay: var(--delay, 0ms); }
  @keyframes develop {
    from { filter: blur(18px) saturate(.3) brightness(1.15); opacity: .4; transform: scale(.985); }
    60% { opacity: 1; }
    to { filter: none; opacity: 1; transform: none; }
  }
  @media (prefers-reduced-motion: reduce) { .fresh .tile img, .fresh video { animation: none; } }
  .meta { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--text-3); margin-top: 6px; flex-wrap: wrap; }
  .link { border: 0; background: none; padding: 0; color: var(--accent); cursor: pointer; font: inherit; }
  .caption { display: flex; align-items: flex-start; gap: 6px; margin-top: 6px; padding: 8px 10px; border-radius: 10px; background: var(--bg-sunken); max-width: 640px; }
  .caption pre { flex: 1; margin: 0; max-height: 240px; overflow: auto; white-space: pre-wrap; font-size: 12px; }
  .viewer { position: relative; display: flex; justify-content: center; background: var(--bg-sunken); border-radius: 12px; }
  .viewer img { max-width: 100%; max-height: 70vh; border-radius: 12px; }
  .nav {
    position: absolute; top: 50%; transform: translateY(-50%); width: 38px; height: 38px; border-radius: 50%; border: 1px solid var(--border);
    background: color-mix(in srgb, var(--bg-elev) 85%, transparent); display: flex; align-items: center; justify-content: center; cursor: pointer;
  }
  .nav.left { left: 10px; }
  .nav.right { right: 10px; }
</style>
