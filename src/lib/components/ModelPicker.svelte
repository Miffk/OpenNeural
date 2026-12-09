<script lang="ts">
  // Model chooser inside the composer: installed models of the session's kind, plus
  // models recommended for this computer that can be downloaded right away.
  import { api } from "../api";
  import { app } from "../stores.svelte";
  import { sessions, MODEL_KIND } from "../sessions.svelte";
  import { t, localized } from "../i18n/index.svelte";
  import { bytes } from "../format";
  import Icon from "./Icon.svelte";
  import Popover from "./Popover.svelte";
  import FitBadge from "./FitBadge.svelte";
  import HubModelModal from "./HubModelModal.svelte";
  import type { FitReport, LocalizedText, ModelKind, SessionKind } from "../types";

  let { kind, disabled = false }: { kind: SessionKind; disabled?: boolean } = $props();

  let open = $state(false);
  let filter = $state("");
  let hubRepo = $state<string | null>(null);
  let queued = $state<Record<string, boolean>>({});

  const compare = $derived(kind === "compare");
  const modelKind = $derived<ModelKind>(compare ? (sessions.prefs.compareKind === "llm" ? "llm" : "image") : MODEL_KIND[kind]);
  const installed = $derived(app.modelsOf(modelKind));
  const shown = $derived(
    filter.trim() ? installed.filter((m) => m.name.toLowerCase().includes(filter.trim().toLowerCase())) : installed,
  );
  const selected = $derived(compare ? sessions.compareModels() : [sessions.modelFor(kind)].filter(Boolean) as string[]);
  const label = $derived.by(() => {
    if (compare) return selected.length ? t("picker.selected", { n: selected.length }) : t("picker.pickTwo");
    const m = app.models.find((x) => x.id === selected[0]);
    return m ? m.name : t("common.selectModel");
  });

  type Suggestion = { id: string; name: string; size: number; desc: LocalizedText; fit: FitReport; get: () => void };
  const suggestions = $derived.by<Suggestion[]>(() => {
    const c = app.catalog;
    if (!c) return [];
    let list: Suggestion[] = [];
    if (modelKind === "llm") {
      list = c.llm.filter((e) => !e.installed).map((e) => ({
        id: e.item.id, name: e.item.name, size: e.item.q4Size, desc: e.item.desc, fit: e.fit, get: () => (hubRepo = e.item.repo),
        rec: e.recommended,
      })).sort((a, b) => Number(b.rec) - Number(a.rec));
    } else if (modelKind === "speech") {
      list = c.speech.filter((e) => !e.installed).sort((a, b) => Number(b.recommended) - Number(a.recommended)).map((e) => ({
        id: e.item.id, name: e.item.name, size: e.item.size, desc: e.item.desc, fit: e.fit,
        get: () => download(e.item.id, () => api.downloadSpeech(e.item.id)),
      }));
    } else {
      const bundles = modelKind === "video" ? c.video : c.image;
      list = bundles.filter((e) => !e.installed).sort((a, b) => Number(b.recommended) - Number(a.recommended)).map((e) => ({
        id: e.item.id, name: e.item.name, size: e.item.files.reduce((s, f) => s + f.size, 0), desc: e.item.desc, fit: e.fit,
        get: () => download(e.item.id, () => api.downloadBundle(e.item.id)),
      }));
    }
    return list.filter((s) => s.fit.fit !== "tooLarge").slice(0, installed.length ? 3 : 5);
  });

  async function download(id: string, fn: () => Promise<string>) {
    if (await app.attempt(fn)) {
      queued[id] = true;
      app.toast("info", t("discover.queued"));
    }
  }

  function pick(id: string, close: () => void) {
    if (compare) {
      sessions.toggleCompareModel(id);
    } else {
      sessions.setModel(kind, id);
      close();
    }
  }

  function setCompareKind(k: "llm" | "image") {
    sessions.prefs.compareKind = k;
    sessions.savePrefs();
  }
</script>

<Popover bind:open placement="up" align="end" width={360}>
  {#snippet trigger(toggle, isOpen)}
    <button class="trigger" class:open={isOpen} onclick={toggle} {disabled} title={label}>
      <span class="ellipsis">{label}</span>
      <Icon name="chevron-down" size={14} />
    </button>
  {/snippet}
  {#snippet children(close)}
    {#if compare}
      <div class="seg">
        <button class:active={sessions.prefs.compareKind === "llm"} onclick={() => setCompareKind("llm")}><Icon name="chat" size={15} />{t("compare.mode.llm")}</button>
        <button class:active={sessions.prefs.compareKind === "image"} onclick={() => setCompareKind("image")}><Icon name="image" size={15} />{t("compare.mode.image")}</button>
      </div>
      <p class="menu-label">{t("compare.atLeastTwo")}</p>
    {/if}
    {#if installed.length > 6}
      <div class="filter"><Icon name="search" size={14} /><input placeholder={t("library.filter")} bind:value={filter} /></div>
    {/if}
    {#if installed.length}
      {#if !compare}<p class="menu-label">{t("picker.installed")}</p>{/if}
      {#each shown as m (m.id)}
        <button class="menu-item model" class:on={selected.includes(m.id)} onclick={() => pick(m.id, close)}>
          <span class="check">{#if selected.includes(m.id)}<Icon name="check" size={15} />{/if}</span>
          <span class="grow col" style="gap: 0">
            <span class="ellipsis name">{m.name}</span>
            <span class="faint small ellipsis">
              {[m.quant, bytes(m.size)].filter(Boolean).join(" · ")}{#if app.llm?.modelId === m.id} · <span class="loaded">{t("picker.loaded")}</span>{/if}
            </span>
          </span>
        </button>
      {/each}
    {:else}
      <div class="none"><Icon name="models" size={22} /><span>{t("picker.noneInstalled")}</span></div>
    {/if}

    {#if suggestions.length}
      <p class="menu-label">{t("picker.recommended")}</p>
      {#each suggestions as s (s.id)}
        <div class="menu-item suggest" title={localized(s.desc)}>
          <span class="check"><Icon name="sparkle" size={15} /></span>
          <span class="grow col" style="gap: 3px; min-width: 0">
            <span class="row" style="gap: 6px"><span class="ellipsis name">{s.name}</span><span class="faint small nowrap">{bytes(s.size)}</span></span>
            <FitBadge fit={s.fit} />
          </span>
          <button class="btn sm icon" disabled={queued[s.id]} title={queued[s.id] ? t("picker.queued") : t("common.download")}
            onclick={() => { s.get(); if (modelKind === "llm") close(); }}>
            <Icon name={queued[s.id] ? "check" : "download"} size={15} />
          </button>
        </div>
      {/each}
    {/if}
    <div class="menu-sep"></div>
    <button class="menu-item" onclick={() => { close(); app.openModels("catalog", modelKind === "component" ? "llm" : modelKind); }}>
      <span class="check"><Icon name="models" size={15} /></span>{t("picker.allModels")}
    </button>
  {/snippet}
</Popover>

{#if hubRepo}<HubModelModal repo={hubRepo} onclose={() => (hubRepo = null)} />{/if}

<style>
  .trigger {
    display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 10px; border-radius: 9px; border: 0;
    background: transparent; color: var(--text-2); cursor: pointer; max-width: 240px; font-weight: 500;
  }
  .trigger:hover:not(:disabled), .trigger.open { background: var(--bg-hover); color: var(--text); }
  .trigger:disabled { opacity: .5; cursor: default; }
  .model .name, .suggest .name { font-weight: 500; }
  .model.on .name { color: var(--accent); }
  .check { width: 18px; flex-shrink: 0; display: inline-flex; justify-content: center; color: var(--accent); }
  .loaded { color: var(--green); }
  .suggest { cursor: default; }
  .nowrap { white-space: nowrap; flex-shrink: 0; }
  .suggest:hover { background: transparent; }
  .none { display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 14px; color: var(--text-3); text-align: center; font-size: 13px; }
  .filter { display: flex; align-items: center; gap: 6px; padding: 4px 10px 8px; color: var(--text-3); border-bottom: 1px solid var(--border); margin-bottom: 4px; }
  .filter input { border: 0; outline: none; background: transparent; flex: 1; min-width: 0; }
  .seg { display: flex; gap: 4px; padding: 4px; background: var(--bg-sunken); border-radius: 10px; margin: 2px 2px 6px; }
  .seg button { flex: 1; display: inline-flex; align-items: center; justify-content: center; gap: 6px; border: 0; background: transparent; border-radius: 7px; padding: 6px; cursor: pointer; color: var(--text-2); font-weight: 500; }
  .seg button.active { background: var(--bg-elev); color: var(--text); box-shadow: var(--shadow); }
</style>
