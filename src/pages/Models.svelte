<script lang="ts">
  // Models: what is installed, the curated catalog and Hugging Face search, in one place.
  import { app, type ModelsTab } from "../lib/stores.svelte";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";
  import Icon, { type IconName } from "../lib/components/Icon.svelte";
  import Library from "./Library.svelte";
  import Discover from "./Discover.svelte";

  const TABS: { id: ModelsTab; icon: IconName; key: MessageKey }[] = [
    { id: "mine", icon: "box", key: "models.mine" },
    { id: "catalog", icon: "sparkle", key: "discover.catalog" },
    { id: "hub", icon: "search", key: "models.hub" },
  ];
</script>

<div class="page">
  <div class="page-head">
    <div class="grow">
      <h1>{t("sidebar.models")}</h1>
      <p class="sub">{t("models.subtitle")}</p>
    </div>
    <button class="btn" onclick={() => (app.downloadsOpen = true)}>
      <Icon name="download" size={16} />{t("downloads.title")}{#if app.activeDownloads.length}<span class="chip accent">{app.activeDownloads.length}</span>{/if}
    </button>
  </div>
  <div class="underline-tabs">
    {#each TABS as tab}
      <button class:active={app.modelsTab === tab.id} onclick={() => (app.modelsTab = tab.id)}>
        <Icon name={tab.icon} size={16} />{t(tab.key)}
        {#if tab.id === "mine"}<span class="faint small">{app.models.length}</span>{/if}
      </button>
    {/each}
  </div>
  {#if app.modelsTab === "mine"}
    <Library />
  {:else}
    {#key app.modelsTab}<Discover source={app.modelsTab === "hub" ? "hub" : "catalog"} />{/key}
  {/if}
</div>

<style>
  .underline-tabs { display: flex; gap: 4px; border-bottom: 1px solid var(--border); margin-top: -6px; }
  .underline-tabs button {
    display: inline-flex; align-items: center; gap: 7px; padding: 9px 12px; border: 0; background: transparent; color: var(--text-2);
    cursor: pointer; font-weight: 500; border-bottom: 2px solid transparent; margin-bottom: -1px;
  }
  .underline-tabs button:hover { color: var(--text); }
  .underline-tabs button.active { color: var(--text); border-bottom-color: var(--text); }
</style>
