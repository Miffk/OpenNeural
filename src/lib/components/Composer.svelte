<script lang="ts">
  // The prompt box shared by every mode: always at the bottom of a session
  // (or in the middle of the Create screen), with attachments, settings and model.
  import { onMount, tick } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { api } from "../api";
  import { errorText } from "../format";
  import { app } from "../stores.svelte";
  import { sessions, MODEL_KIND } from "../sessions.svelte";
  import { t, type MessageKey } from "../i18n/index.svelte";
  import { fileName } from "../format";
  import Icon from "./Icon.svelte";
  import ModelPicker from "./ModelPicker.svelte";
  import ParamsPopover from "./ParamsPopover.svelte";

  let { autofocus = false }: { autofocus?: boolean } = $props();

  const AUDIO_EXT = ["wav", "mp3", "flac", "ogg", "opus", "m4a", "aac", "mp4", "mkv", "webm", "mov", "avi", "wma"];
  const IMAGE_EXT = ["png", "jpg", "jpeg", "webp", "bmp"];
  const extOf = (p: string) => p.split(".").pop()?.toLowerCase() ?? "";

  let textarea: HTMLTextAreaElement | undefined = $state();
  /** A file is being dragged over the window. */
  let dragging = $state(false);
  let imageInput: HTMLInputElement | undefined = $state();

  const kind = $derived(sessions.kind);
  const draft = $derived(sessions.draft);
  const run = $derived(sessions.runs[sessions.currentId]);
  const modelId = $derived(kind === "compare" ? null : sessions.modelFor(kind));
  const model = $derived(app.models.find((m) => m.id === modelId) ?? null);
  const engineKind = $derived(kind === "compare" ? (sessions.prefs.compareKind === "llm" ? "llama" : "diffusion") : ({ chat: "llama", image: "diffusion", video: "diffusion", speech: "whisper" } as const)[kind]);
  /** Attached pictures are references to edit (Ideogram 4.6, Kontext…), not a start image. */
  const refMode = $derived(kind === "image" && sessions.editMode(modelId) === "reference");
  const MAX_REFS = 6;
  const engineReady = $derived(!!app.engine(engineKind)?.executable);
  const busy = $derived(!run && sessions.engineBusy(kind));
  const canAttach = $derived(kind === "chat" ? !!model?.mmproj : kind === "image" || kind === "video" || kind === "speech");
  const ready = $derived.by(() => {
    if (run || busy || !engineReady) return false;
    if (kind === "compare") return sessions.compareModels().length >= 2 && !!draft.text.trim();
    if (!modelId) return false;
    if (kind === "speech") return !!draft.file;
    if (kind === "chat") return !!draft.text.trim() || draft.images.length > 0;
    return !!draft.text.trim();
  });
  const placeholder = $derived(refMode && draft.refs.length ? t("composer.placeholder.edit") : t(`composer.placeholder.${kind}` as MessageKey));

  onMount(() => {
    if (autofocus) textarea?.focus();
    // Files dropped anywhere on the window go to the composer of the open session.
    let unlisten: (() => void) | undefined;
    let disposed = false;
    getCurrentWebview()
      .onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "enter" || p.type === "over") dragging = acceptsDrops;
        else if (p.type === "leave") dragging = false;
        else if (p.type === "drop") {
          dragging = false;
          if (acceptsDrops) addFiles(p.paths);
        }
      })
      .then((fn) => (disposed ? fn() : (unlisten = fn)))
      .catch(() => { /* not running inside Tauri */ });
    return () => {
      disposed = true;
      unlisten?.();
    };
  });

  const acceptsDrops = $derived(!run && kind !== "compare" && !!modelId);

  /** Use dropped or picked files the way the current mode understands them. */
  async function addFiles(paths: string[]) {
    if (kind === "speech") {
      const audio = paths.find((p) => AUDIO_EXT.includes(extOf(p)));
      if (audio) draft.file = audio;
      else app.toast("error", t("composer.dropAudio"));
    } else if (kind === "image" || kind === "video") {
      const imgs = paths.filter((p) => IMAGE_EXT.includes(extOf(p)));
      if (!imgs.length) return app.toast("error", t("composer.dropImage"));
      if (refMode) await addRefs(imgs);
      else await setStartImage(imgs[0]);
    } else if (kind === "chat") {
      if (!model?.mmproj) return app.toast("error", t("chat.visionOnly"));
      const imgs = paths.filter((p) => [...IMAGE_EXT, "gif"].includes(extOf(p)));
      if (!imgs.length) return app.toast("error", t("composer.dropImage"));
      for (const p of imgs) {
        try {
          draft.images.push(await api.readImageDataUrl(p));
        } catch (e) {
          app.toast("error", errorText(e));
        }
      }
    }
  }

  async function setStartImage(path: string) {
    // The preview is loaded through the asset protocol, which only serves allowed files.
    await api.allowAsset(path).catch(() => {});
    draft.file = path;
  }

  async function addRefs(paths: string[]) {
    for (const p of paths) {
      if (draft.refs.includes(p)) continue;
      if (draft.refs.length >= MAX_REFS) {
        app.toast("info", t("gen.refsLimit", { n: MAX_REFS }));
        break;
      }
      await api.allowAsset(p).catch(() => {});
      draft.refs.push(p);
    }
  }

  // Use a model's recommended size/steps the first time it is the one in use.
  $effect(() => {
    if ((kind === "image" || kind === "video") && modelId && sessions.prefs.defaultsFor[kind] !== modelId) {
      sessions.applyModelDefaults(kind, modelId);
    }
  });

  // Focus the box when switching sessions or modes.
  $effect(() => {
    sessions.currentId;
    kind;
    tick().then(() => textarea?.focus());
  });

  function onKey(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      if (ready) sessions.submit();
    }
  }

  async function attach() {
    if (kind === "chat") {
      imageInput?.click();
      return;
    }
    const filters = kind === "speech" ? [{ name: "Audio / Video", extensions: AUDIO_EXT }] : [{ name: "Image", extensions: IMAGE_EXT }];
    if (refMode) {
      const picked = await openDialog({ multiple: true, filters });
      if (picked) await addRefs(Array.isArray(picked) ? picked : [picked]);
      return;
    }
    const p = await openDialog({ multiple: false, filters });
    if (typeof p !== "string") return;
    if (kind === "speech") draft.file = p;
    else await setStartImage(p);
  }

  function readImages(e: Event) {
    const input = e.target as HTMLInputElement;
    for (const f of Array.from(input.files ?? [])) {
      const reader = new FileReader();
      reader.onload = () => draft.images.push(reader.result as string);
      reader.readAsDataURL(f);
    }
    input.value = "";
  }

  function onPaste(e: ClipboardEvent) {
    if (kind !== "chat" || !model?.mmproj) return;
    for (const item of Array.from(e.clipboardData?.items ?? [])) {
      const f = item.kind === "file" ? item.getAsFile() : null;
      if (f && f.type.startsWith("image/")) {
        const reader = new FileReader();
        reader.onload = () => draft.images.push(reader.result as string);
        reader.readAsDataURL(f);
      }
    }
  }

  const attachTitle = $derived(
    kind === "chat" ? (model?.mmproj ? t("chat.attachImage") : t("chat.visionOnly")) : kind === "speech" ? t("speech.pick") : refMode ? t("gen.addReference") : t("gen.initImage"),
  );
</script>

<div class="composer" class:running={!!run} class:dragging>
  {#if dragging}
    <div class="drop-hint"><Icon name={kind === "speech" ? "file-audio" : "image-add"} size={18} />{t(kind === "speech" ? "composer.dropAudioHere" : "composer.dropImageHere")}</div>
  {/if}
  {#if !engineReady}
    <div class="notice">
      <Icon name="warning" size={16} />
      <span class="grow">{t("common.engineMissing", { engine: engineKind === "llama" ? "llama.cpp" : engineKind === "whisper" ? "whisper.cpp" : "stable-diffusion.cpp" })}</span>
      <button class="btn sm primary" onclick={() => app.openSettings("engines")}>{t("common.goEngines")}</button>
    </div>
  {/if}

  {#if draft.images.length || (refMode && draft.refs.length) || (!refMode && draft.file && kind !== "speech")}
    <div class="attachments">
      {#each draft.images as src, i}
        <div class="thumb"><img {src} alt="" /><button onclick={() => draft.images.splice(i, 1)} aria-label={t("common.remove")}><Icon name="close" size={12} /></button></div>
      {/each}
      {#if refMode}
        {#each draft.refs as ref, i (ref)}
          <div class="thumb wide" title={t("gen.refHint")}>
            <img src={convertFileSrc(ref)} alt="" />
            <span class="cap">{t("gen.refN", { n: i + 1 })}</span>
            <button onclick={() => draft.refs.splice(i, 1)} aria-label={t("common.remove")}><Icon name="close" size={12} /></button>
          </div>
        {/each}
      {:else if draft.file && (kind === "image" || kind === "video")}
        <div class="thumb wide">
          <img src={convertFileSrc(draft.file)} alt="" />
          <span class="cap">{t("gen.initImage")}</span>
          <button onclick={() => (draft.file = null)} aria-label={t("common.remove")}><Icon name="close" size={12} /></button>
        </div>
      {/if}
    </div>
  {/if}

  {#if kind === "speech"}
    <button class="dropzone" onclick={attach} disabled={!!run}>
      <Icon name="file-audio" size={22} />
      <span class="grow ellipsis">{draft.file ? fileName(draft.file) : t("speech.pick")}</span>
      {#if draft.file}<span class="faint small">{t("composer.changeFile")}</span>{/if}
    </button>
  {:else}
    <textarea
      bind:this={textarea} rows="1" {placeholder} bind:value={draft.text} onkeydown={onKey} onpaste={onPaste}
      disabled={kind !== "compare" && !modelId}
    ></textarea>
  {/if}

  <div class="toolbar">
    {#if kind !== "compare"}
      <input type="file" accept="image/*" multiple hidden bind:this={imageInput} onchange={readImages} />
      <button class="tool icon" onclick={attach} disabled={!canAttach || !!run} title={attachTitle}>
        <Icon name={kind === "speech" ? "upload" : kind === "chat" ? "attach" : "image-add"} size={18} />
      </button>
    {/if}
    <ParamsPopover {kind} />
    <span class="spacer"></span>
    {#if busy}<span class="faint small busy"><Icon name="loader" size={14} />{t("composer.busy")}</span>{/if}
    <ModelPicker {kind} disabled={!!run} />
    {#if run}
      <button class="send stop" onclick={() => sessions.stop(sessions.currentId)} title={t("common.stop")}><Icon name="stop" size={16} /></button>
    {:else}
      <button class="send" onclick={() => sessions.submit()} disabled={!ready} title={t(kind === "speech" ? "speech.start" : kind === "chat" ? "chat.send" : kind === "compare" ? "compare.run" : "gen.generate")}>
        <Icon name="send" size={17} />
      </button>
    {/if}
  </div>
</div>

{#if kind !== "compare" && !app.modelsOf(MODEL_KIND[kind]).length}
  <p class="below">{t("composer.noModels")}</p>
{/if}

<style>
  .composer {
    width: 100%; background: var(--bg-elev); border: 1px solid var(--border); border-radius: 22px; box-shadow: var(--shadow);
    padding: 10px 10px 8px; display: flex; flex-direction: column; gap: 6px; transition: border-color .15s, box-shadow .15s;
  }
  .composer { position: relative; }
  .composer.dragging { border-color: var(--accent); border-style: dashed; box-shadow: var(--shadow), 0 0 0 4px var(--accent-soft); }
  .drop-hint {
    position: absolute; inset: 0; z-index: 2; border-radius: inherit; display: flex; align-items: center; justify-content: center; gap: 8px;
    background: color-mix(in srgb, var(--bg-elev) 88%, transparent); color: var(--accent); font-weight: 600; pointer-events: none;
  }
  .composer:focus-within { border-color: var(--border-strong); box-shadow: var(--shadow), 0 0 0 3px var(--accent-soft); }
  textarea {
    border: 0; outline: none; background: transparent; resize: none; padding: 6px 8px; min-height: 40px; max-height: 240px;
    field-sizing: content; line-height: 1.5; font-size: 15px;
  }
  textarea:disabled { opacity: .6; }
  .toolbar { display: flex; align-items: center; gap: 2px; }
  .tool {
    display: inline-flex; align-items: center; justify-content: center; height: 32px; min-width: 32px; padding: 0 8px; border: 0; border-radius: 9px;
    background: transparent; color: var(--text-2); cursor: pointer;
  }
  .tool:hover:not(:disabled) { background: var(--bg-hover); color: var(--text); }
  .tool:disabled { opacity: .4; cursor: default; }
  .send {
    width: 36px; height: 36px; border-radius: 50%; border: 0; display: inline-flex; align-items: center; justify-content: center; margin-left: 4px;
    background: var(--text); color: var(--bg); cursor: pointer; transition: opacity .15s, transform .1s;
  }
  .send:hover:not(:disabled) { transform: scale(1.05); }
  .send:disabled { opacity: .25; cursor: default; }
  .send.stop { background: var(--text); }
  .busy { display: inline-flex; align-items: center; gap: 5px; margin-right: 4px; }
  .attachments { display: flex; gap: 8px; flex-wrap: wrap; padding: 4px 4px 0; }
  .thumb { position: relative; }
  .thumb img { width: 64px; height: 64px; object-fit: cover; border-radius: 12px; border: 1px solid var(--border); display: block; }
  .thumb.wide { display: flex; align-items: center; gap: 8px; padding-right: 10px; background: var(--bg-sunken); border-radius: 12px; }
  .thumb.wide img { width: 48px; height: 48px; }
  .cap { font-size: 12.5px; color: var(--text-2); }
  .thumb button {
    position: absolute; top: -6px; right: -6px; width: 20px; height: 20px; border-radius: 50%; border: 0;
    background: var(--text); color: var(--bg); display: flex; align-items: center; justify-content: center; cursor: pointer;
  }
  .dropzone {
    display: flex; align-items: center; gap: 10px; padding: 14px; border: 1.5px dashed var(--border-strong); border-radius: 14px;
    background: var(--bg-sunken); color: var(--text-2); cursor: pointer; text-align: left;
  }
  .dropzone:hover:not(:disabled) { border-color: var(--accent); color: var(--text); }
  .notice {
    display: flex; align-items: center; gap: 8px; padding: 8px 8px 8px 12px; border-radius: 12px; background: var(--yellow-soft); color: var(--text);
    font-size: 13px;
  }
  .notice :global(.icon) { color: var(--yellow); }
  .below { text-align: center; font-size: 12.5px; color: var(--text-3); margin-top: 8px; }
</style>
