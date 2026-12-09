<script lang="ts">
  // Animated placeholder shown while an image or video is generated: a field of dots
  // ripples like noise and gradually "assembles" into the picture as sampling advances.
  // When the engine streams a preview, settled dots take their colour from it.
  import { onMount } from "svelte";

  let {
    width, height, percent, label, detail = "", preview = null, maxHeight = 440,
  }: { width: number; height: number; percent: number; label: string; detail?: string; preview?: string | null; maxHeight?: number } = $props();

  let box: HTMLDivElement | undefined = $state();
  let canvas: HTMLCanvasElement | undefined = $state();
  const aspect = $derived(Math.min(3, Math.max(1 / 3, width / Math.max(1, height))));
  const shown = $derived(Math.max(0, Math.min(100, Math.round(percent))));

  const GAP = 11;
  let cols = 0, rows = 0;
  let colors: Uint8ClampedArray | null = null;
  let display = 0;

  // Colours of the preview, one per dot.
  $effect(() => {
    const src = preview;
    if (!src) return;
    const img = new Image();
    img.onload = () => {
      if (!cols || !rows) return;
      const off = document.createElement("canvas");
      off.width = cols;
      off.height = rows;
      const ctx = off.getContext("2d", { willReadFrequently: true });
      if (!ctx) return;
      ctx.drawImage(img, 0, 0, cols, rows);
      colors = ctx.getImageData(0, 0, cols, rows).data;
    };
    img.src = src;
  });

  function hash(i: number): number {
    let x = Math.imul(i ^ 0x9e3779b9, 0x85ebca6b);
    x ^= x >>> 13;
    x = Math.imul(x, 0xc2b2ae35);
    x ^= x >>> 16;
    return (x >>> 0) / 4294967296;
  }

  function parseColor(value: string, fallback: [number, number, number]): [number, number, number] {
    const m = value.trim().match(/^#([0-9a-f]{6})$/i);
    if (!m) return fallback;
    const n = parseInt(m[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }

  onMount(() => {
    const ctx = canvas!.getContext("2d")!;
    const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
    let w = 0, h = 0, dpr = 1, frame = 0;
    let base: [number, number, number] = [128, 128, 128];
    let accentA: [number, number, number] = [124, 124, 240];
    const accentB: [number, number, number] = [80, 170, 255];

    const readTheme = () => {
      const css = getComputedStyle(box!);
      base = parseColor(css.getPropertyValue("--gen-dot"), base);
      accentA = parseColor(css.getPropertyValue("--accent"), accentA);
    };

    const resize = () => {
      const r = box!.getBoundingClientRect();
      dpr = window.devicePixelRatio || 1;
      w = r.width;
      h = r.height;
      canvas!.width = Math.round(w * dpr);
      canvas!.height = Math.round(h * dpr);
      const c = Math.floor(w / GAP), rr = Math.floor(h / GAP);
      if (c !== cols || rr !== rows) colors = null;
      cols = c;
      rows = rr;
      readTheme();
    };
    const ro = new ResizeObserver(resize);
    ro.observe(box!);
    resize();
    const themeObserver = new MutationObserver(readTheme);
    themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });

    const draw = (now: number) => {
      const time = reduce ? 0 : now / 1000;
      display += (percent - display) * 0.06;
      const p = Math.max(0, Math.min(1, display / 100));
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, w, h);
      const ox = (w - (cols - 1) * GAP) / 2, oy = (h - (rows - 1) * GAP) / 2;
      // A soft light sweeping across the field.
      const sweep = ((time * 0.18) % 1.6) - 0.3;
      for (let y = 0; y < rows; y++) {
        for (let x = 0; x < cols; x++) {
          const i = y * cols + x;
          const cx = ox + x * GAP, cy = oy + y * GAP;
          const wave =
            Math.sin(cx * 0.045 + time * 1.5) * Math.cos(cy * 0.05 - time * 1.1) + Math.sin((cx + cy) * 0.018 + time * 0.7);
          const n = (wave + 2) / 4;
          const glow = Math.max(0, 1 - Math.abs(x / cols - sweep) * 5) * (1 - p) * 0.5;
          // Each dot settles at its own moment, so the picture fills in like a mosaic.
          const settle = Math.max(0, Math.min(1, (p * 1.12 - hash(i)) * 6));
          const r = (0.55 + 1.05 * n + glow) * (1 - settle) + (2.2 + 0.4 * n * (1 - p)) * settle;
          let cr: number, cg: number, cb: number;
          if (colors && settle > 0) {
            const k = i * 4;
            cr = colors[k]; cg = colors[k + 1]; cb = colors[k + 2];
          } else {
            const tmix = Math.min(1, Math.max(0, (x / cols) * 0.7 + n * 0.3));
            cr = accentA[0] + (accentB[0] - accentA[0]) * tmix;
            cg = accentA[1] + (accentB[1] - accentA[1]) * tmix;
            cb = accentA[2] + (accentB[2] - accentA[2]) * tmix;
          }
          const mr = base[0] + (cr - base[0]) * settle, mg = base[1] + (cg - base[1]) * settle, mb = base[2] + (cb - base[2]) * settle;
          const alpha = (0.14 + 0.5 * n + glow) * (1 - settle) + 0.95 * settle;
          ctx.fillStyle = `rgba(${mr | 0},${mg | 0},${mb | 0},${alpha})`;
          ctx.beginPath();
          ctx.arc(cx, cy, r, 0, Math.PI * 2);
          ctx.fill();
        }
      }
      frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(frame);
      ro.disconnect();
      themeObserver.disconnect();
    };
  });
</script>

<div class="gen" bind:this={box} style:aspect-ratio="{aspect}" style:width="min(100%, {Math.round(maxHeight * aspect)}px)" role="progressbar"
  aria-valuemin={0} aria-valuemax={100} aria-valuenow={shown} aria-label={label}>
  {#if preview}<img class="ghost" src={preview} alt="" style:opacity={0.08 + 0.3 * (shown / 100)} />{/if}
  <canvas bind:this={canvas}></canvas>
  <div class="scrim"></div>
  <div class="label"><span class="shimmer">{label}</span>{#if detail}<span class="detail">{detail}</span>{/if}</div>
  <div class="pill">{shown} %</div>
</div>

<style>
  .gen {
    --gen-dot: #6b7280;
    position: relative; border-radius: 18px; overflow: hidden; background: var(--gen-bg, #15171c);
    border: 1px solid var(--border); max-width: 100%;
  }
  :global([data-theme="light"]) .gen { --gen-bg: #eef0f4; --gen-dot: #9aa1ad; }
  :global([data-theme="dark"]) .gen { --gen-bg: #121418; --gen-dot: #5f6672; }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; }
  .ghost { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; filter: blur(22px) saturate(1.2); transform: scale(1.1); transition: opacity .6s; }
  .scrim { position: absolute; inset: 0 0 auto; height: 76px; background: linear-gradient(var(--gen-bg, #15171c) 15%, transparent); pointer-events: none; }
  .label { position: absolute; top: 14px; left: 16px; right: 80px; display: flex; flex-direction: column; gap: 2px; }
  .shimmer {
    font-weight: 600; font-size: 14px; width: fit-content;
    background: linear-gradient(90deg, var(--text-3) 0%, var(--text-3) 35%, var(--text) 50%, var(--text-3) 65%, var(--text-3) 100%);
    background-size: 250% 100%; background-clip: text; -webkit-background-clip: text; color: transparent;
    animation: shimmer 2.4s linear infinite;
  }
  .detail { font-size: 12px; color: var(--text-3); }
  .pill {
    position: absolute; right: 14px; bottom: 14px; padding: 4px 11px; border-radius: 999px; font-size: 13px; font-weight: 600;
    font-variant-numeric: tabular-nums; color: var(--text); background: color-mix(in srgb, var(--bg-elev) 82%, transparent);
    border: 1px solid var(--border); backdrop-filter: blur(6px);
  }
  @keyframes shimmer { from { background-position: 100% 0; } to { background-position: -150% 0; } }
  @media (prefers-reduced-motion: reduce) { .shimmer { animation: none; color: var(--text-2); } }
</style>
