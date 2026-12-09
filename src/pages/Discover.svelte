<script lang="ts">
  import { api } from "../lib/api";
  import { app } from "../lib/stores.svelte";
  import { t, localized, type MessageKey } from "../lib/i18n/index.svelte";
  import { bytes, compact, errorText, num, date } from "../lib/format";
  import FitBadge from "../lib/components/FitBadge.svelte";
  import HubModelModal from "../lib/components/HubModelModal.svelte";
  import { Search, Download, Check, Sparkles, Heart, Lock, LoaderCircle } from "@lucide/svelte";
  import type { CatalogView, HubModel, SearchTask } from "../lib/types";

  type Tab = "llm" | "image" | "video" | "speech";
  let source = $state<"catalog" | "hub">("catalog");
  let tab = $state<Tab>("llm");
  let catalog = $state<CatalogView | null>(null);
  let catalogError = $state<string | null>(null);
  let query = $state("");
  let sort = $state("downloads");
  let results = $state<HubModel[]>([]);
  let searching = $state(false);
  let searchError = $state<string | null>(null);
  let openRepo = $state<string | null>(null);
  let pending = $state<Record<string, boolean>>({});

  // Loads the catalog, and refreshes its "installed" marks when the library changes.
  $effect(() => {
    app.models.length;
    api.catalog().then((c) => (catalog = c)).catch((e) => (catalogError = errorText(e)));
  });

  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    if (source !== "hub") return;
    const q = query, s = sort, task = tab as SearchTask;
    clearTimeout(timer);
    timer = setTimeout(() => search(q, task, s), 350);
  });

  async function search(q: string, task: SearchTask, s: string) {
    searching = true;
    searchError = null;
    try {
      results = await api.hubSearch(q, task, s, 50);
    } catch (e) {
      searchError = errorText(e);
      results = [];
    } finally {
      searching = false;
    }
  }

  async function getBundle(id: string) {
    pending[id] = true;
    if (await app.attempt(() => api.downloadBundle(id))) app.toast("info", t("discover.queued"));
    pending[id] = false;
  }
  async function getSpeech(id: string) {
    pending[id] = true;
    if (await app.attempt(() => api.downloadSpeech(id))) app.toast("info", t("discover.queued"));
    pending[id] = false;
  }

  const tabs: Tab[] = ["llm", "image", "video", "speech"];
  const usePage = { llm: "chat", image: "images", video: "video", speech: "speech" } as const;
</script>

<div class="page">
  <div class="page-head">
    <div class="grow"><h1>{t("discover.title")}</h1></div>
    <div class="tabs">
      <button class:active={source === "catalog"} onclick={() => (source = "catalog")}><Sparkles size={14} />{t("discover.catalog")}</button>
      <button class:active={source === "hub"} onclick={() => (source = "hub")}><Search size={14} />{t("discover.search")}</button>
    </div>
  </div>

  <div class="row wrap">
    <div class="tabs">
      {#each tabs as k}<button class:active={tab === k} onclick={() => (tab = k)}>{t(`discover.tab.${k}` as MessageKey)}</button>{/each}
    </div>
    {#if source === "hub"}
      <div class="search grow">
        <Search size={15} />
        <input class="input" placeholder={t("discover.searchPlaceholder")} bind:value={query} />
      </div>
      <select class="input" style="width: 200px" bind:value={sort}>
        {#each ["downloads", "likes", "trending", "updated"] as s}<option value={s}>{t(`discover.sort.${s}` as MessageKey)}</option>{/each}
      </select>
    {/if}
  </div>

  {#if source === "catalog"}
    {#if catalogError}
      <div class="alert error">{catalogError}</div>
    {:else if !catalog}
      <div class="empty"><LoaderCircle class="spin" size={24} /></div>
    {:else if tab === "llm"}
      <div class="cards">
        {#each catalog.llm as e (e.item.id)}
          <div class="card col item" class:rec={e.recommended}>
            <div class="row">
              <h3 class="grow">{e.item.name}</h3>
              {#if e.recommended}<span class="chip accent"><Sparkles size={11} />{t("common.recommended")}</span>{/if}
            </div>
            <div class="row wrap">
              <span class="chip">{t("discover.params", { n: num(e.item.params, 1) })}</span>
              <span class="chip">{t("discover.context", { n: compact(e.item.context) })}</span>
              <span class="chip">Q4 · {bytes(e.item.q4Size)}</span>
              {#each e.item.tags as tag}<span class="chip">{tag}</span>{/each}
            </div>
            <p class="small muted">{localized(e.item.desc)}</p>
            <div class="spacer"></div>
            <div class="foot">
              <FitBadge fit={e.fit} />
              <span class="spacer"></span>
              {#if e.installed}
                <button class="btn sm" onclick={() => app.go("chat")}><Check size={14} />{t("common.installed")}</button>
              {/if}
              <button class="btn sm {e.installed ? '' : 'primary'}" onclick={() => (openRepo = e.item.repo)} title={t("discover.variants")}>
                <Download size={14} />{#if !e.installed}{t("common.download")}{/if}
              </button>
            </div>
          </div>
        {/each}
      </div>
    {:else if tab === "speech"}
      <div class="cards">
        {#each catalog.speech as e (e.item.id)}
          <div class="card col item" class:rec={e.recommended}>
            <div class="row">
              <h3 class="grow">{e.item.name}</h3>
              {#if e.recommended}<span class="chip accent"><Sparkles size={11} />{t("common.recommended")}</span>{/if}
            </div>
            <div class="row wrap"><span class="chip">{bytes(e.item.size)}</span></div>
            <p class="small muted">{localized(e.item.desc)}</p>
            <div class="spacer"></div>
            <div class="foot">
              <FitBadge fit={e.fit} />
              <span class="spacer"></span>
              {#if e.installed}
                <button class="btn sm" onclick={() => app.go("speech")}><Check size={14} />{t("common.installed")}</button>
              {:else}
                <button class="btn sm primary" disabled={pending[e.item.id]} onclick={() => getSpeech(e.item.id)}><Download size={14} />{t("common.download")}</button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {:else}
      {@const list = tab === "image" ? catalog.image : catalog.video}
      {#if tab === "video"}<div class="alert info">{t("gen.videoHint")}</div>{/if}
      <div class="cards">
        {#each list as e (e.item.id)}
          {@const total = e.item.files.reduce((s, f) => s + f.size, 0)}
          <div class="card col item" class:rec={e.recommended}>
            <div class="row">
              <h3 class="grow">{e.item.name}</h3>
              {#if e.recommended}<span class="chip accent"><Sparkles size={11} />{t("common.recommended")}</span>{/if}
            </div>
            <div class="row wrap">
              <span class="chip">{bytes(total)}</span>
              <span class="chip" title={e.item.files.map((f) => f.path).join("\n")}>{t("discover.bundleFiles", { n: e.item.files.length })}</span>
              {#each e.item.tags as tag}<span class="chip">{tag}</span>{/each}
            </div>
            <p class="small muted">{localized(e.item.desc)}</p>
            <div class="spacer"></div>
            <div class="foot">
              <FitBadge fit={e.fit} />
              <span class="spacer"></span>
              {#if e.installed}
                <button class="btn sm" onclick={() => app.go(usePage[tab])}><Check size={14} />{t("common.installed")}</button>
              {:else}
                <button class="btn sm primary" disabled={pending[e.item.id]} onclick={() => getBundle(e.item.id)}><Download size={14} />{t("common.download")}</button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  {:else}
    {#if tab !== "llm"}<p class="hint">{t("discover.hfHint")}</p>{/if}
    {#if searchError}
      <div class="alert error">{searchError}</div>
    {:else if searching && !results.length}
      <div class="empty"><LoaderCircle class="spin" size={24} /></div>
    {:else if !results.length}
      <div class="empty">{t("discover.noResults")}</div>
    {:else}
      <div class="card list" class:dim={searching}>
        {#each results as m (m.id)}
          <button class="result" onclick={() => (openRepo = m.id)}>
            <div class="grow col" style="gap: 2px; min-width: 0">
              <div class="row"><span class="ellipsis name">{m.id}</span>{#if m.gated}<Lock size={13} />{/if}</div>
              <div class="row wrap small faint">
                {#if m.pipelineTag}<span class="chip">{m.pipelineTag}</span>{/if}
                {#if m.lastModified}<span>{date(m.lastModified)}</span>{/if}
              </div>
            </div>
            <span class="row small muted"><Download size={13} />{compact(m.downloads)}</span>
            <span class="row small muted"><Heart size={13} />{compact(m.likes)}</span>
          </button>
        {/each}
      </div>
    {/if}
  {/if}
</div>

{#if openRepo}<HubModelModal repo={openRepo} onclose={() => (openRepo = null)} />{/if}

<style>
  .item { min-height: 200px; }
  .foot { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .item.rec { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent-soft); }
  .search { position: relative; min-width: 240px; }
  .search :global(svg) { position: absolute; left: 10px; top: 10px; color: var(--text-3); }
  .search .input { padding-left: 32px; }
  .list { padding: 4px; display: flex; flex-direction: column; }
  .list.dim { opacity: .6; }
  .result {
    display: flex; align-items: center; gap: 16px; padding: 10px 12px; border: 0; background: transparent; text-align: left;
    border-radius: 8px; cursor: pointer;
  }
  .result:hover { background: var(--bg-hover); }
  .result + .result { border-top: 1px solid var(--border); }
  .name { font-weight: 550; }
</style>
