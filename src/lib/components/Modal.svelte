<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  let { title, onclose, width = 640, children, footer }: {
    title: string; onclose: () => void; width?: number; children: Snippet; footer?: Snippet;
  } = $props();

  function onkey(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }
</script>

<svelte:window onkeydown={onkey} />

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="modal" style:width="min({width}px, calc(100vw - 32px))" role="dialog" aria-modal="true" aria-label={title}>
    <header>
      <h2 class="grow ellipsis">{title}</h2>
      <button class="btn ghost icon sm" onclick={onclose} aria-label="Close"><Icon name="close" size={16} /></button>
    </header>
    <div class="body">{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed; inset: 0; z-index: 50; background: rgb(0 0 0 / 40%);
    display: flex; align-items: center; justify-content: center; padding: 16px;
    animation: fade .12s ease-out;
  }
  .modal {
    background: var(--bg-elev); border: 1px solid var(--border); border-radius: 14px; box-shadow: var(--shadow-lg);
    max-height: calc(100vh - 32px); display: flex; flex-direction: column;
  }
  header { display: flex; align-items: center; gap: 8px; padding: 14px 16px 10px 20px; border-bottom: 1px solid var(--border); }
  .body { padding: 16px 20px; overflow: auto; display: flex; flex-direction: column; gap: 14px; }
  footer { padding: 12px 20px; border-top: 1px solid var(--border); display: flex; gap: 8px; justify-content: flex-end; }
  @keyframes fade { from { opacity: 0; } }
</style>
