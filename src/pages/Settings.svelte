<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { openPath, openUrl } from "@tauri-apps/plugin-opener";
  import { api } from "../lib/api";
  import { app } from "../lib/stores.svelte";
  import { t, i18n, LANGUAGES, languageName, type MessageKey } from "../lib/i18n/index.svelte";
  import { Monitor, Sun, Moon, FolderOpen, Plus, X, KeyRound, LogOut, ExternalLink, RotateCcw } from "@lucide/svelte";
  import type { Settings, ThemeMode } from "../lib/types";

  const s = $derived(app.settings!);
  let token = $state("");
  let hasToken = $state(app.boot?.hasToken ?? false);
  let tokenBusy = $state(false);

  const themes: { mode: ThemeMode; icon: any }[] = [
    { mode: "system", icon: Monitor }, { mode: "light", icon: Sun }, { mode: "dark", icon: Moon },
  ];

  function patch(p: Partial<Settings>) {
    app.saveSettings(p, true);
  }

  async function pickDir(): Promise<string | null> {
    const p = await open({ directory: true, multiple: false });
    return typeof p === "string" ? p : null;
  }

  async function chooseModelsDir() {
    const p = await pickDir();
    if (p) patch({ modelsDir: p });
  }
  async function chooseOutputsDir() {
    const p = await pickDir();
    if (p) patch({ outputsDir: p });
  }
  async function addScanDir() {
    const p = await pickDir();
    if (p && !s.scanDirs.includes(p)) patch({ scanDirs: [...s.scanDirs, p] });
  }

  function intOrNull(v: string): number | null {
    const n = parseInt(v, 10);
    return isFinite(n) && n > 0 ? n : null;
  }

  async function saveToken() {
    tokenBusy = true;
    const name = await app.attempt(() => api.setHfToken(token.trim() || null));
    tokenBusy = false;
    if (name !== undefined) {
      hasToken = !!token.trim();
      token = "";
      app.toast("success", hasToken ? t("settings.tokenSaved", { name: name ?? "?" }) : t("settings.tokenRemoved"));
    }
  }

  async function removeToken() {
    token = "";
    await saveToken();
  }
</script>

<div class="page narrow">
  <h1>{t("settings.title")}</h1>

  <section class="card col">
    <h2>{t("settings.appearance")}</h2>
    <div class="setting">
      <div class="grow"><div>{t("settings.language")}</div></div>
      <select class="input" style="width: 260px" value={s.language ?? ""} onchange={(e) => patch({ language: e.currentTarget.value || null })}>
        <option value="">{t("settings.languageAuto", { lang: languageName(i18n.system) })}</option>
        {#each LANGUAGES as l}<option value={l.code}>{l.name}</option>{/each}
      </select>
    </div>
    <div class="setting">
      <div class="grow">{t("settings.theme")}</div>
      <div class="tabs">
        {#each themes as th}
          {@const Icon = th.icon}
          <button class:active={s.theme === th.mode} onclick={() => patch({ theme: th.mode })}><Icon size={14} />{t(`settings.theme.${th.mode}` as MessageKey)}</button>
        {/each}
      </div>
    </div>
  </section>

  <section class="card col">
    <h2>{t("settings.storage")}</h2>
    <div class="setting">
      <div class="grow col" style="gap: 2px; min-width: 0"><div>{t("settings.modelsDir")}</div><code class="small faint ellipsis">{app.boot?.modelsDir}</code></div>
      {#if s.modelsDir}<button class="btn sm icon ghost" title={t("common.reset")} onclick={() => patch({ modelsDir: null })}><RotateCcw size={14} /></button>{/if}
      <button class="btn sm icon ghost" title={t("common.open")} onclick={() => app.boot && openPath(app.boot.modelsDir)}><ExternalLink size={14} /></button>
      <button class="btn sm" onclick={chooseModelsDir}><FolderOpen size={14} />{t("common.browse")}</button>
    </div>
    <div class="setting">
      <div class="grow col" style="gap: 2px; min-width: 0"><div>{t("settings.outputsDir")}</div><code class="small faint ellipsis">{app.boot?.outputsDir}</code></div>
      {#if s.outputsDir}<button class="btn sm icon ghost" title={t("common.reset")} onclick={() => patch({ outputsDir: null })}><RotateCcw size={14} /></button>{/if}
      <button class="btn sm icon ghost" title={t("common.open")} onclick={() => app.boot && openPath(app.boot.outputsDir)}><ExternalLink size={14} /></button>
      <button class="btn sm" onclick={chooseOutputsDir}><FolderOpen size={14} />{t("common.browse")}</button>
    </div>
    <div class="col" style="gap: 6px">
      <div class="row"><span class="grow">{t("settings.scanDirs")}</span><button class="btn sm" onclick={addScanDir}><Plus size={14} />{t("settings.addFolder")}</button></div>
      {#each s.scanDirs as dir}
        <div class="row dir">
          <code class="small grow ellipsis">{dir}</code>
          <button class="btn sm icon ghost" onclick={() => patch({ scanDirs: s.scanDirs.filter((d) => d !== dir) })} aria-label={t("common.remove")}><X size={14} /></button>
        </div>
      {/each}
    </div>
    <label class="check"><input type="checkbox" checked={s.scanKnownApps} onchange={(e) => patch({ scanKnownApps: e.currentTarget.checked })} />{t("settings.scanKnownApps")}</label>
  </section>

  <section class="card col">
    <h2>{t("settings.performance")}</h2>
    <div class="grid2">
      <div class="field">
        <label for="p-ctx">{t("settings.defaultContext")}</label>
        <select id="p-ctx" class="input" value={s.defaultContext} onchange={(e) => patch({ defaultContext: Number(e.currentTarget.value) })}>
          {#each [2048, 4096, 8192, 16384, 32768, 65536, 131072] as c}<option value={c}>{c.toLocaleString(i18n.locale)}</option>{/each}
        </select>
      </div>
      <div class="field">
        <label for="p-thr">{t("settings.threads")}</label>
        <input id="p-thr" class="input" type="number" min="1" placeholder={t("common.auto")} value={s.threads ?? ""}
          onchange={(e) => patch({ threads: intOrNull(e.currentTarget.value) })} />
        <span class="hint">{t("settings.threadsHint")}</span>
      </div>
      <div class="field">
        <label for="p-vram">{t("settings.vramReserve")}</label>
        <input id="p-vram" class="input" type="number" min="0" step="128" value={s.vramReserveMb}
          onchange={(e) => patch({ vramReserveMb: Math.max(0, Number(e.currentTarget.value) || 0) })} />
      </div>
      <div class="field">
        <label for="p-ram">{t("settings.ramReserve")}</label>
        <input id="p-ram" class="input" type="number" min="0" step="256" value={s.ramReserveMb}
          onchange={(e) => patch({ ramReserveMb: Math.max(0, Number(e.currentTarget.value) || 0) })} />
      </div>
      <div class="field">
        <label for="p-par">{t("settings.parallelDownloads")}</label>
        <input id="p-par" class="input" type="number" min="1" max="8" value={s.maxParallelDownloads}
          onchange={(e) => patch({ maxParallelDownloads: Math.min(8, Math.max(1, Number(e.currentTarget.value) || 1)) })} />
      </div>
    </div>
  </section>

  <section class="card col">
    <h2>{t("settings.huggingface")}</h2>
    <div class="field">
      <label for="hf-token">{t("settings.token")}</label>
      <div class="row">
        <input id="hf-token" class="input mono" type="password" autocomplete="off" placeholder={hasToken ? "••••••••••••" : "hf_…"} bind:value={token} />
        <button class="btn" onclick={saveToken} disabled={!token.trim() || tokenBusy}><KeyRound size={15} />{t("common.save")}</button>
        {#if hasToken}<button class="btn icon ghost" title={t("common.remove")} onclick={removeToken}><LogOut size={15} /></button>{/if}
      </div>
      <span class="hint">{t("settings.tokenHint")}
        <button class="link" onclick={() => openUrl("https://huggingface.co/settings/tokens")}>huggingface.co/settings/tokens</button></span>
    </div>
    <div class="field">
      <label for="hf-ep">{t("settings.endpoint")}</label>
      <input id="hf-ep" class="input mono" placeholder="https://huggingface.co" value={s.hfEndpoint ?? ""}
        onchange={(e) => patch({ hfEndpoint: e.currentTarget.value.trim() || null })} />
      <span class="hint">{t("settings.endpointHint")}</span>
    </div>
  </section>

  <section class="card col">
    <h2>{t("settings.about")}</h2>
    <div class="row"><span class="grow">OpenNeural</span><span class="muted">{t("settings.version", { v: app.boot?.version ?? "" })}</span></div>
    <div class="setting">
      <div class="grow col" style="gap: 2px; min-width: 0"><div>{t("settings.dataDir")}</div><code class="small faint ellipsis">{app.boot?.dataDir}</code></div>
      <button class="btn sm icon ghost" title={t("common.open")} onclick={() => app.boot && openPath(app.boot.dataDir)}><ExternalLink size={14} /></button>
    </div>
    <p class="small faint">llama.cpp · whisper.cpp · stable-diffusion.cpp · Hugging Face</p>
  </section>
</div>

<style>
  .narrow { max-width: 860px; }
  .setting { display: flex; align-items: center; gap: 10px; min-height: 38px; }
  .dir { background: var(--bg-sunken); border-radius: 6px; padding: 2px 4px 2px 10px; }
  .link { border: 0; background: none; color: var(--accent); cursor: pointer; padding: 0; font: inherit; }
  .link:hover { text-decoration: underline; }
</style>
