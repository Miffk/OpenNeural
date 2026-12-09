<script lang="ts">
  // A trigger with a floating panel. The panel is positioned against the viewport,
  // so scrolling containers never clip it. Closes on outside click and Escape.
  import type { Snippet } from "svelte";

  let {
    open = $bindable(false), trigger, children, placement = "up", align = "start", width = 300, class: cls = "",
  }: {
    open?: boolean; trigger: Snippet<[() => void, boolean]>; children: Snippet<[() => void]>;
    placement?: "up" | "down" | "right"; align?: "start" | "end"; width?: number; class?: string;
  } = $props();

  let root: HTMLDivElement | undefined = $state();
  let panel: HTMLDivElement | undefined = $state();
  let pos = $state("");

  const toggle = () => (open = !open);
  const close = () => (open = false);

  function place() {
    if (!root) return;
    const r = root.getBoundingClientRect();
    const vw = window.innerWidth, vh = window.innerHeight, m = 8;
    const w = Math.min(width, vw - 2 * m);
    const s: string[] = [`width:${w}px`];
    if (placement === "right") {
      s.push(`left:${Math.min(r.right + m, vw - w - m)}px`, `bottom:${Math.max(m, vh - r.bottom)}px`, `max-height:${r.bottom - m}px`);
    } else {
      const left = align === "start" ? r.left : r.right - w;
      s.push(`left:${Math.max(m, Math.min(left, vw - w - m))}px`);
      // Open the other way when the panel does not fit and there is more room there.
      const above = r.top - 2 * m, below = vh - r.bottom - 2 * m, need = panel?.scrollHeight ?? 0;
      let dir = placement;
      if (dir === "up" && need > above && below > above) dir = "down";
      else if (dir === "down" && need > below && above > below) dir = "up";
      if (dir === "up") s.push(`bottom:${vh - r.top + m}px`, `max-height:${Math.max(160, above)}px`);
      else s.push(`top:${r.bottom + 6}px`, `max-height:${Math.max(160, below)}px`);
    }
    pos = s.join(";");
  }

  $effect(() => {
    if (!open) return;
    place();
    // Measure again once the panel has rendered, to pick the side with room.
    requestAnimationFrame(place);
    const onMove = () => place();
    window.addEventListener("resize", onMove);
    window.addEventListener("scroll", onMove, true);
    return () => {
      window.removeEventListener("resize", onMove);
      window.removeEventListener("scroll", onMove, true);
    };
  });

  function onDocDown(e: MouseEvent) {
    const target = e.target as Node;
    if (open && root && !root.contains(target) && !panel?.contains(target)) close();
  }
  function onKey(e: KeyboardEvent) {
    if (open && e.key === "Escape") {
      e.stopPropagation();
      close();
    }
  }
</script>

<svelte:document onmousedown={onDocDown} onkeydown={onKey} />

<div class="pop-root {cls}" bind:this={root}>
  {@render trigger(toggle, open)}
</div>
{#if open}
  <div class="pop {placement}" style={pos} bind:this={panel} role="dialog">
    {@render children(close)}
  </div>
{/if}

<style>
  .pop-root { display: inline-flex; min-width: 0; }
  .pop {
    position: fixed; z-index: 60; background: var(--bg-elev); border: 1px solid var(--border); border-radius: 14px;
    box-shadow: var(--shadow-lg); padding: 6px; overflow-y: auto; animation: pop-in .12s ease-out;
  }
  .pop.down { animation-name: pop-down; }
  @keyframes pop-in { from { opacity: 0; transform: translateY(4px) scale(.98); } }
  @keyframes pop-down { from { opacity: 0; transform: translateY(-4px) scale(.98); } }
</style>
