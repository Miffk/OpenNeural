<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api } from "../lib/api";
  import { app } from "../lib/stores.svelte";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";
  import { date } from "../lib/format";
  import { Download, FolderOpen, Trash2, FileCog, Sparkles, Info, LoaderCircle } from "@lucide/svelte";
  import type { EngineKind, EngineStatus, VariantSpec } from "../lib/types";

  const KINDS: EngineKind[] = ["llama", "whisper", "diffusion"];
  let choice = $state<Partial<Record<EngineKind, string>>>({});

  $effect(() => {
    for (const e of app.engines) {
      if (!choice[e.kind]) choice[e.kind] = e.install?.variant ?? e.recommendedVariant ?? e.variants[0]?.id;
    }
  });

  const job = (kind: EngineKind) =>
    app.downloads.find((d) => d.category === "engine" && d.title.toLowerCase().includes(kind === "diffusion" ? "stable-diffusion" : kind) &&
      ["queued", "running", "verifying", "installing"].includes(d.state));

  function variantLabel(v: VariantSpec): string {
    const backend = t(`engines.backend.${v.backend}` as MessageKey);
    const suffix = v.id.match(/-(\d+)$/)?.[1];
    return suffix && v.backend === "cuda" ? `${backend} ${suffix}` : v.id === "cpu-blas" ? `${backend} (OpenBLAS)` : backend;
  }

  async function install(e: EngineStatus) {
    if (await app.attempt(() => api.installEngine(e.kind, choice[e.kind] ?? null))) app.go("downloads");
  }

  async function installAll() {
    for (const e of app.engines) {
      if (!e.executable && !job(e.kind)) await app.attempt(() => api.installEngine(e.kind, e.recommendedVariant));
    }
    app.go("downloads");
  }

  async function setCustom(kind: EngineKind) {
    const path = await open({ multiple: false, directory: false });
    if (typeof path !== "string") return;
    await app.attempt(() => api.setEnginePath(kind, path));
    await app.refreshEngines();
  }

  async function clearCustom(kind: EngineKind) {
    await app.attempt(() => api.setEnginePath(kind, null));
    await app.refreshEngines();
  }

  async function remove(kind: EngineKind) {
    await app.attempt(() => api.removeEngine(kind));
    await app.refreshEngines();
  }
</script>

<div class="page">
  <div class="page-head">
    <div class="grow">
      <h1>{t("engines.title")}</h1>
      <p class="sub">{t("engines.subtitle")}</p>
    </div>
    {#if app.engines.some((e) => !e.executable)}
      <button class="btn primary" onclick={installAll}><Sparkles size={16} />{t("engines.installAll")}</button>
    {/if}
  </div>

  {#each KINDS as kind}
    {@const e = app.engine(kind)}
    {#if e}
      {@const running = job(kind)}
      <section class="card col engine">
        <div class="row">
          <h2 class="grow">{t(`engines.${kind}` as MessageKey)}</h2>
          {#if e.executable}
            <span class="chip green">{e.source === "custom" ? t("engines.custom") : e.source === "path" ? t("engines.fromPath") : t("common.installed")}</span>
          {:else}
            <span class="chip">{t("engines.notInstalled")}</span>
          {/if}
        </div>

        {#if e.install}
          <p class="small muted">{t("engines.version", { v: e.install.version, variant: e.install.variant })} · {date(e.install.installedAt)}</p>
        {/if}
        {#if e.executable}<code class="small path">{e.executable}</code>{/if}

        <div class="row wrap">
          <span class="label">{t("engines.variant")}</span>
          <select class="input" style="width: 360px; max-width: 100%" bind:value={choice[kind]} disabled={!!running}>
            {#each e.variants as v}
              <option value={v.id}>{variantLabel(v)}{v.id === e.recommendedVariant ? ` — ${t("engines.recommended")}` : ""}</option>
            {/each}
          </select>
          {#if running}
            <button class="btn" onclick={() => app.go("downloads")}><LoaderCircle size={15} class="spin" />{t(`downloads.state.${running.state}` as MessageKey)}</button>
          {:else}
            <button class="btn {e.install ? '' : 'primary'}" onclick={() => install(e)} disabled={!e.variants.length}>
              <Download size={15} />{e.install ? t("common.reinstall") : t("common.install")}
            </button>
          {/if}
          <span class="spacer"></span>
          {#if e.executable}
            <button class="btn sm icon ghost" title={t("common.openFolder")} onclick={() => revealItemInDir(e.executable!)}><FolderOpen size={15} /></button>
          {/if}
          {#if e.install}
            <button class="btn sm icon ghost danger" title={t("common.remove")} onclick={() => remove(kind)}><Trash2 size={15} /></button>
          {/if}
        </div>

        <div class="row">
          {#if e.source === "custom"}
            <button class="btn sm ghost" onclick={() => clearCustom(kind)}>{t("engines.clearCustom")}</button>
          {:else}
            <button class="btn sm ghost" onclick={() => setCustom(kind)}><FileCog size={14} />{t("engines.setCustom")}</button>
          {/if}
        </div>
      </section>
    {/if}
  {/each}

  {#if app.boot?.os === "linux"}
    <div class="alert info"><Info size={16} /><span>{t("engines.linuxHint")}</span></div>
  {/if}
</div>

<style>
  .engine { gap: 10px; }
  .path { word-break: break-all; color: var(--text-2); }
</style>
