<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "./lib/stores.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import Home from "./pages/Home.svelte";
  import Discover from "./pages/Discover.svelte";
  import Library from "./pages/Library.svelte";
  import Chat from "./pages/Chat.svelte";
  import Studio from "./pages/Studio.svelte";
  import Speech from "./pages/Speech.svelte";
  import Compare from "./pages/Compare.svelte";
  import Downloads from "./pages/Downloads.svelte";
  import Engines from "./pages/Engines.svelte";
  import SettingsPage from "./pages/Settings.svelte";
  import { LoaderCircle } from "@lucide/svelte";

  onMount(() => {
    app.init();
  });
</script>

{#if app.fatal}
  <div class="center"><div class="alert error">{app.fatal}</div></div>
{:else if !app.ready}
  <div class="center"><LoaderCircle class="spin" size={28} /></div>
{:else}
  <div class="shell">
    <Sidebar />
    <main>
      {#if app.page === "home"}<Home />
      {:else if app.page === "discover"}<Discover />
      {:else if app.page === "library"}<Library />
      {:else if app.page === "chat"}<Chat />
      {:else if app.page === "images"}{#key "image"}<Studio mode="image" />{/key}
      {:else if app.page === "video"}{#key "video"}<Studio mode="video" />{/key}
      {:else if app.page === "speech"}<Speech />
      {:else if app.page === "compare"}<Compare />
      {:else if app.page === "downloads"}<Downloads />
      {:else if app.page === "engines"}<Engines />
      {:else if app.page === "settings"}<SettingsPage />
      {/if}
    </main>
  </div>
{/if}
<Toasts />

<style>
  .shell { display: flex; height: 100%; }
  main { flex: 1; min-width: 0; overflow-y: auto; position: relative; }
  .center { height: 100%; display: flex; align-items: center; justify-content: center; color: var(--text-3); padding: 24px; }
</style>
