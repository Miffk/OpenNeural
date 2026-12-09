// Light / dark / system theme. The resolved theme is written to <html data-theme>,
// and the native window decorations are asked to follow the same choice.
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ThemeMode } from "./types";

const media = typeof window !== "undefined" ? window.matchMedia("(prefers-color-scheme: dark)") : null;

class ThemeStore {
  mode = $state<ThemeMode>("system");
  resolved = $state<"light" | "dark">(media?.matches ? "dark" : "light");

  constructor() {
    media?.addEventListener("change", () => {
      if (this.mode === "system") this.#apply();
    });
  }

  async set(mode: ThemeMode) {
    this.mode = mode;
    try {
      // null = follow the OS; also makes prefers-color-scheme track the OS again.
      await getCurrentWindow().setTheme(mode === "system" ? null : mode);
    } catch {
      /* not running inside Tauri (e.g. vite preview) */
    }
    this.#apply();
  }

  #apply() {
    this.resolved = this.mode === "system" ? (media?.matches ? "dark" : "light") : this.mode;
    document.documentElement.dataset.theme = this.resolved;
    document.documentElement.style.colorScheme = this.resolved;
  }
}

export const theme = new ThemeStore();
