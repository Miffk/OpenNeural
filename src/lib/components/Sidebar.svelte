<script lang="ts">
  import { app, type Page } from "../stores.svelte";
  import { t, type MessageKey } from "../i18n/index.svelte";
  import { theme } from "../theme.svelte";
  import {
    House, Compass, Library, MessageSquare, Image, Clapperboard, AudioLines, Scale, Download, Cpu, Settings, Sun, Moon, Monitor,
  } from "@lucide/svelte";

  type Item = { page: Page; key: MessageKey; icon: any };
  const groups: { key: MessageKey | null; items: Item[] }[] = [
    { key: null, items: [{ page: "home", key: "nav.home", icon: House }] },
    {
      key: "nav.groupCreate",
      items: [
        { page: "chat", key: "nav.chat", icon: MessageSquare },
        { page: "images", key: "nav.images", icon: Image },
        { page: "video", key: "nav.video", icon: Clapperboard },
        { page: "speech", key: "nav.speech", icon: AudioLines },
        { page: "compare", key: "nav.compare", icon: Scale },
      ],
    },
    {
      key: "nav.groupModels",
      items: [
        { page: "discover", key: "nav.discover", icon: Compass },
        { page: "library", key: "nav.library", icon: Library },
        { page: "downloads", key: "nav.downloads", icon: Download },
      ],
    },
    {
      key: "nav.groupSystem",
      items: [
        { page: "engines", key: "nav.engines", icon: Cpu },
        { page: "settings", key: "nav.settings", icon: Settings },
      ],
    },
  ];

  const nextTheme = { system: "light", light: "dark", dark: "system" } as const;
</script>

<nav class="sidebar">
  <div class="brand">
    <img src="/logo.svg" alt="" width="28" height="28" />
    <span>OpenNeural</span>
  </div>

  <div class="groups">
    {#each groups as group}
      <div class="group">
        {#if group.key}<div class="group-title">{t(group.key)}</div>{/if}
        {#each group.items as item}
          {@const Icon = item.icon}
          <button class="item" class:active={app.page === item.page} onclick={() => app.go(item.page)}>
            <Icon size={17} />
            <span class="grow ellipsis">{t(item.key)}</span>
            {#if item.page === "downloads" && app.activeDownloads > 0}<span class="badge">{app.activeDownloads}</span>{/if}
            {#if item.page === "chat" && app.llm}<span class="live" title={app.llm.modelName}></span>{/if}
          </button>
        {/each}
      </div>
    {/each}
  </div>

  <div class="foot">
    <button
      class="btn ghost sm"
      title={t(`settings.theme.${theme.mode}` as MessageKey)}
      onclick={() => app.saveSettings({ theme: nextTheme[theme.mode] }, true)}
    >
      {#if theme.mode === "system"}<Monitor size={15} />{:else if theme.mode === "light"}<Sun size={15} />{:else}<Moon size={15} />{/if}
      <span>{t(`settings.theme.${theme.mode}` as MessageKey)}</span>
    </button>
    <span class="faint small">v{app.boot?.version}</span>
  </div>
</nav>

<style>
  .sidebar {
    width: 220px; flex-shrink: 0; background: var(--sidebar); border-right: 1px solid var(--border);
    display: flex; flex-direction: column; padding: 14px 10px 10px; gap: 10px; user-select: none;
  }
  .brand { display: flex; align-items: center; gap: 10px; font-weight: 700; font-size: 16px; padding: 2px 8px 8px; }
  .groups { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 14px; }
  .group { display: flex; flex-direction: column; gap: 1px; }
  .group-title { font-size: 11px; text-transform: uppercase; letter-spacing: .07em; color: var(--text-3); padding: 0 10px 4px; font-weight: 650; }
  .item {
    display: flex; align-items: center; gap: 10px; border: 0; background: transparent; padding: 7px 10px; border-radius: 7px;
    cursor: pointer; color: var(--text-2); text-align: left; font-weight: 500;
  }
  .item:hover { background: var(--bg-hover); color: var(--text); }
  .item.active { background: var(--accent-soft); color: var(--accent); }
  .badge { background: var(--accent); color: var(--accent-text); font-size: 11px; border-radius: 999px; padding: 0 6px; font-weight: 600; }
  .live { width: 8px; height: 8px; border-radius: 50%; background: var(--green); box-shadow: 0 0 0 3px var(--green-soft); }
  .foot { display: flex; align-items: center; justify-content: space-between; padding: 0 2px; }
</style>
