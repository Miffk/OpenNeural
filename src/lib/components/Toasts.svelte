<script lang="ts">
  import { app } from "../stores.svelte";
  import Icon from "./Icon.svelte";
</script>

<div class="toasts">
  {#each app.toasts as toast (toast.id)}
    <div class="toast {toast.kind}">
      {#if toast.kind === "success"}<Icon name="success" size={16} />{:else if toast.kind === "error"}<Icon name="error" size={16} />{:else}<Icon name="info" size={16} />{/if}
      <span class="grow">{toast.text}</span>
      <button class="btn ghost icon sm" onclick={() => app.dismiss(toast.id)} aria-label="Close"><Icon name="close" size={14} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts { position: fixed; right: 16px; bottom: 16px; z-index: 100; display: flex; flex-direction: column; gap: 8px; width: min(420px, calc(100vw - 32px)); }
  .toast {
    display: flex; align-items: flex-start; gap: 10px; padding: 10px 8px 10px 12px; border-radius: var(--radius);
    background: var(--bg-elev); border: 1px solid var(--border); box-shadow: var(--shadow-lg); font-size: 13px;
    animation: slide .18s ease-out; overflow-wrap: anywhere;
  }
  .toast :global(svg:first-child) { margin-top: 2px; flex-shrink: 0; }
  .toast.success :global(svg:first-child) { color: var(--green); }
  .toast.error :global(svg:first-child) { color: var(--red); }
  .toast.info :global(svg:first-child) { color: var(--accent); }
  @keyframes slide { from { transform: translateY(8px); opacity: 0; } }
</style>
