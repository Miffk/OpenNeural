// Self-update: checks GitHub Releases for a signed update, downloads it and restarts.
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { openUrl } from "@tauri-apps/plugin-opener";
import { errorText } from "./format";

export const RELEASES_URL = "https://github.com/Miffk/OpenNeural/releases/latest";
const AUTO_KEY = "openneural.autoUpdate";
const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;

type State = "idle" | "checking" | "upToDate" | "available" | "downloading" | "installing" | "error";

class Updater {
  state = $state<State>("idle");
  version = $state<string | null>(null);
  notes = $state<string | null>(null);
  downloaded = $state(0);
  total = $state(0);
  error = $state<string | null>(null);
  lastCheck = $state<Date | null>(null);
  auto = $state(localStorage.getItem(AUTO_KEY) !== "0");
  dismissed = $state(false);
  #update: Update | null = null;
  #timer: ReturnType<typeof setInterval> | undefined;

  start() {
    if (!this.auto) return;
    setTimeout(() => this.check(true), 10_000);
    clearInterval(this.#timer);
    this.#timer = setInterval(() => this.check(true), CHECK_EVERY_MS);
  }

  setAuto(on: boolean) {
    this.auto = on;
    localStorage.setItem(AUTO_KEY, on ? "1" : "0");
    if (on) this.start();
    else clearInterval(this.#timer);
  }

  get percent(): number {
    return this.total ? Math.round((this.downloaded / this.total) * 100) : 0;
  }

  async check(silent = false) {
    if (this.state === "checking" || this.state === "downloading" || this.state === "installing") return;
    this.state = "checking";
    this.error = null;
    try {
      const update = await check();
      this.lastCheck = new Date();
      if (update) {
        this.#update = update;
        this.version = update.version;
        this.notes = update.body ?? null;
        this.dismissed = false;
        this.state = "available";
      } else {
        this.state = "upToDate";
      }
    } catch (e) {
      // A failed background check is not worth bothering the user about.
      this.state = silent ? "idle" : "error";
      this.error = errorText(e);
    }
  }

  async install() {
    if (!this.#update) return;
    this.state = "downloading";
    this.downloaded = 0;
    this.total = 0;
    try {
      await this.#update.downloadAndInstall((ev) => {
        if (ev.event === "Started") this.total = ev.data.contentLength ?? 0;
        else if (ev.event === "Progress") this.downloaded += ev.data.chunkLength;
        else if (ev.event === "Finished") this.state = "installing";
      });
      await relaunch();
    } catch (e) {
      this.state = "error";
      this.error = errorText(e);
    }
  }

  /** Fallback for installs that cannot replace themselves (e.g. .deb / .rpm packages). */
  openReleases() {
    openUrl(RELEASES_URL);
  }
}

export const updater = new Updater();
