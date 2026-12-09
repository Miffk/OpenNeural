<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "./lib/stores.svelte";
  import { sessions } from "./lib/sessions.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import SearchModal from "./lib/components/SearchModal.svelte";
  import DownloadsModal from "./lib/components/DownloadsModal.svelte";
  import Icon from "./lib/components/Icon.svelte";
  import SessionView from "./pages/SessionView.svelte";
  import Models from "./pages/Models.svelte";
  import SettingsPage from "./pages/Settings.svelte";

  onMount(() => {
    app.init();
  });

  function onKey(e: KeyboardEvent) {
    if (!app.ready || !(e.ctrlKey || e.metaKey) || e.altKey) return;
    const key = e.key.toLowerCase();
    if (key === "n" && !e.shiftKey) {
      e.preventDefault();
      sessions.create();
    } else if (key === "k") {
      e.preventDefault();
      app.searchOpen = !app.searchOpen;
    } else if (key === "b") {
      e.preventDefault();
      app.toggleSidebar();
    } else if (key === ",") {
      e.preventDefault();
      app.openSettings();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if app.fatal}
  <div class="center"><div class="alert error">{app.fatal}</div></div>
{:else if !app.ready}
  <div class="center"><Icon name="loader" size={28} /></div>
{:else}
  <div class="shell">
    <Sidebar />
    <main>
      {#if app.view === "models"}<Models />
      {:else if app.view === "settings"}<SettingsPage />
      {:else}<SessionView />{/if}
    </main>
  </div>
  {#if app.searchOpen}<SearchModal />{/if}
  {#if app.downloadsOpen}<DownloadsModal />{/if}
{/if}
<Toasts />

<style>
  .shell { display: flex; height: 100%; }
  main { flex: 1; min-width: 0; overflow-y: auto; position: relative; }
  .center { height: 100%; display: flex; align-items: center; justify-content: center; color: var(--text-3); padding: 24px; }
</style>
