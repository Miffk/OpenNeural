<script lang="ts">
  // Ctrl+K: find a session by its title or by anything said in it.
  import { api } from "../api";
  import { app } from "../stores.svelte";
  import { sessions } from "../sessions.svelte";
  import { t } from "../i18n/index.svelte";
  import { date } from "../format";
  import Icon, { type IconName } from "./Icon.svelte";
  import type { SearchHit, SessionKind } from "../types";

  const KIND_ICON: Record<SessionKind, IconName> = { chat: "chat", image: "image", video: "video", speech: "speech", compare: "compare" };

  let query = $state("");
  let hits = $state<SearchHit[]>([]);
  let index = $state(0);
  let input: HTMLInputElement | undefined = $state();
  let timer: ReturnType<typeof setTimeout> | undefined;

  const results = $derived<SearchHit[]>(query.trim() ? hits : sessions.list.slice(0, 12).map((chat) => ({ chat, snippet: null })));

  $effect(() => {
    input?.focus();
  });

  $effect(() => {
    const q = query.trim();
    clearTimeout(timer);
    index = 0;
    if (!q) return;
    timer = setTimeout(async () => {
      hits = await api.searchChats(q).catch(() => []);
    }, 150);
  });

  function close() {
    app.searchOpen = false;
  }

  function choose(hit: SearchHit | undefined) {
    if (!hit) return;
    close();
    sessions.open(hit.chat.id);
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") close();
    else if (e.key === "ArrowDown") { e.preventDefault(); index = Math.min(index + 1, results.length - 1); }
    else if (e.key === "ArrowUp") { e.preventDefault(); index = Math.max(index - 1, 0); }
    else if (e.key === "Enter") { e.preventDefault(); choose(results[index]); }
  }

  /** Split a snippet so the matched words can be highlighted. */
  function parts(text: string): { s: string; hit: boolean }[] {
    const q = query.trim();
    if (!q) return [{ s: text, hit: false }];
    const re = new RegExp(`(${q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")})`, "ig");
    return text.split(re).filter(Boolean).map((s) => ({ s, hit: s.toLowerCase() === q.toLowerCase() }));
  }
</script>

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="search" role="dialog" aria-modal="true" aria-label={t("common.search")}>
    <div class="sfield">
      <Icon name="search" size={18} />
      <input bind:this={input} bind:value={query} placeholder={t("search.placeholder")} onkeydown={onKey} />
      <kbd>Esc</kbd>
    </div>
    <div class="list">
      {#if !query.trim() && results.length}<p class="menu-label">{t("sidebar.recent")}</p>{/if}
      {#each results as hit, i (hit.chat.id)}
        <button class="hit" class:sel={i === index} onmouseenter={() => (index = i)} onclick={() => choose(hit)}>
          <Icon name={KIND_ICON[hit.chat.kind] ?? "chat"} size={16} />
          <span class="grow col" style="gap: 1px; min-width: 0">
            <span class="ellipsis title">{#each parts(hit.chat.title) as p}{#if p.hit}<mark>{p.s}</mark>{:else}{p.s}{/if}{/each}</span>
            {#if hit.snippet}<span class="ellipsis snippet">{#each parts(hit.snippet) as p}{#if p.hit}<mark>{p.s}</mark>{:else}{p.s}{/if}{/each}</span>{/if}
          </span>
          <span class="when">{date(hit.chat.updatedAt)}</span>
        </button>
      {:else}
        <p class="none">{query.trim() ? t("search.nothing") : t("search.empty")}</p>
      {/each}
    </div>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 55; background: rgb(0 0 0 / 35%); display: flex; justify-content: center; padding: 12vh 16px 16px; animation: fade .1s; }
  .search { width: min(620px, 100%); max-height: 70vh; background: var(--bg-elev); border: 1px solid var(--border); border-radius: 18px; box-shadow: var(--shadow-lg); display: flex; flex-direction: column; overflow: hidden; align-self: flex-start; }
  .sfield { display: flex; align-items: center; gap: 10px; padding: 14px 16px; border-bottom: 1px solid var(--border); color: var(--text-3); }
  .sfield input { flex: 1; border: 0; outline: none; background: transparent; font-size: 16px; color: var(--text); }
  kbd { font-family: var(--font); font-size: 11px; border: 1px solid var(--border); border-radius: 5px; padding: 1px 6px; }
  .list { overflow-y: auto; padding: 6px; }
  .hit { display: flex; align-items: center; gap: 12px; width: 100%; padding: 9px 10px; border: 0; border-radius: 10px; background: transparent; text-align: left; cursor: pointer; color: var(--text-2); }
  .hit.sel { background: var(--bg-hover); color: var(--text); }
  .title { color: var(--text); font-weight: 500; }
  .snippet { font-size: 12.5px; color: var(--text-3); }
  .when { font-size: 12px; color: var(--text-3); flex-shrink: 0; }
  mark { background: var(--accent-soft); color: var(--accent); border-radius: 3px; padding: 0 1px; }
  .none { padding: 24px; text-align: center; color: var(--text-3); }
  @keyframes fade { from { opacity: 0; } }
</style>
