<script lang="ts">
  import { onMount, tick } from "svelte";
  import { api } from "../lib/api";
  import { app } from "../lib/stores.svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { errorText, ms, num } from "../lib/format";
  import { renderMarkdown, handleLinkClick } from "../lib/markdown";
  import ModelSelect from "../lib/components/ModelSelect.svelte";
  import EngineGate from "../lib/components/EngineGate.svelte";
  import NoModels from "../lib/components/NoModels.svelte";
  import Modal from "../lib/components/Modal.svelte";
  import {
    Plus, Send, Square, Paperclip, Trash2, RotateCcw, Copy, Power, LoaderCircle, Terminal, X, Brain, Settings2,
  } from "@lucide/svelte";
  import type { Chat, ChatMessage, GenStats } from "../lib/types";

  let chats = $state<Chat[]>([]);
  let chatId = $state<string | null>(null);
  let messages = $state<ChatMessage[]>([]);
  let modelId = $state<string | null>(app.pageModel ?? app.llm?.modelId ?? null);
  let input = $state("");
  let images = $state<string[]>([]);
  let generating = $state(false);
  let streamText = $state("");
  let streamReasoning = $state("");
  let pendingUser = $state<ChatMessage | null>(null);
  let showLogs = $state(false);
  let logs = $state<string[]>([]);
  let showSystem = $state(false);
  let systemPrompt = $state("");
  let scroller: HTMLDivElement | undefined = $state();
  let fileInput: HTMLInputElement | undefined = $state();

  const model = $derived(app.models.find((m) => m.id === modelId) ?? null);
  const loadedHere = $derived(app.llm != null && app.llm.modelId === modelId);
  const currentChat = $derived(chats.find((c) => c.id === chatId) ?? null);

  onMount(() => {
    refreshChats();
  });

  async function refreshChats() {
    chats = await api.listChats();
  }

  async function openChat(id: string | null) {
    if (generating) return;
    chatId = id;
    pendingUser = null;
    messages = id ? await api.getMessages(id) : [];
    const c = chats.find((x) => x.id === id);
    if (c?.modelId && app.models.some((m) => m.id === c.modelId)) modelId = c.modelId;
    systemPrompt = c?.systemPrompt ?? model?.settings.systemPrompt ?? "";
    await scrollDown();
  }

  async function scrollDown() {
    await tick();
    scroller?.scrollTo({ top: scroller.scrollHeight });
  }

  async function load() {
    if (!modelId) return;
    await app.attempt(() => app.loadLlm(modelId!, model?.settings.context, model?.settings.gpuLayers));
  }

  async function send(regenerate = false) {
    if (!modelId || generating) return;
    const content = regenerate ? "" : input.trim();
    if (!regenerate && !content && !images.length) return;
    if (!loadedHere) {
      await load();
      if (!loadedHere) return;
    }
    generating = true;
    streamText = "";
    streamReasoning = "";
    if (!regenerate) {
      pendingUser = { id: "pending", chatId: chatId ?? "", role: "user", content, images: [...images], stats: null, createdAt: new Date().toISOString() };
      input = "";
      images = [];
    }
    await scrollDown();
    try {
      const sp = systemPrompt.trim() ? systemPrompt : null;
      const res = await api.chatSend(
        { chatId, modelId, content, images: pendingUser?.images ?? [], systemPrompt: sp, params: {} },
        (e) => {
          if (e.type === "token") streamText += e.text;
          else if (e.type === "reasoning") streamReasoning += e.text;
          if (scroller && scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 120) scrollDown();
        },
      );
      chatId = res.chat.id;
      await refreshChats();
      messages = await api.getMessages(res.chat.id);
    } catch (e) {
      app.toast("error", errorText(e));
      if (chatId) messages = await api.getMessages(chatId);
    } finally {
      generating = false;
      pendingUser = null;
      streamText = "";
      streamReasoning = "";
      await scrollDown();
    }
  }

  async function regenerate() {
    if (!chatId || generating) return;
    const last = [...messages].reverse().find((m) => m.role === "assistant");
    if (!last || messages[messages.length - 1].id !== last.id) return;
    await api.truncateChat(chatId, last.id);
    messages = messages.slice(0, -1);
    await send(true);
  }

  async function deleteChat(id: string) {
    await app.attempt(() => api.deleteChat(id));
    if (chatId === id) await openChat(null);
    await refreshChats();
  }

  async function saveSystemPrompt() {
    showSystem = false;
    if (currentChat) await app.attempt(() => api.updateChat({ ...currentChat, systemPrompt: systemPrompt.trim() || null }));
    await refreshChats();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      send();
    }
  }

  function attach(e: Event) {
    const files = (e.target as HTMLInputElement).files;
    if (!files) return;
    for (const f of Array.from(files)) {
      const reader = new FileReader();
      reader.onload = () => (images = [...images, reader.result as string]);
      reader.readAsDataURL(f);
    }
    (e.target as HTMLInputElement).value = "";
  }

  async function openLogs() {
    logs = await api.llmLogs();
    showLogs = true;
  }

  function statsOf(m: ChatMessage): { reasoning?: string; stats?: GenStats; model?: string } {
    return (m.stats as any) ?? {};
  }

  function statLine(s: GenStats): string {
    return t("chat.stats", { tps: num(s.tokensPerSec, 1), tokens: s.completionTokens, time: ms(s.totalMs) });
  }
</script>

<div class="chat-layout">
  <aside class="chats">
    <button class="btn primary" onclick={() => openChat(null)}><Plus size={16} />{t("chat.newChat")}</button>
    <div class="chat-list">
      {#each chats as c (c.id)}
        <div class="chat-item" class:active={c.id === chatId}>
          <button class="title ellipsis" onclick={() => openChat(c.id)}>{c.title}</button>
          <button class="btn sm icon ghost del" title={t("chat.deleteChat")} onclick={() => deleteChat(c.id)}><Trash2 size={13} /></button>
        </div>
      {:else}
        <p class="faint small" style="padding: 8px">{t("chat.noChats")}</p>
      {/each}
    </div>
  </aside>

  <section class="main">
    <header class="bar">
      <div style="width: 280px"><ModelSelect kinds={["llm"]} bind:value={modelId} disabled={generating} /></div>
      {#if app.llmLoading}
        <span class="row small muted"><LoaderCircle size={14} class="spin" />{t("chat.loading")}</span>
      {:else if loadedHere && app.llm}
        <span class="chip green" title={t("chat.contextHint", { ctx: app.llm.options.context, ngl: app.llm.options.gpuLayers })}>
          ● {t("chat.contextHint", { ctx: app.llm.options.context, ngl: app.llm.options.gpuLayers })}
        </span>
        <button class="btn sm" onclick={() => app.unloadLlm()} disabled={generating}><Power size={14} />{t("chat.unload")}</button>
      {:else if modelId}
        <button class="btn sm primary" onclick={load}><Power size={14} />{t("chat.load")}</button>
      {/if}
      <span class="spacer"></span>
      <button class="btn sm ghost" onclick={() => (showSystem = true)} title={t("chat.systemPrompt")}><Settings2 size={15} />{t("chat.systemPrompt")}</button>
      <button class="btn sm icon ghost" onclick={openLogs} title={t("chat.logs")}><Terminal size={15} /></button>
    </header>

    <div class="gate"><EngineGate kind="llama" /></div>

    {#if !app.modelsOf("llm").length}
      <div style="padding: 24px"><NoModels /></div>
    {:else}
      <div class="messages" bind:this={scroller} onclick={handleLinkClick} role="presentation">
        {#if !messages.length && !pendingUser}
          <div class="empty"><Brain size={32} color="var(--text-3)" /><p>{t("chat.empty")}</p></div>
        {/if}
        {#each messages as m (m.id)}
          {@const s = statsOf(m)}
          <div class="msg {m.role}">
            {#if m.images.length}<div class="imgs">{#each m.images as src}<img {src} alt="" />{/each}</div>{/if}
            {#if m.role === "assistant"}
              {#if s.reasoning}
                <details class="reasoning"><summary><Brain size={13} />{t("chat.thinking")}</summary><div class="md small">{@html renderMarkdown(s.reasoning)}</div></details>
              {/if}
              <div class="md">{@html renderMarkdown(m.content)}</div>
              <div class="meta row">
                {#if s.stats}<span>{statLine(s.stats)}</span>{/if}
                {#if s.model}<span>· {s.model}</span>{/if}
                <span class="spacer"></span>
                <button class="btn sm icon ghost" title={t("common.copy")} onclick={() => navigator.clipboard.writeText(m.content)}><Copy size={13} /></button>
                {#if m === messages[messages.length - 1] && !generating}
                  <button class="btn sm icon ghost" title={t("chat.regenerate")} onclick={regenerate}><RotateCcw size={13} /></button>
                {/if}
              </div>
            {:else}
              <div class="bubble">{m.content}</div>
            {/if}
          </div>
        {/each}
        {#if pendingUser}
          <div class="msg user">
            {#if pendingUser.images.length}<div class="imgs">{#each pendingUser.images as src}<img {src} alt="" />{/each}</div>{/if}
            {#if pendingUser.content}<div class="bubble">{pendingUser.content}</div>{/if}
          </div>
        {/if}
        {#if generating}
          <div class="msg assistant">
            {#if streamReasoning}
              <details class="reasoning" open={!streamText}><summary><Brain size={13} />{t("chat.thinking")}</summary><div class="md small">{@html renderMarkdown(streamReasoning)}</div></details>
            {/if}
            {#if streamText}<div class="md">{@html renderMarkdown(streamText)}</div>{:else if !streamReasoning}<div class="typing"><span></span><span></span><span></span></div>{/if}
          </div>
        {/if}
      </div>

      <div class="composer">
        {#if images.length}
          <div class="row wrap">
            {#each images as src, i}
              <div class="thumb"><img {src} alt="" /><button onclick={() => (images = images.filter((_, j) => j !== i))} aria-label={t("common.remove")}><X size={12} /></button></div>
            {/each}
          </div>
          {#if loadedHere && app.llm && !app.llm.vision}<p class="hint">{t("chat.visionOnly")}</p>{/if}
        {/if}
        <div class="input-row">
          <input type="file" accept="image/*" multiple hidden bind:this={fileInput} onchange={attach} />
          <button class="btn icon ghost" title={t("chat.attachImage")} onclick={() => fileInput?.click()} disabled={!model?.mmproj}><Paperclip size={17} /></button>
          <textarea class="input grow" rows="1" placeholder={t("chat.placeholder")} bind:value={input} onkeydown={onKey} disabled={!modelId}></textarea>
          {#if generating}
            <button class="btn icon" title={t("common.stop")} onclick={() => api.chatStop()}><Square size={16} /></button>
          {:else}
            <button class="btn icon primary" title={t("chat.send")} onclick={() => send()} disabled={!modelId || app.llmLoading || (!input.trim() && !images.length)}><Send size={16} /></button>
          {/if}
        </div>
      </div>
    {/if}
  </section>
</div>

{#if showLogs}
  <Modal title={t("chat.logs")} onclose={() => (showLogs = false)} width={900}>
    <pre class="logs">{logs.join("\n") || "—"}</pre>
  </Modal>
{/if}

{#if showSystem}
  <Modal title={t("chat.systemPrompt")} onclose={() => (showSystem = false)} width={600}>
    <textarea class="input" rows="8" bind:value={systemPrompt}></textarea>
    {#snippet footer()}
      <button class="btn" onclick={() => (showSystem = false)}>{t("common.cancel")}</button>
      <button class="btn primary" onclick={saveSystemPrompt}>{t("common.save")}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .chat-layout { display: flex; height: 100%; }
  .chats { width: 240px; flex-shrink: 0; border-right: 1px solid var(--border); padding: 14px 10px; display: flex; flex-direction: column; gap: 10px; }
  .chat-list { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 1px; }
  .chat-item { display: flex; align-items: center; border-radius: 7px; }
  .chat-item:hover, .chat-item.active { background: var(--bg-hover); }
  .chat-item.active .title { color: var(--text); font-weight: 550; }
  .chat-item .title { flex: 1; min-width: 0; text-align: left; border: 0; background: transparent; padding: 7px 10px; cursor: pointer; color: var(--text-2); }
  .chat-item .del { opacity: 0; margin-right: 4px; }
  .chat-item:hover .del { opacity: 1; }

  .main { flex: 1; min-width: 0; display: flex; flex-direction: column; height: 100%; }
  .bar { display: flex; align-items: center; gap: 10px; padding: 10px 16px; border-bottom: 1px solid var(--border); flex-wrap: wrap; }
  .gate:not(:empty) { padding: 10px 16px 0; }
  .messages { flex: 1; overflow-y: auto; padding: 20px max(16px, calc((100% - 820px) / 2)); display: flex; flex-direction: column; gap: 18px; }
  .msg { display: flex; flex-direction: column; gap: 6px; }
  .msg.user { align-items: flex-end; }
  .bubble {
    background: var(--accent-soft); border-radius: 14px 14px 4px 14px; padding: 9px 14px; max-width: 80%;
    white-space: pre-wrap; overflow-wrap: anywhere;
  }
  .imgs { display: flex; gap: 6px; flex-wrap: wrap; }
  .imgs img { max-width: 220px; max-height: 220px; border-radius: 10px; border: 1px solid var(--border); }
  .meta { font-size: 12px; color: var(--text-3); gap: 6px; }
  .reasoning { background: var(--bg-sunken); border: 1px solid var(--border); border-radius: 8px; padding: 6px 10px; color: var(--text-2); }
  .reasoning summary { cursor: pointer; display: inline-flex; gap: 6px; align-items: center; font-size: 12.5px; font-weight: 550; }
  .reasoning .md { margin-top: 6px; }
  .typing { display: flex; gap: 4px; padding: 6px 0; }
  .typing span { width: 7px; height: 7px; border-radius: 50%; background: var(--text-3); animation: blink 1.2s infinite; }
  .typing span:nth-child(2) { animation-delay: .2s; }
  .typing span:nth-child(3) { animation-delay: .4s; }
  @keyframes blink { 0%, 80%, 100% { opacity: .25; } 40% { opacity: 1; } }

  .composer { padding: 10px max(16px, calc((100% - 820px) / 2)) 16px; display: flex; flex-direction: column; gap: 8px; }
  .input-row {
    display: flex; align-items: flex-end; gap: 6px; background: var(--bg-elev); border: 1px solid var(--border);
    border-radius: 14px; padding: 6px; box-shadow: var(--shadow);
  }
  .input-row textarea { border: 0; box-shadow: none; resize: none; max-height: 200px; field-sizing: content; min-height: 34px; }
  .input-row textarea:focus { box-shadow: none; }
  .thumb { position: relative; }
  .thumb img { width: 64px; height: 64px; object-fit: cover; border-radius: 8px; border: 1px solid var(--border); }
  .thumb button {
    position: absolute; top: -6px; right: -6px; width: 20px; height: 20px; border-radius: 50%; border: 0;
    background: var(--text); color: var(--bg); display: flex; align-items: center; justify-content: center; cursor: pointer;
  }
  .logs { max-height: 60vh; overflow: auto; background: var(--bg-sunken); padding: 10px; border-radius: 8px; margin: 0; white-space: pre-wrap; font-size: 12px; }
</style>
