<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { app } from "../lib/stores.svelte";
  import { t, localized } from "../lib/i18n/index.svelte";
  import { bytes, gb, num } from "../lib/format";
  import FitBadge from "../lib/components/FitBadge.svelte";
  import Meter from "../lib/components/Meter.svelte";
  import HubModelModal from "../lib/components/HubModelModal.svelte";
  import { Cpu, MemoryStick, Gpu, HardDrive, RefreshCw, Sparkles, Download, Check, MessageSquare, Image, Clapperboard, AudioLines } from "@lucide/svelte";
  import type { CatalogView, LiveUsage } from "../lib/types";

  let catalog = $state<CatalogView | null>(null);
  let live = $state<LiveUsage | null>(null);
  let rescanning = $state(false);
  let openRepo = $state<string | null>(null);

  onMount(() => {
    api.catalog().then((c) => (catalog = c)).catch(() => {});
    const poll = () => api.liveUsage().then((l) => (live = l)).catch(() => {});
    poll();
    const timer = setInterval(poll, 2000);
    return () => clearInterval(timer);
  });

  async function rescan() {
    rescanning = true;
    await app.attempt(() => app.refreshHardware());
    catalog = await api.catalog();
    rescanning = false;
  }

  const hw = $derived(app.hardware);
  const enginesReady = $derived(app.engines.filter((e) => e.executable).length);
  const picks = $derived.by(() => {
    if (!catalog) return [];
    const best = (list: any[]) => list.find((x) => x.recommended) ?? null;
    return [
      { icon: MessageSquare, label: t("nav.chat"), kind: "llm" as const, entry: best(catalog.llm) },
      { icon: Image, label: t("nav.images"), kind: "image" as const, entry: best(catalog.image) },
      { icon: Clapperboard, label: t("nav.video"), kind: "video" as const, entry: best(catalog.video) },
      { icon: AudioLines, label: t("nav.speech"), kind: "speech" as const, entry: best(catalog.speech) },
    ].filter((p) => p.entry);
  });

  async function get(kind: string, entry: any) {
    const item = entry.item;
    if (kind === "llm") openRepo = item.repo;
    else if (kind === "speech") (await app.attempt(() => api.downloadSpeech(item.id))) && app.toast("info", t("discover.queued"));
    else (await app.attempt(() => api.downloadBundle(item.id))) && app.toast("info", t("discover.queued"));
  }
</script>

<div class="page">
  <div class="hero">
    <div class="grow">
      <h1>{t("home.title")}</h1>
      <p class="sub muted">{t("home.subtitle")}</p>
    </div>
  </div>

  <div class="grid-main">
    <section class="card col">
      <div class="row">
        <h2 class="grow">{t("home.yourHardware")}</h2>
        <button class="btn sm ghost" onclick={rescan} disabled={rescanning}><RefreshCw size={14} class={rescanning ? "spin" : ""} />{t("hw.rescan")}</button>
      </div>
      {#if hw}
        <div class="hw-list">
          <div class="hw"><Cpu size={18} /><div class="grow"><div class="label">{t("hw.cpu")}</div><div>{hw.cpu.brand}</div>
            <div class="faint small">{t("hw.cores", { p: hw.cpu.physicalCores, l: hw.cpu.logicalCores })}{hw.cpu.features.length ? " · " + hw.cpu.features.join(", ") : ""}</div></div></div>
          <div class="hw"><MemoryStick size={18} /><div class="grow"><div class="label">{t("hw.ram")}</div><div>{bytes(hw.memory.total)}</div>
            <div class="faint small">{t("hw.free", { n: bytes(hw.memory.available) })} · {t("hw.bandwidth", { n: num(hw.ramBandwidthGbps) })}</div></div></div>
          {#each hw.gpus as g}
            <div class="hw"><Gpu size={18} /><div class="grow"><div class="label">{t("hw.gpu")}{g.kind === "integrated" ? ` (${t("hw.integrated")})` : ""}</div><div>{g.name}</div>
              <div class="faint small">
                {#if g.vramTotal}{t("hw.vram")}: {bytes(g.vramTotal)}{g.vramFree != null ? ` · ${t("hw.free", { n: bytes(g.vramFree) })}` : ""}{/if}
                {#if g.cudaVersion} · {t("hw.cuda", { v: g.cudaVersion.join(".") })}{/if}
                {#if g.driverVersion} · {t("hw.driver", { v: g.driverVersion })}{/if}
              </div>
              <div class="row wrap" style="margin-top: 4px">
                {#if g.supportsCuda}<span class="chip green">CUDA</span>{/if}
                {#if g.supportsVulkan}<span class="chip accent">Vulkan</span>{/if}
              </div></div></div>
          {:else}
            <div class="hw"><Gpu size={18} /><div class="grow"><div class="label">{t("hw.gpu")}</div><div class="muted">{t("hw.noGpu")}</div></div></div>
          {/each}
          {#if hw.modelsDisk}
            <div class="hw"><HardDrive size={18} /><div class="grow"><div class="label">{t("hw.disk")}</div><div>{bytes(hw.modelsDisk.available)}</div>
              <div class="faint small mono ellipsis">{hw.modelsDisk.mountPoint}</div></div></div>
          {/if}
        </div>
      {/if}
    </section>

    <div class="col side">
      <section class="card col">
        <h2>{t("home.liveUsage")}</h2>
        {#if live}
          <Meter label="CPU" value={live.cpuPercent} max={100} text="{num(live.cpuPercent)}%" />
          <Meter label="RAM" value={live.ramUsed} max={live.ramTotal} text="{gb(live.ramUsed)} / {gb(live.ramTotal)} GB" />
          {#each live.gpus as g}
            {#if g.vramUsed != null}
              <Meter label="VRAM · {g.name}" value={g.vramUsed} max={g.vramTotal} text="{gb(g.vramUsed)} / {gb(g.vramTotal)} GB" />
            {/if}
            {#if g.utilization != null}
              <Meter label="GPU" value={g.utilization} max={100} text="{g.utilization}%{g.temperature != null ? ` · ${g.temperature}°C` : ''}" />
            {/if}
          {/each}
        {/if}
      </section>
      <section class="card stats">
        <button class="stat" onclick={() => app.go("engines")}><span class="label">{t("home.engines")}</span><b>{enginesReady} / 3</b></button>
        <button class="stat" onclick={() => app.go("library")}><span class="label">{t("home.models")}</span><b>{app.models.length}</b></button>
        <button class="stat wide" onclick={() => app.go("chat")}>
          <span class="label">{t("home.loadedModel")}</span><span class="ellipsis">{app.llm?.modelName ?? t("home.nothingLoaded")}</span>
        </button>
      </section>
    </div>
  </div>

  {#if enginesReady < 3 || app.models.length === 0}
    <section class="card col">
      <h2>{t("home.quickStart")}</h2>
      <ol class="steps">
        <li class:done={enginesReady === 3}>
          <span class="num">{#if enginesReady === 3}<Check size={14} />{:else}1{/if}</span>
          <span class="grow">{t("home.step1")}</span>
          {#if enginesReady < 3}<button class="btn sm primary" onclick={() => app.go("engines")}>{t("nav.engines")}</button>{/if}
        </li>
        <li class:done={app.models.length > 0}>
          <span class="num">{#if app.models.length > 0}<Check size={14} />{:else}2{/if}</span>
          <span class="grow">{t("home.step2")}</span>
        </li>
        <li><span class="num">3</span><span class="grow">{t("home.step3")}</span></li>
      </ol>
    </section>
  {/if}

  {#if picks.length}
    <section class="col">
      <div class="row"><Sparkles size={18} color="var(--accent)" /><h2>{t("home.recommendedForYou")}</h2></div>
      <div class="cards">
        {#each picks as p}
          {@const Icon = p.icon}
          {@const e = p.entry!}
          <div class="card col pick">
            <div class="row faint small"><Icon size={14} />{p.label}</div>
            <h3>{(e.item as any).name}</h3>
            <p class="small muted desc">{localized((e.item as any).desc)}</p>
            <div class="row wrap"><FitBadge fit={e.fit} /></div>
            <div class="spacer"></div>
            {#if e.installed}
              <button class="btn" onclick={() => app.go(p.kind === "llm" ? "chat" : p.kind === "image" ? "images" : p.kind)}><Check size={16} />{t("common.installed")}</button>
            {:else}
              <button class="btn primary" onclick={() => get(p.kind, e)}><Download size={16} />{t("common.download")}</button>
            {/if}
          </div>
        {/each}
      </div>
    </section>
  {/if}
</div>

{#if openRepo}<HubModelModal repo={openRepo} onclose={() => (openRepo = null)} />{/if}

<style>
  .hero { padding: 6px 0 0; }
  .grid-main { display: grid; grid-template-columns: minmax(0, 1.5fr) minmax(280px, 1fr); gap: 16px; }
  @media (max-width: 980px) { .grid-main { grid-template-columns: 1fr; } }
  .hw-list { display: flex; flex-direction: column; gap: 14px; }
  .hw { display: flex; gap: 12px; align-items: flex-start; }
  .hw > :global(svg) { margin-top: 3px; color: var(--accent); flex-shrink: 0; }
  .side { gap: 16px; }
  .stats { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; padding: 8px; }
  .stat {
    display: flex; flex-direction: column; align-items: flex-start; gap: 2px; border: 0; background: var(--bg-sunken);
    border-radius: 8px; padding: 10px 12px; cursor: pointer; text-align: left; min-width: 0;
  }
  .stat:hover { background: var(--bg-hover); }
  .stat b { font-size: 20px; }
  .stat.wide { grid-column: span 2; }
  .steps { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  .steps li { display: flex; align-items: center; gap: 12px; }
  .num {
    width: 24px; height: 24px; border-radius: 50%; background: var(--accent-soft); color: var(--accent);
    display: inline-flex; align-items: center; justify-content: center; font-weight: 650; font-size: 12px; flex-shrink: 0;
  }
  .done .num { background: var(--green-soft); color: var(--green); }
  .done span.grow { color: var(--text-3); text-decoration: line-through; }
  .pick { min-height: 210px; }
  .desc { display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }
</style>
