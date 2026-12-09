<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api } from "../../lib/api";
  import { app } from "../../lib/stores.svelte";
  import { t, type MessageKey } from "../../lib/i18n/index.svelte";
  import { date } from "../../lib/format";
  import Icon from "../../lib/components/Icon.svelte";
  import type { EngineKind, EngineStatus, EngineUpdate, VariantSpec } from "../../lib/types";

  const KINDS: EngineKind[] = ["llama", "whisper", "diffusion"];
  let choice = $state<Partial<Record<EngineKind, string>>>({});
  let updates = $state<EngineUpdate[] | null>(null);
  let checking = $state(false);

  async function checkUpdates() {
    checking = true;
    updates = (await app.attempt(() => api.engineUpdates())) ?? null;
    checking = false;
  }

  async function update(u: EngineUpdate) {
    if (await app.attempt(() => api.installEngine(u.kind, u.variant))) {
      updates = updates?.filter((x) => x.kind !== u.kind) ?? null;
      app.downloadsOpen = true;
    }
  }

  // Check once when the section opens, if anything is installed.
  $effect(() => {
    if (updates === null && !checking && app.engines.some((e) => e.install)) checkUpdates();
  });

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
    if (await app.attempt(() => api.installEngine(e.kind, choice[e.kind] ?? null))) app.downloadsOpen = true;
  }

  async function installAll() {
    for (const e of app.engines) {
      if (!e.executable && !job(e.kind)) await app.attempt(() => api.installEngine(e.kind, e.recommendedVariant));
    }
    app.downloadsOpen = true;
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

<div class="col" style="gap: 16px">
  <div class="row wrap">
    <p class="muted grow">{t("engines.subtitle")}</p>
    {#if app.engines.some((e) => e.install)}
      <button class="btn" onclick={checkUpdates} disabled={checking}><Icon name="refresh" size={15} spin={checking} />{t("engines.checkUpdates")}</button>
    {/if}
    {#if app.engines.some((e) => !e.executable)}
      <button class="btn primary" onclick={installAll}><Icon name="sparkle" size={16} />{t("engines.installAll")}</button>
    {/if}
  </div>
  {#if updates?.length}
    <div class="card col updates">
      {#each updates as u}
        <div class="row">
          <Icon name="update" size={16} />
          <span class="grow">{t(`engines.${u.kind}` as MessageKey)}: <span class="mono small">{u.installed} → {u.latest}</span></span>
          <button class="btn sm primary" onclick={() => update(u)}><Icon name="download" size={14} />{t("engines.update")}</button>
        </div>
      {/each}
    </div>
  {:else if updates && !checking}
    <p class="small faint row"><Icon name="success" size={14} />{t("engines.upToDate")}</p>
  {/if}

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
          <select class="input" style="flex: 1; min-width: 240px; max-width: 480px" bind:value={choice[kind]} disabled={!!running}>
            {#each e.variants as v}
              <option value={v.id}>{variantLabel(v)}{v.id === e.recommendedVariant ? ` — ${t("engines.recommended")}` : ""}</option>
            {/each}
          </select>
          {#if running}
            <button class="btn" onclick={() => (app.downloadsOpen = true)}><Icon name="loader" size={15} />{t(`downloads.state.${running.state}` as MessageKey)}</button>
          {:else}
            <button class="btn {e.install ? '' : 'primary'}" onclick={() => install(e)} disabled={!e.variants.length}>
              <Icon name="download" size={15} />{e.install ? t("common.reinstall") : t("common.install")}
            </button>
          {/if}
          <span class="spacer"></span>
          {#if e.executable}
            <button class="btn sm icon ghost" title={t("common.openFolder")} onclick={() => revealItemInDir(e.executable!)}><Icon name="folder" size={15} /></button>
          {/if}
          {#if e.install}
            <button class="btn sm icon ghost danger" title={t("common.remove")} onclick={() => remove(kind)}><Icon name="trash" size={15} /></button>
          {/if}
        </div>

        <div class="row">
          {#if e.source === "custom"}
            <button class="btn sm ghost" onclick={() => clearCustom(kind)}>{t("engines.clearCustom")}</button>
          {:else}
            <button class="btn sm ghost" onclick={() => setCustom(kind)}><Icon name="terminal" size={14} />{t("engines.setCustom")}</button>
          {/if}
        </div>
      </section>
    {/if}
  {/each}

  {#if app.boot?.os === "linux"}
    <div class="alert info"><Icon name="info" size={16} /><span>{t("engines.linuxHint")}</span></div>
  {/if}
</div>

<style>
  .engine { gap: 10px; }
  .updates { border-color: color-mix(in srgb, var(--accent) 45%, var(--border)); }
  .updates :global(.icon) { color: var(--accent); }
  .path { word-break: break-all; color: var(--text-2); }
</style>
