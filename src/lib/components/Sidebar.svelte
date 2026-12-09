<script lang="ts">
  // Compact sidebar: Create / Search / Models, the recent sessions of every mode,
  // and at the bottom downloads, update notice and settings.
  import { app } from "../stores.svelte";
  import { sessions } from "../sessions.svelte";
  import { updater } from "../updater.svelte";
  import { t } from "../i18n/index.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import SessionMenu from "./SessionMenu.svelte";
  import type { SessionKind } from "../types";

  const KIND_ICON: Record<SessionKind, IconName> = { chat: "chat", image: "image", video: "video", speech: "speech", compare: "compare" };
  const isMac = navigator.platform.toLowerCase().includes("mac");
  const mod = isMac ? "⌘" : "Ctrl";

  let limit = $state(20);
  const collapsed = $derived(app.sidebarCollapsed);
  const visible = $derived(sessions.list.slice(0, limit));
  const active = $derived(app.activeDownloads);
  const dlDone = $derived(active.reduce((s, d) => s + d.done, 0));
  const dlTotal = $derived(active.reduce((s, d) => s + d.total, 0));
  const isNew = $derived(app.view === "session" && !sessions.current && !sessions.runs[sessions.currentId]);
  const showUpdate = $derived(!updater.dismissed && ["available", "downloading", "installing"].includes(updater.state));
</script>

<aside class="sidebar" class:collapsed>
  <div class="brand">
    {#if !collapsed}
      <img src="/logo.svg" alt="" width="24" height="24" />
      <span class="name">{t("app.name")}</span>
    {/if}
    <button class="icon-btn" onclick={() => app.toggleSidebar()} title={t(collapsed ? "sidebar.expand" : "sidebar.collapse")}>
      <Icon name="sidebar" size={18} />
    </button>
  </div>

  <nav class="main-nav">
    <button class="item" class:active={isNew} onclick={() => sessions.create()} title={collapsed ? t("sidebar.create") : undefined}>
      <span class="ico create"><Icon name="plus" size={16} /></span>
      <span class="label">{t("sidebar.create")}</span><kbd>{mod} N</kbd>
    </button>
    <button class="item" onclick={() => (app.searchOpen = true)} title={collapsed ? t("common.search") : undefined}>
      <span class="ico"><Icon name="search" size={17} /></span>
      <span class="label">{t("common.search")}</span><kbd>{mod} K</kbd>
    </button>
    <button class="item" class:active={app.view === "models"} onclick={() => app.openModels()} title={collapsed ? t("sidebar.models") : undefined}>
      <span class="ico"><Icon name="models" size={17} /></span>
      <span class="label">{t("sidebar.models")}</span>
    </button>
  </nav>

  <div class="recent">
    {#if !collapsed}
      {#if sessions.list.length}<p class="section">{t("sidebar.recent")}</p>{/if}
      {#each visible as c (c.id)}
        {@const running = !!sessions.runs[c.id]}
        <div class="session" class:active={app.view === "session" && sessions.currentId === c.id}>
          <button class="open" onclick={() => sessions.open(c.id)} title={c.title}>
            <Icon name={running ? "loader" : KIND_ICON[c.kind] ?? "chat"} size={15} class="kind" />
            <span class="ellipsis">{c.title}</span>
          </button>
          <div class="menu"><SessionMenu session={c} small align="start" /></div>
        </div>
      {/each}
      {#if sessions.list.length > limit}
        <button class="more" onclick={() => (limit += 30)}>{t("sidebar.showMore")}</button>
      {/if}
    {/if}
  </div>

  <div class="bottom">
    {#if active.length}
      <button class="card dl" onclick={() => (app.downloadsOpen = true)} title={t("downloads.title")}>
        <Icon name="download" size={16} />
        {#if !collapsed}
          <span class="grow col" style="gap: 4px">
            <span class="small">{t("sidebar.downloading", { n: active.length })}</span>
            <span class="bar"><span style:width="{dlTotal ? (dlDone / dlTotal) * 100 : 0}%"></span></span>
          </span>
        {/if}
      </button>
    {/if}
    {#if showUpdate}
      <div class="card update" title={t("update.available", { v: updater.version ?? "" })}>
        <Icon name="update" size={16} />
        {#if !collapsed}
          <span class="grow col" style="gap: 2px">
            <span class="small strong">{t("update.available", { v: updater.version ?? "" })}</span>
            {#if updater.state === "downloading"}
              <span class="bar"><span style:width="{updater.percent}%"></span></span>
            {:else if updater.state === "installing"}
              <span class="faint small">{t("update.installing")}</span>
            {:else}
              <span class="row" style="gap: 6px">
                <button class="link" onclick={() => updater.install()}>{t("update.install")}</button>
                <button class="link faint" onclick={() => (updater.dismissed = true)}>{t("update.later")}</button>
              </span>
            {/if}
          </span>
        {/if}
      </div>
    {/if}
    <button class="item" class:active={app.view === "settings"} onclick={() => app.openSettings()} title={collapsed ? t("nav.settings") : undefined}>
      <span class="ico"><Icon name="settings" size={17} /></span>
      <span class="label">{t("nav.settings")}</span>
    </button>
  </div>
</aside>

<style>
  .sidebar {
    width: 264px; flex-shrink: 0; background: var(--sidebar); border-right: 1px solid var(--border); display: flex; flex-direction: column;
    padding: 10px 8px; gap: 6px; transition: width .18s ease; overflow: hidden;
  }
  .sidebar.collapsed { width: 60px; align-items: center; }
  .brand { display: flex; align-items: center; gap: 9px; padding: 2px 4px 6px 8px; min-height: 40px; }
  .collapsed .brand { padding: 2px 0 6px; }
  .name { font-weight: 700; font-size: 15px; flex: 1; letter-spacing: -.01em; }
  .icon-btn { width: 34px; height: 34px; border-radius: 9px; border: 0; background: transparent; color: var(--text-2); display: inline-flex; align-items: center; justify-content: center; cursor: pointer; }
  .icon-btn:hover { background: var(--bg-hover); color: var(--text); }

  .main-nav { display: flex; flex-direction: column; gap: 1px; width: 100%; }
  .item {
    display: flex; align-items: center; gap: 10px; height: 38px; padding: 0 8px; border: 0; border-radius: 10px; background: transparent;
    color: var(--text); cursor: pointer; width: 100%; text-align: left; font-weight: 500;
  }
  .collapsed .item { width: 42px; justify-content: center; padding: 0; }
  .item:hover { background: var(--bg-hover); }
  .item.active { background: var(--bg-hover); }
  .ico { width: 24px; height: 24px; display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; color: var(--text-2); }
  .ico.create { border-radius: 50%; background: var(--text); color: var(--bg); width: 24px; height: 24px; }
  .label { flex: 1; min-width: 0; }
  kbd { font-family: var(--font); font-size: 11px; color: var(--text-3); opacity: 0; transition: opacity .12s; }
  .item:hover kbd { opacity: 1; }
  .collapsed .label, .collapsed kbd { display: none; }

  .recent { flex: 1; overflow-y: auto; overflow-x: hidden; margin-top: 10px; width: 100%; padding-bottom: 8px; }
  .section { font-size: 12px; color: var(--text-3); font-weight: 600; padding: 6px 10px 4px; }
  .session { display: flex; align-items: center; border-radius: 10px; position: relative; }
  .session:hover, .session.active { background: var(--bg-hover); }
  .open {
    flex: 1; min-width: 0; display: flex; align-items: center; gap: 9px; height: 34px; padding: 0 4px 0 10px; border: 0; background: transparent;
    color: var(--text-2); cursor: pointer; text-align: left; font-size: 13.5px;
  }
  .session.active .open { color: var(--text); }
  .open :global(.kind) { color: var(--text-3); flex-shrink: 0; }
  .menu { opacity: 0; margin-right: 4px; }
  .session:hover .menu, .session.active .menu, .menu:focus-within { opacity: 1; }
  .more { border: 0; background: transparent; color: var(--text-3); font-size: 13px; padding: 6px 10px; cursor: pointer; border-radius: 8px; width: 100%; text-align: left; }
  .more:hover { color: var(--text); background: var(--bg-hover); }

  .bottom { display: flex; flex-direction: column; gap: 6px; width: 100%; align-items: stretch; }
  .collapsed .bottom { align-items: center; }
  .card {
    display: flex; align-items: center; gap: 10px; padding: 10px; border-radius: 12px; border: 1px solid var(--border);
    background: var(--bg-elev); text-align: left; color: var(--text);
  }
  .collapsed .card { width: 42px; height: 42px; justify-content: center; padding: 0; }
  .dl { cursor: pointer; }
  .dl:hover { border-color: var(--border-strong); }
  .update { border-color: color-mix(in srgb, var(--accent) 45%, var(--border)); }
  .update > :global(.icon) { color: var(--accent); }
  .strong { font-weight: 600; }
  .bar { display: block; height: 4px; border-radius: 2px; background: var(--bg-sunken); overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--accent); transition: width .3s; }
  .link { border: 0; background: transparent; padding: 0; color: var(--accent); cursor: pointer; font-size: 12.5px; font-weight: 600; }
  .link.faint { color: var(--text-3); font-weight: 500; }
</style>
