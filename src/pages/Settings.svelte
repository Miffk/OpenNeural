<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { openPath, openUrl } from "@tauri-apps/plugin-opener";
  import { api } from "../lib/api";
  import { t, i18n, LANGUAGES, languageName, type MessageKey } from "../lib/i18n/index.svelte";
  import { app, type SettingsSection } from "../lib/stores.svelte";
  import { updater, RELEASES_URL } from "../lib/updater.svelte";
  import { date } from "../lib/format";
  import Icon, { type IconName } from "../lib/components/Icon.svelte";
  import Hardware from "./settings/Hardware.svelte";
  import Engines from "./settings/Engines.svelte";
  import type { Settings, ThemeMode } from "../lib/types";

  const s = $derived(app.settings!);
  let token = $state("");
  let hasToken = $state(app.boot?.hasToken ?? false);
  let tokenBusy = $state(false);

  const themes: { mode: ThemeMode; icon: IconName }[] = [
    { mode: "system", icon: "monitor" }, { mode: "light", icon: "sun" }, { mode: "dark", icon: "moon" },
  ];

  const SECTIONS: { id: SettingsSection; icon: IconName; key: MessageKey }[] = [
    { id: "general", icon: "palette", key: "settings.general" },
    { id: "hardware", icon: "cpu", key: "settings.hardware" },
    { id: "engines", icon: "box", key: "nav.engines" },
    { id: "storage", icon: "folder", key: "settings.storage" },
    { id: "performance", icon: "gauge", key: "settings.performance" },
    { id: "huggingface", icon: "cloud", key: "settings.huggingface" },
    { id: "updates", icon: "update", key: "settings.updates" },
    { id: "about", icon: "info", key: "settings.about" },
  ];
  const section = $derived(app.settingsSection);
  const current = $derived(SECTIONS.find((x) => x.id === section) ?? SECTIONS[0]);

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

<div class="settings">
  <nav class="snav">
    <h1>{t("settings.title")}</h1>
    {#each SECTIONS as sec}
      <button class:active={section === sec.id} onclick={() => (app.settingsSection = sec.id)}><Icon name={sec.icon} size={17} />{t(sec.key)}</button>
    {/each}
  </nav>
  <div class="content">
    <div class="inner" class:wide={section === "hardware"}>
      <h2 class="stitle">{t(current.key)}</h2>
      {#if section === "general"}
        <section class="card col">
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
          <button class:active={s.theme === th.mode} onclick={() => patch({ theme: th.mode })}><Icon name={th.icon} size={14} />{t(`settings.theme.${th.mode}` as MessageKey)}</button>
        {/each}
      </div>
    </div>
        </section>
      {:else if section === "hardware"}
        <Hardware />
      {:else if section === "engines"}
        <Engines />
      {:else if section === "storage"}
        <section class="card col">
    <div class="setting">
      <div class="grow col" style="gap: 2px; min-width: 0"><div>{t("settings.modelsDir")}</div><code class="small faint ellipsis">{app.boot?.modelsDir}</code></div>
      {#if s.modelsDir}<button class="btn sm icon ghost" title={t("common.reset")} onclick={() => patch({ modelsDir: null })}><Icon name="reset" size={14} /></button>{/if}
      <button class="btn sm icon ghost" title={t("common.open")} onclick={() => app.boot && openPath(app.boot.modelsDir)}><Icon name="external" size={14} /></button>
      <button class="btn sm" onclick={chooseModelsDir}><Icon name="folder" size={14} />{t("common.browse")}</button>
    </div>
    <div class="setting">
      <div class="grow col" style="gap: 2px; min-width: 0"><div>{t("settings.outputsDir")}</div><code class="small faint ellipsis">{app.boot?.outputsDir}</code></div>
      {#if s.outputsDir}<button class="btn sm icon ghost" title={t("common.reset")} onclick={() => patch({ outputsDir: null })}><Icon name="reset" size={14} /></button>{/if}
      <button class="btn sm icon ghost" title={t("common.open")} onclick={() => app.boot && openPath(app.boot.outputsDir)}><Icon name="external" size={14} /></button>
      <button class="btn sm" onclick={chooseOutputsDir}><Icon name="folder" size={14} />{t("common.browse")}</button>
    </div>
    <div class="col" style="gap: 6px">
      <div class="row"><span class="grow">{t("settings.scanDirs")}</span><button class="btn sm" onclick={addScanDir}><Icon name="plus" size={14} />{t("settings.addFolder")}</button></div>
      {#each s.scanDirs as dir}
        <div class="row dir">
          <code class="small grow ellipsis">{dir}</code>
          <button class="btn sm icon ghost" onclick={() => patch({ scanDirs: s.scanDirs.filter((d) => d !== dir) })} aria-label={t("common.remove")}><Icon name="close" size={14} /></button>
        </div>
      {/each}
    </div>
    <label class="check"><input type="checkbox" checked={s.scanKnownApps} onchange={(e) => patch({ scanKnownApps: e.currentTarget.checked })} />{t("settings.scanKnownApps")}</label>
        </section>
      {:else if section === "performance"}
        <section class="card col">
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
      {:else if section === "huggingface"}
        <section class="card col">
    <div class="field">
      <label for="hf-token">{t("settings.token")}</label>
      <div class="row">
        <input id="hf-token" class="input mono" type="password" autocomplete="off" placeholder={hasToken ? "••••••••••••" : "hf_…"} bind:value={token} />
        <button class="btn" onclick={saveToken} disabled={!token.trim() || tokenBusy}><Icon name="key" size={15} />{t("common.save")}</button>
        {#if hasToken}<button class="btn icon ghost" title={t("common.remove")} onclick={removeToken}><Icon name="logout" size={15} /></button>{/if}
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
      {:else if section === "updates"}
        <section class="card col">
          <div class="setting">
            <div class="grow col" style="gap: 2px">
              <div>{t("settings.version", { v: app.boot?.version ?? "" })}</div>
              <span class="small faint">
                {#if updater.state === "checking"}{t("update.checking")}
                {:else if updater.state === "upToDate"}{t("update.upToDate")}
                {:else if updater.state === "available"}{t("update.available", { v: updater.version ?? "" })}
                {:else if updater.state === "downloading"}{t("update.downloading", { n: updater.percent })}
                {:else if updater.state === "installing"}{t("update.installing")}
                {:else if updater.lastCheck}{t("update.lastCheck", { date: date(updater.lastCheck.toISOString()) })}{/if}
              </span>
            </div>
            {#if updater.state === "available"}
              <button class="btn primary" onclick={() => updater.install()}><Icon name="download" size={15} />{t("update.install")}</button>
            {:else}
              <button class="btn" onclick={() => updater.check()} disabled={["checking", "downloading", "installing"].includes(updater.state)}>
                <Icon name="refresh" size={15} spin={updater.state === "checking"} />{t("update.check")}
              </button>
            {/if}
          </div>
          {#if updater.state === "downloading"}<div class="bar"><span style:width="{updater.percent}%"></span></div>{/if}
          {#if updater.notes && updater.state === "available"}<pre class="notes">{updater.notes}</pre>{/if}
          {#if updater.state === "error"}
            <div class="alert error small col" style="gap: 6px">
              <span>{t("update.failed")}: {updater.error}</span>
              <button class="btn sm" style="align-self: flex-start" onclick={() => updater.openReleases()}><Icon name="external" size={14} />{t("update.manual")}</button>
            </div>
          {/if}
          <label class="check"><input type="checkbox" checked={updater.auto} onchange={(e) => updater.setAuto(e.currentTarget.checked)} />{t("update.auto")}</label>
          <p class="hint">{t("update.hint")}
            <button class="link" onclick={() => openUrl(RELEASES_URL)}>GitHub Releases</button></p>
        </section>
      {:else if section === "about"}
        <section class="card col">
    <div class="row"><span class="grow">OpenNeural</span><span class="muted">{t("settings.version", { v: app.boot?.version ?? "" })}</span></div>
    <div class="setting">
      <div class="grow col" style="gap: 2px; min-width: 0"><div>{t("settings.dataDir")}</div><code class="small faint ellipsis">{app.boot?.dataDir}</code></div>
      <button class="btn sm icon ghost" title={t("common.open")} onclick={() => app.boot && openPath(app.boot.dataDir)}><Icon name="external" size={14} /></button>
    </div>
    <p class="small faint">llama.cpp · whisper.cpp · stable-diffusion.cpp · Hugging Face</p>
        </section>
      {/if}
    </div>
  </div>
</div>

<style>
  .settings { display: flex; height: 100%; }
  .snav { width: 230px; flex-shrink: 0; padding: 22px 12px; display: flex; flex-direction: column; gap: 2px; border-right: 1px solid var(--border); overflow-y: auto; }
  .snav h1 { font-size: 20px; padding: 0 10px 14px; }
  .snav button {
    display: flex; align-items: center; gap: 10px; height: 36px; padding: 0 10px; border: 0; border-radius: 9px; background: transparent;
    color: var(--text-2); cursor: pointer; text-align: left; font-weight: 500;
  }
  .snav button:hover { background: var(--bg-hover); color: var(--text); }
  .snav button.active { background: var(--bg-hover); color: var(--text); }
  .content { flex: 1; min-width: 0; overflow-y: auto; }
  .inner { max-width: 780px; margin: 0 auto; padding: 26px 28px 48px; display: flex; flex-direction: column; gap: 16px; }
  .inner.wide { max-width: 1100px; }
  .stitle { font-size: 20px; }
  .bar { height: 5px; border-radius: 3px; background: var(--bg-sunken); overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--accent); transition: width .3s; }
  .notes { white-space: pre-wrap; font-family: var(--font); font-size: 13px; background: var(--bg-sunken); border-radius: 8px; padding: 10px 12px; margin: 0; max-height: 240px; overflow-y: auto; }
  .setting { display: flex; align-items: center; gap: 10px; min-height: 38px; }
  .dir { background: var(--bg-sunken); border-radius: 6px; padding: 2px 4px 2px 10px; }
  .link { border: 0; background: none; color: var(--accent); cursor: pointer; padding: 0; font: inherit; }
  .link:hover { text-decoration: underline; }
</style>
