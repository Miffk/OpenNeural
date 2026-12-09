<script lang="ts" module>
  // OpenNeural icon set. One style for every icon: 24×24 grid, 1.75 stroke, round caps and joins.
  // Parts with class "f" get a soft tint of the current color (used by the mode icons).
  // Parts with class "d" are dots (drawn with a thicker stroke).
  const ICONS = {
    plus: `<path d="M12 5v14M5 12h14"/>`,
    search: `<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4 4"/>`,
    models: `<path class="f" d="M12 3.5 20.5 8 12 12.5 3.5 8 12 3.5Z"/><path d="M12 3.5 20.5 8 12 12.5 3.5 8 12 3.5Z"/><path d="m3.5 12 8.5 4.5 8.5-4.5M3.5 16l8.5 4.5 8.5-4.5"/>`,
    chat: `<path class="f" d="M5.5 5h13A2 2 0 0 1 20.5 7v8a2 2 0 0 1-2 2H12l-4.5 3.5V17h-2a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2Z"/><path d="M5.5 5h13A2 2 0 0 1 20.5 7v8a2 2 0 0 1-2 2H12l-4.5 3.5V17h-2a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2Z"/><path d="M8 10h8M8 13h5"/>`,
    image: `<rect class="f" x="3.5" y="4.5" width="17" height="15" rx="3"/><rect x="3.5" y="4.5" width="17" height="15" rx="3"/><circle cx="9" cy="9.75" r="1.75"/><path d="m4 17.5 4.8-4.3 3.4 3 3.3-2.7 4.5 4"/>`,
    video: `<rect class="f" x="3.5" y="5.5" width="12" height="13" rx="3"/><rect x="3.5" y="5.5" width="12" height="13" rx="3"/><path d="m15.5 10.5 5-3v9l-5-3"/><path d="m8 9.5 3.5 2.5L8 14.5Z"/>`,
    speech: `<rect class="f" x="9" y="3.5" width="6" height="11" rx="3"/><rect x="9" y="3.5" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5v3M9 20.5h6"/>`,
    compare: `<rect class="f" x="3.5" y="4.5" width="7.5" height="15" rx="2.5"/><rect x="3.5" y="4.5" width="7.5" height="15" rx="2.5"/><rect x="13" y="4.5" width="7.5" height="15" rx="2.5"/><path d="M6 9h2.5M15.5 9H18M6 12.5h2.5M15.5 12.5h1.5"/>`,
    settings: `<circle cx="12" cy="12" r="2.75"/><path d="M10.4 3.5h3.2l.6 2.3 1.6.9 2.2-.7 1.6 2.8-1.7 1.6v1.8l1.7 1.6-1.6 2.8-2.2-.7-1.6.9-.6 2.3h-3.2l-.6-2.3-1.6-.9-2.2.7-1.6-2.8 1.7-1.6v-1.8L4.6 8.8l1.6-2.8 2.2.7 1.6-.9.4-2.3Z"/>`,
    download: `<path d="M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19.5h14"/>`,
    upload: `<path d="M12 15V4M7.5 8.5 12 4l4.5 4.5M5 19.5h14"/>`,
    send: `<path d="M12 19V5.5M6.5 11 12 5.5l5.5 5.5"/>`,
    stop: `<rect x="6.5" y="6.5" width="11" height="11" rx="2.5"/>`,
    attach: `<path d="m19.5 11.5-7.6 7.6a4.6 4.6 0 0 1-6.5-6.5l8-8a3 3 0 0 1 4.3 4.3l-7.9 7.9a1.5 1.5 0 0 1-2.1-2.1l7.2-7.2"/>`,
    close: `<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>`,
    check: `<path d="m5 12.5 4.5 4.5L19 7.5"/>`,
    "chevron-down": `<path d="m6.5 9.5 5.5 5.5 5.5-5.5"/>`,
    "chevron-right": `<path d="m9.5 6.5 5.5 5.5-5.5 5.5"/>`,
    "chevron-left": `<path d="m14.5 6.5-5.5 5.5 5.5 5.5"/>`,
    trash: `<path d="M4.5 7h15M9.5 7V5.5a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1V7M6.5 7l.8 11.6A1.5 1.5 0 0 0 8.8 20h6.4a1.5 1.5 0 0 0 1.5-1.4L17.5 7M10.5 11v5M13.5 11v5"/>`,
    folder: `<path d="M3.5 7.5a2 2 0 0 1 2-2h3.6l2 2h7.4a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V7.5Z"/>`,
    refresh: `<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3"/><path d="M19.5 4.5v4h-4"/>`,
    reset: `<path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3"/><path d="M4.5 4.5v4h4"/>`,
    copy: `<rect x="8.5" y="8.5" width="11" height="11" rx="2.5"/><path d="M15.5 8.5V6.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2"/>`,
    sparkle: `<path class="f" d="M12 3.5c.7 4.6 2.4 6.3 7 7-4.6.7-6.3 2.4-7 7-.7-4.6-2.4-6.3-7-7 4.6-.7 6.3-2.4 7-7Z"/><path d="M12 3.5c.7 4.6 2.4 6.3 7 7-4.6.7-6.3 2.4-7 7-.7-4.6-2.4-6.3-7-7 4.6-.7 6.3-2.4 7-7Z"/><path d="M18.5 16.5v4M16.5 18.5h4"/>`,
    cpu: `<rect class="f" x="6.5" y="6.5" width="11" height="11" rx="2"/><rect x="6.5" y="6.5" width="11" height="11" rx="2"/><path d="M9.5 3.5v3M14.5 3.5v3M9.5 17.5v3M14.5 17.5v3M3.5 9.5h3M3.5 14.5h3M17.5 9.5h3M17.5 14.5h3"/>`,
    ram: `<rect class="f" x="3.5" y="7" width="17" height="9" rx="2"/><rect x="3.5" y="7" width="17" height="9" rx="2"/><path d="M7.5 10v3M10.5 10v3M13.5 10v3M16.5 10v3M6.5 16v2.5M17.5 16v2.5"/>`,
    gpu: `<rect class="f" x="3.5" y="6" width="17" height="10.5" rx="2"/><rect x="3.5" y="6" width="17" height="10.5" rx="2"/><circle cx="15" cy="11.25" r="2.5"/><path d="M7 9.75h3M7 12.75h3M6.5 16.5V19M10 16.5V19"/>`,
    disk: `<rect class="f" x="3.5" y="13" width="17" height="6.5" rx="2"/><rect x="3.5" y="13" width="17" height="6.5" rx="2"/><path d="M5 13l2.2-6.9a2 2 0 0 1 1.9-1.6h5.8a2 2 0 0 1 1.9 1.6L19 13"/><path class="d" d="M7.5 16.25h.01M10.5 16.25h.01"/>`,
    sun: `<circle cx="12" cy="12" r="3.75"/><path d="M12 3v1.8M12 19.2V21M3 12h1.8M19.2 12H21M5.6 5.6l1.3 1.3M17.1 17.1l1.3 1.3M5.6 18.4l1.3-1.3M17.1 6.9l1.3-1.3"/>`,
    moon: `<path d="M19.5 14.5A7.5 7.5 0 0 1 9.5 4.5a7.5 7.5 0 1 0 10 10Z"/>`,
    monitor: `<rect x="3.5" y="4.5" width="17" height="11.5" rx="2.5"/><path d="M9 20h6M12 16v4"/>`,
    edit: `<path d="m14.5 5.5 4 4M4.5 19.5l1-4.5L15.8 4.7a1.4 1.4 0 0 1 2 0l1.5 1.5a1.4 1.4 0 0 1 0 2L9 18.5l-4.5 1Z"/>`,
    external: `<path d="M13.5 4.5h6v6M19.5 4.5l-8 8M17.5 13.5V18a1.5 1.5 0 0 1-1.5 1.5H6A1.5 1.5 0 0 1 4.5 18V8A1.5 1.5 0 0 1 6 6.5h4.5"/>`,
    info: `<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.5"/><path class="d" d="M12 7.75h.01"/>`,
    warning: `<path d="M10.3 4.6 3.2 17a2 2 0 0 0 1.7 3h14.2a2 2 0 0 0 1.7-3L13.7 4.6a2 2 0 0 0-3.4 0Z"/><path d="M12 9.5v4"/><path class="d" d="M12 16.75h.01"/>`,
    error: `<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V13"/><path class="d" d="M12 16.25h.01"/>`,
    success: `<circle cx="12" cy="12" r="8.5"/><path d="m8.5 12.3 2.4 2.4 4.6-4.9"/>`,
    lock: `<rect x="5" y="10.5" width="14" height="10" rx="2.5"/><path d="M8.5 10.5v-3a3.5 3.5 0 0 1 7 0v3"/>`,
    heart: `<path d="M12 19.5s-7.5-4.3-7.5-9.8A4.2 4.2 0 0 1 12 7.2a4.2 4.2 0 0 1 7.5 2.5c0 5.5-7.5 9.8-7.5 9.8Z"/>`,
    play: `<path d="M8 5.5v13l10.5-6.5L8 5.5Z"/>`,
    pause: `<path d="M8.5 5.5v13M15.5 5.5v13"/>`,
    power: `<path d="M12 3.5v8M7 6.5a7 7 0 1 0 10 0"/>`,
    terminal: `<rect x="3.5" y="4.5" width="17" height="15" rx="3"/><path d="m7.5 9.5 3 2.5-3 2.5M12.5 15h4"/>`,
    sliders: `<path d="M4.5 7.5h9M17.5 7.5h2M4.5 16.5h2M10.5 16.5h9"/><circle cx="15.5" cy="7.5" r="2"/><circle cx="8.5" cy="16.5" r="2"/>`,
    thinking: `<path d="M9 17.5h6M10 20.5h4M8.2 14.5a6 6 0 1 1 7.6 0c-.8.7-1.3 1.6-1.3 2.5v.5h-5V17c0-.9-.5-1.8-1.3-2.5Z"/>`,
    dice: `<rect x="4.5" y="4.5" width="15" height="15" rx="3.5"/><path class="d" d="M9 9h.01M15 15h.01M15 9h.01M9 15h.01M12 12h.01"/>`,
    "image-add": `<path d="M20.5 12v4.5a3 3 0 0 1-3 3h-11a3 3 0 0 1-3-3v-9a3 3 0 0 1 3-3H12"/><path d="m4 17.5 4.8-4.3 3.4 3 3.3-2.7 4.5 4M18 3.5v6M15 6.5h6"/>`,
    "file-audio": `<path d="M14 3.5H7.5a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V8L14 3.5Z"/><path d="M14 3.5V8h4.5M9 12.5v3M12 11v6M15 13v2"/>`,
    key: `<circle cx="8" cy="15" r="3.5"/><path d="m10.5 12.5 8-8M16 7l2.5 2.5M13.5 9.5l2 2"/>`,
    logout: `<path d="M9.5 19.5H6.5a2 2 0 0 1-2-2v-11a2 2 0 0 1 2-2h3M15 16l4-4-4-4M19 12H9.5"/>`,
    update: `<path d="M19.5 12a7.5 7.5 0 0 1-13.1 5M4.5 12a7.5 7.5 0 0 1 13.1-5"/><path d="M17.8 3.5v3.7h-3.7M6.2 20.5v-3.7h3.7"/>`,
    sidebar: `<rect x="3.5" y="4.5" width="17" height="15" rx="3"/><path d="M9.5 4.5v15"/>`,
    more: `<path class="d" d="M6 12h.01M12 12h.01M18 12h.01"/>`,
    loader: `<path d="M12 3.5a8.5 8.5 0 1 0 8.5 8.5"/>`,
    globe: `<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.3 2.4 3.4 5.2 3.4 8.5s-1.1 6.1-3.4 8.5c-2.3-2.4-3.4-5.2-3.4-8.5s1.1-6.1 3.4-8.5Z"/>`,
    palette: `<path d="M12 3.5a8.5 8.5 0 1 0 0 17c1 0 1.7-.8 1.7-1.7 0-.5-.2-.9-.5-1.2-.3-.3-.5-.7-.5-1.2 0-.9.8-1.7 1.7-1.7h2a4.1 4.1 0 0 0 4.1-4.1c0-3.9-3.8-7.1-8.5-7.1Z"/><path class="d" d="M7.5 12h.01M9.5 8h.01M14.5 8h.01"/>`,
    gauge: `<path d="M4.5 17a7.5 7.5 0 1 1 15 0"/><path d="m12 17 3.5-5"/><path class="d" d="M12 17h.01"/>`,
    cloud: `<path d="M7 18.5a4 4 0 0 1-.5-8 5.5 5.5 0 0 1 10.7-1.4A4.5 4.5 0 0 1 17 18.5H7Z"/>`,
    grid: `<rect x="4" y="4" width="6.5" height="6.5" rx="1.75"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="1.75"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="1.75"/><rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.75"/>`,
    eye: `<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12Z"/><circle cx="12" cy="12" r="2.75"/>`,
    clock: `<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>`,
    box: `<path d="M12 3.5 19.5 7.5v9L12 20.5 4.5 16.5v-9L12 3.5Z"/><path d="M4.5 7.5 12 11.5l7.5-4M12 11.5v9"/>`,
    "arrow-down": `<path d="M12 5v14M6 13l6 6 6-6"/>`,
    filter: `<path d="M4.5 6h15M7.5 12h9M10.5 18h3"/>`,
    pin: `<path d="M12 21s-6.5-5.6-6.5-11a6.5 6.5 0 0 1 13 0c0 5.4-6.5 11-6.5 11Z"/><circle cx="12" cy="10" r="2.25"/>`,
  } as const;

  export type IconName = keyof typeof ICONS;
  export const iconNames = Object.keys(ICONS) as IconName[];
  export function iconSvg(name: IconName): string {
    return ICONS[name];
  }
</script>

<script lang="ts">
  let { name, size = 18, class: cls = "", spin = false, title }: {
    name: IconName; size?: number; class?: string; spin?: boolean; title?: string;
  } = $props();
</script>

<svg
  class="icon {cls}"
  class:spin={spin || name === "loader"}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.75"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden={title ? undefined : "true"}
  role={title ? "img" : undefined}
>
  {#if title}<title>{title}</title>{/if}
  {@html ICONS[name]}
</svg>

<style>
  .icon { flex-shrink: 0; display: inline-block; vertical-align: middle; }
  .icon :global(.f) { fill: currentColor; fill-opacity: .14; stroke: none; }
  .icon :global(.d) { stroke-width: 2.6; }
</style>
