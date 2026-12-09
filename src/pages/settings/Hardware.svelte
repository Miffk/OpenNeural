<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../../lib/api";
  import { app } from "../../lib/stores.svelte";
  import { t, localized } from "../../lib/i18n/index.svelte";
  import { bytes, gb, num } from "../../lib/format";
  import FitBadge from "../../lib/components/FitBadge.svelte";
  import Meter from "../../lib/components/Meter.svelte";
  import HubModelModal from "../../lib/components/HubModelModal.svelte";
  import Icon, { type IconName } from "../../lib/components/Icon.svelte";
  import { sessions } from "../../lib/sessions.svelte";
  import type { CatalogView, LiveUsage } from "../../lib/types";

  const catalog = $derived<CatalogView | null>(app.catalog);
  let live = $state<LiveUsage | null>(null);
  let rescanning = $state(false);
  let openRepo = $state<string | null>(null);

  onMount(() => {
    const poll = () => api.liveUsage().then((l) => (live = l)).catch(() => {});
    poll();
    const timer = setInterval(poll, 2000);
    return () => clearInterval(timer);
  });

  async function rescan() {
    rescanning = true;
    await app.attempt(() => app.refreshHardware());
    await app.refreshCatalog();
    rescanning = false;
  }

  const hw = $derived(app.hardware);
  const picks = $derived.by(() => {
    if (!catalog) return [];
    const best = (list: any[]) => list.find((x) => x.recommended) ?? null;
    return [
      { icon: "chat" as IconName, label: t("nav.chat"), kind: "llm" as const, session: "chat" as const, entry: best(catalog.llm) },
      { icon: "image" as IconName, label: t("nav.images"), kind: "image" as const, session: "image" as const, entry: best(catalog.image) },
      { icon: "video" as IconName, label: t("nav.video"), kind: "video" as const, session: "video" as const, entry: best(catalog.video) },
      { icon: "speech" as IconName, label: t("nav.speech"), kind: "speech" as const, session: "speech" as const, entry: best(catalog.speech) },
    ].filter((p) => p.entry);
  });

  async function get(kind: string, entry: any) {
    const item = entry.item;
    if (kind === "llm") openRepo = item.repo;
    else if (kind === "speech") (await app.attempt(() => api.downloadSpeech(item.id))) && app.toast("info", t("discover.queued"));
    else (await app.attempt(() => api.downloadBundle(item.id))) && app.toast("info", t("discover.queued"));
  }
</script>

<div class="col" style="gap: 16px">
  <div class="grid-main">
    <section class="card col">
      <div class="row">
        <h2 class="grow">{t("home.yourHardware")}</h2>
        <button class="btn sm ghost" onclick={rescan} disabled={rescanning}><Icon name="refresh" size={14} spin={rescanning} />{t("hw.rescan")}</button>
      </div>
      {#if hw}
        <div class="hw-list">
          <div class="hw"><Icon name="cpu" size={18} /><div class="grow"><div class="label">{t("hw.cpu")}</div><div>{hw.cpu.brand}</div>
            <div class="faint small">{t("hw.cores", { p: hw.cpu.physicalCores, l: hw.cpu.logicalCores })}{hw.cpu.features.length ? " · " + hw.cpu.features.join(", ") : ""}</div></div></div>
          <div class="hw"><Icon name="ram" size={18} /><div class="grow"><div class="label">{t("hw.ram")}</div><div>{bytes(hw.memory.total)}</div>
            <div class="faint small">{t("hw.free", { n: bytes(hw.memory.available) })} · {t("hw.bandwidth", { n: num(hw.ramBandwidthGbps) })}</div></div></div>
          {#each hw.gpus as g}
            <div class="hw"><Icon name="gpu" size={18} /><div class="grow"><div class="label">{t("hw.gpu")}{g.kind === "integrated" ? ` (${t("hw.integrated")})` : ""}</div><div>{g.name}</div>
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
            <div class="hw"><Icon name="gpu" size={18} /><div class="grow"><div class="label">{t("hw.gpu")}</div><div class="muted">{t("hw.noGpu")}</div></div></div>
          {/each}
          {#if hw.modelsDisk}
            <div class="hw"><Icon name="disk" size={18} /><div class="grow"><div class="label">{t("hw.disk")}</div><div>{bytes(hw.modelsDisk.available)}</div>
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
    </div>
  </div>


  {#if picks.length}
    <section class="col">
      <div class="row"><span style="color: var(--accent); display: inline-flex"><Icon name="sparkle" size={18} /></span><h2>{t("home.recommendedForYou")}</h2></div>
      <div class="cards">
        {#each picks as p}
          {@const e = p.entry!}
          <div class="card col pick">
            <div class="row faint small"><Icon name={p.icon} size={14} />{p.label}</div>
            <h3>{(e.item as any).name}</h3>
            <p class="small muted desc">{localized((e.item as any).desc)}</p>
            <div class="row wrap"><FitBadge fit={e.fit} /></div>
            <div class="spacer"></div>
            {#if e.installed}
              <button class="btn" onclick={() => sessions.create(p.session)}><Icon name="check" size={16} />{t("common.installed")}</button>
            {:else}
              <button class="btn primary" onclick={() => get(p.kind, e)}><Icon name="download" size={16} />{t("common.download")}</button>
            {/if}
          </div>
        {/each}
      </div>
    </section>
  {/if}
</div>

{#if openRepo}<HubModelModal repo={openRepo} onclose={() => (openRepo = null)} />{/if}

<style>
  .grid-main { display: grid; grid-template-columns: minmax(0, 1.5fr) minmax(280px, 1fr); gap: 16px; }
  @media (max-width: 980px) { .grid-main { grid-template-columns: 1fr; } }
  .hw-list { display: flex; flex-direction: column; gap: 14px; }
  .hw { display: flex; gap: 12px; align-items: flex-start; }
  .hw > :global(.icon) { margin-top: 3px; color: var(--accent); flex-shrink: 0; }
  .side { gap: 16px; }
  .pick { min-height: 210px; }
  .desc { display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }
</style>
