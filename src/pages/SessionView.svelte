<script lang="ts">
  // One session: the Create screen while it is empty, then its thread with the
  // composer docked at the bottom. The same layout serves every mode.
  import { tick } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { app } from "../lib/stores.svelte";
  import { sessions, lanesFromResults } from "../lib/sessions.svelte";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";
  import { fileName, ms, num } from "../lib/format";
  import { renderMarkdown, handleLinkClick } from "../lib/markdown";
  import Icon, { type IconName } from "../lib/components/Icon.svelte";
  import Composer from "../lib/components/Composer.svelte";
  import GenerationCanvas from "../lib/components/GenerationCanvas.svelte";
  import MediaResult from "../lib/components/MediaResult.svelte";
  import TranscriptView from "../lib/components/TranscriptView.svelte";
  import CompareLanes from "../lib/components/CompareLanes.svelte";
  import SessionMenu from "../lib/components/SessionMenu.svelte";
  import type { ChatMessage, GenStats, SessionKind } from "../lib/types";

  const MODES: { kind: SessionKind; icon: IconName; key: MessageKey }[] = [
    { kind: "chat", icon: "chat", key: "nav.chat" },
    { kind: "image", icon: "image", key: "nav.images" },
    { kind: "video", icon: "video", key: "nav.video" },
    { kind: "speech", icon: "speech", key: "nav.speech" },
    { kind: "compare", icon: "compare", key: "nav.compare" },
  ];

  let scroller: HTMLDivElement | undefined = $state();
  let turnsEl: HTMLDivElement | undefined = $state();
  let stick = true;

  const chat = $derived(sessions.current);
  const kind = $derived(sessions.kind);
  const messages = $derived(sessions.thread);
  const run = $derived(sessions.runs[sessions.currentId]);
  const empty = $derived(!messages.length && !run);
  /** Results that arrived during this visit get the "develop" reveal animation. */
  let openedAt = $state(Date.now());
  $effect(() => {
    sessions.currentId;
    openedAt = Date.now();
    stick = true;
  });

  // Keep the view pinned to the newest content while the user has not scrolled up.
  $effect(() => {
    messages.length;
    run?.text;
    run?.reasoning;
    run?.percent;
    if (stick) tick().then(toBottom);
  });

  function toBottom() {
    scroller?.scrollTo({ top: scroller.scrollHeight });
  }

  // Images and code blocks grow the thread after it renders: follow them while pinned.
  $effect(() => {
    if (!turnsEl) return;
    const ro = new ResizeObserver(() => stick && toBottom());
    ro.observe(turnsEl);
    return () => ro.disconnect();
  });

  function onScroll() {
    if (!scroller) return;
    stick = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 140;
  }

  const userFile = (m: ChatMessage) => m.files[0] ?? null;
  const statLine = (s: GenStats) => t("chat.stats", { tps: num(s.tokensPerSec, 1), tokens: s.completionTokens, time: ms(s.totalMs) });
  const isLastAssistant = (m: ChatMessage) => m.role === "assistant" && messages[messages.length - 1]?.id === m.id;
  const sourceOf = (i: number) => {
    for (let j = i - 1; j >= 0; j--) if (messages[j].role === "user") return userFile(messages[j]);
    return null;
  };

  function stageText(): string {
    const p = run?.progress;
    if (!p) return "";
    const stage = t(`gen.stage.${p.stage}` as MessageKey);
    return p.total ? `${stage} · ${p.step}/${p.total}${p.speed ? ` · ${p.speed}` : ""}` : stage;
  }

  const greeting = $derived.by(() => {
    const h = new Date().getHours();
    return t(h < 5 ? "create.greetingNight" : h < 12 ? "create.greetingMorning" : h < 18 ? "create.greetingDay" : "create.greetingEvening");
  });
</script>

<div class="session">
  {#if chat}
    <header class="top">
      <Icon name={MODES.find((m) => m.kind === chat.kind)?.icon ?? "chat"} size={16} class="faint" />
      <span class="title ellipsis">{chat.title}</span>
      <SessionMenu session={chat} />
    </header>
  {/if}

  {#if empty}
    <div class="hero">
      <div class="hero-inner">
        <p class="greet">{greeting}</p>
        <h1>{t("create.title")}</h1>
        <div class="modes" role="tablist">
          {#each MODES as m}
            <button class="mode" class:active={kind === m.kind} role="tab" aria-selected={kind === m.kind} onclick={() => sessions.setKind(m.kind)}>
              <Icon name={m.icon} size={17} />{t(m.key)}
            </button>
          {/each}
        </div>
        <Composer autofocus />
        <p class="mode-hint">{t(`create.hint.${kind}` as MessageKey)}</p>
      </div>
    </div>
  {:else}
    <div class="thread" bind:this={scroller} onscroll={onScroll} onclick={handleLinkClick} role="presentation" class:wide={kind === "compare"}>
      <div class="turns" bind:this={turnsEl}>
        {#each messages as m, i (m.id)}
          {#if m.role === "user"}
            <div class="turn user">
              {#if m.images.length}<div class="imgs">{#each m.images as src}<img {src} alt="" />{/each}</div>{/if}
              {#if m.files.length && (kind === "image" || kind === "video")}
                <div class="start-imgs">{#each m.files as f}<img class="start-img" src={convertFileSrc(f)} alt="" />{/each}</div>
              {/if}
              {#if kind === "speech"}
                <div class="file-chip"><Icon name="file-audio" size={16} /><span class="ellipsis">{m.content}</span></div>
              {:else if m.content}
                <div class="bubble">{m.content}</div>
              {/if}
            </div>
          {:else}
            {@const s = m.stats ?? {}}
            <div class="turn assistant">
              {#if s.error && s.cancelled}
                <p class="stopped"><Icon name="stop" size={13} />{t("session.stopped")}</p>
              {:else if s.error}
                <div class="error-card">
                  <Icon name="error" size={16} /><span class="grow">{s.error}</span>
                  {#if kind === "chat" && isLastAssistant(m) && !run}
                    <button class="btn sm" onclick={() => sessions.regenerate(m.chatId)}><Icon name="refresh" size={14} />{t("session.retry")}</button>
                  {/if}
                </div>
              {:else if kind === "image" || kind === "video"}
                <MediaResult message={m} fresh={Date.parse(m.createdAt) > openedAt - 2000} />
              {:else if kind === "speech"}
                <TranscriptView message={m} source={sourceOf(i)} />
              {:else if kind === "compare"}
                <CompareLanes lanes={lanesFromResults(s.results ?? [])} mode={s.mode ?? "llm"} />
              {:else}
                {#if s.reasoning}
                  <details class="reasoning"><summary><Icon name="thinking" size={14} />{t("chat.thinking")}</summary><div class="md small">{@html renderMarkdown(s.reasoning)}</div></details>
                {/if}
                <div class="md">{@html renderMarkdown(m.content)}</div>
                <div class="meta">
                  {#if s.stats}<span>{statLine(s.stats)}</span>{/if}
                  {#if s.model}<span>· {s.model}</span>{/if}
                  <span class="spacer"></span>
                  <button class="btn sm icon ghost" title={t("common.copy")} onclick={() => navigator.clipboard.writeText(m.content)}><Icon name="copy" size={14} /></button>
                  {#if isLastAssistant(m) && !run}
                    <button class="btn sm icon ghost" title={t("chat.regenerate")} onclick={() => sessions.regenerate(m.chatId)}><Icon name="refresh" size={14} /></button>
                  {/if}
                </div>
              {/if}
            </div>
          {/if}
        {/each}

        {#if run}
          {#if run.user.content || run.user.images.length || run.user.files.length}
            <div class="turn user">
              {#if run.user.images.length}<div class="imgs">{#each run.user.images as src}<img {src} alt="" />{/each}</div>{/if}
              {#if run.user.files.length && (run.kind === "image" || run.kind === "video")}
                <div class="start-imgs">{#each run.user.files as f}<img class="start-img" src={convertFileSrc(f)} alt="" />{/each}</div>
              {/if}
              {#if run.kind === "speech"}
                <div class="file-chip"><Icon name="file-audio" size={16} /><span class="ellipsis">{fileName(run.user.files[0] ?? run.user.content)}</span></div>
              {:else if run.user.content}
                <div class="bubble">{run.user.content}</div>
              {/if}
            </div>
          {/if}
          <div class="turn assistant">
            {#if run.kind === "image" || run.kind === "video"}
              <GenerationCanvas width={run.width} height={run.height} percent={run.percent} preview={run.preview}
                label={t(run.kind === "video" ? "media.creatingVideo" : "media.creatingImage")} detail={stageText()} />
            {:else if run.kind === "speech"}
              <div class="listening">
                <div class="bars">{#each Array(5) as _, i}<span style:animation-delay="{i * 0.12}s"></span>{/each}</div>
                <div class="grow col" style="gap: 6px">
                  <span class="shimmer-text">{t("speech.running")}</span>
                  <div class="track"><div class="fill" style:width="{run.percent}%"></div></div>
                </div>
                <span class="pct">{run.percent} %</span>
              </div>
            {:else if run.kind === "compare"}
              <CompareLanes lanes={run.lanes} mode={run.compareKind} width={run.width} height={run.height} />
            {:else}
              {#if run.loadingModel}
                <p class="loading-model"><Icon name="loader" size={15} />{t("chat.loading")}</p>
              {/if}
              {#if run.reasoning}
                <details class="reasoning" open={!run.text}><summary><Icon name="thinking" size={14} />{t("chat.thinking")}</summary><div class="md small">{@html renderMarkdown(run.reasoning)}</div></details>
              {/if}
              {#if run.text}
                <div class="md">{@html renderMarkdown(run.text)}</div>
              {:else if !run.reasoning && !run.loadingModel}
                <div class="typing"><span></span><span></span><span></span></div>
              {/if}
            {/if}
          </div>
        {/if}
      </div>
    </div>
    <div class="dock" class:wide={kind === "compare"}><Composer /></div>
  {/if}
</div>

<style>
  .session { height: 100%; display: flex; flex-direction: column; position: relative; }
  .top { display: flex; align-items: center; gap: 8px; padding: 10px 16px 10px 20px; min-height: 52px; }
  .top :global(.faint) { color: var(--text-3); }
  .title { font-weight: 600; flex: 1; min-width: 0; }

  .hero { flex: 1; display: flex; align-items: center; justify-content: center; padding: 24px; overflow-y: auto; }
  .hero-inner { width: min(760px, 100%); display: flex; flex-direction: column; align-items: center; gap: 18px; margin-top: -6vh; }
  .greet { color: var(--text-3); font-size: 15px; }
  h1 { font-size: 30px; font-weight: 650; letter-spacing: -.01em; margin-top: -10px; text-align: center; }
  .modes { display: flex; gap: 6px; flex-wrap: wrap; justify-content: center; }
  .mode {
    display: inline-flex; align-items: center; gap: 7px; height: 36px; padding: 0 14px; border-radius: 999px; border: 1px solid var(--border);
    background: var(--bg-elev); color: var(--text-2); cursor: pointer; font-weight: 500; transition: all .15s;
  }
  .mode:hover { color: var(--text); border-color: var(--border-strong); }
  .mode.active { background: var(--text); color: var(--bg); border-color: var(--text); }
  .mode-hint { color: var(--text-3); font-size: 13px; text-align: center; max-width: 560px; }

  .thread { flex: 1; overflow-y: auto; padding: 8px 24px 24px; }
  .turns { max-width: 800px; margin: 0 auto; display: flex; flex-direction: column; gap: 22px; }
  .thread.wide .turns, .dock.wide { max-width: 1200px; }
  .dock { padding: 0 24px 18px; max-width: 848px; width: 100%; margin: 0 auto; }

  .turn { display: flex; flex-direction: column; gap: 6px; min-width: 0; }
  .turn.user { align-items: flex-end; }
  .bubble {
    background: var(--bg-hover); border-radius: 20px 20px 6px 20px; padding: 10px 16px; max-width: 80%;
    white-space: pre-wrap; overflow-wrap: anywhere;
  }
  .imgs { display: flex; gap: 6px; flex-wrap: wrap; justify-content: flex-end; }
  .imgs img { max-width: 220px; max-height: 220px; border-radius: 14px; border: 1px solid var(--border); }
  .start-img { width: 88px; height: 88px; object-fit: cover; border-radius: 14px; border: 1px solid var(--border); }
  .start-imgs { display: flex; gap: 6px; flex-wrap: wrap; justify-content: flex-end; }
  .file-chip { display: inline-flex; align-items: center; gap: 8px; padding: 9px 14px; border-radius: 14px; background: var(--bg-hover); max-width: 80%; }
  .meta { display: flex; align-items: center; font-size: 12px; color: var(--text-3); gap: 6px; }
  .reasoning { background: var(--bg-sunken); border: 1px solid var(--border); border-radius: 12px; padding: 8px 12px; color: var(--text-2); }
  .reasoning summary { cursor: pointer; display: inline-flex; gap: 6px; align-items: center; font-size: 12.5px; font-weight: 550; }
  .reasoning .md { margin-top: 6px; }
  .stopped { display: inline-flex; align-items: center; gap: 6px; color: var(--text-3); font-size: 13px; }
  .error-card { display: flex; gap: 8px; align-items: flex-start; padding: 10px 14px; border-radius: 14px; background: var(--red-soft); color: var(--red); white-space: pre-wrap; overflow-wrap: anywhere; font-size: 13px; }
  .error-card > :global(.icon) { flex-shrink: 0; margin-top: 2px; }
  .error-card .btn { flex-shrink: 0; margin: -3px -6px -3px 0; }
  .loading-model { display: inline-flex; align-items: center; gap: 8px; color: var(--text-2); font-size: 13.5px; }
  .typing { display: flex; gap: 4px; padding: 6px 0; }
  .typing span { width: 7px; height: 7px; border-radius: 50%; background: var(--text-3); animation: blink 1.2s infinite; }
  .typing span:nth-child(2) { animation-delay: .2s; }
  .typing span:nth-child(3) { animation-delay: .4s; }
  @keyframes blink { 0%, 80%, 100% { opacity: .25; } 40% { opacity: 1; } }

  .listening { display: flex; align-items: center; gap: 14px; padding: 14px 16px; border-radius: 16px; border: 1px solid var(--border); background: var(--bg-elev); max-width: 520px; }
  .bars { display: flex; align-items: center; gap: 3px; height: 26px; }
  .bars span { width: 4px; height: 100%; border-radius: 2px; background: var(--accent); animation: wave 1s ease-in-out infinite; }
  @keyframes wave { 0%, 100% { transform: scaleY(.25); } 50% { transform: scaleY(1); } }
  .track { height: 4px; border-radius: 2px; background: var(--bg-sunken); overflow: hidden; }
  .fill { height: 100%; background: var(--accent); transition: width .3s; }
  .pct { font-variant-numeric: tabular-nums; font-weight: 600; font-size: 13px; }
  .shimmer-text {
    font-weight: 600; font-size: 13.5px; width: fit-content;
    background: linear-gradient(90deg, var(--text-3) 35%, var(--text) 50%, var(--text-3) 65%); background-size: 250% 100%;
    background-clip: text; -webkit-background-clip: text; color: transparent; animation: shimmer 2.4s linear infinite;
  }
  @keyframes shimmer { from { background-position: 100% 0; } to { background-position: -150% 0; } }
  @media (prefers-reduced-motion: reduce) { .bars span, .shimmer-text { animation: none; } .shimmer-text { color: var(--text-2); } }
</style>
