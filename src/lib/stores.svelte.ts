// Global application state shared by all pages.
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { i18n, t } from "./i18n/index.svelte";
import { theme } from "./theme.svelte";
import { errorText } from "./format";
import type * as T from "./types";

export type Page =
  | "home" | "discover" | "library" | "chat" | "images" | "video" | "speech" | "compare" | "downloads" | "engines" | "settings";

export interface Toast { id: number; kind: "info" | "success" | "error"; text: string }

class AppStore {
  ready = $state(false);
  fatal = $state<string | null>(null);
  boot = $state<T.Bootstrap | null>(null);
  hardware = $state<T.HardwareInfo | null>(null);
  models = $state<T.LibraryModel[]>([]);
  downloads = $state<T.DownloadJob[]>([]);
  engines = $state<T.EngineStatus[]>([]);
  llm = $state<T.LlmStatus | null>(null);
  llmLoading = $state(false);
  historyVersion = $state(0);

  page = $state<Page>("home");
  /** Model to preselect when navigating to a page (e.g. "Chat" button in the library). */
  pageModel = $state<string | null>(null);
  toasts = $state<Toast[]>([]);
  #toastId = 0;

  get settings(): T.Settings | null {
    return this.boot?.settings ?? null;
  }

  get activeDownloads(): number {
    return this.downloads.filter((d) => ["queued", "running", "verifying", "installing"].includes(d.state)).length;
  }

  modelsOf(kind: T.ModelKind): T.LibraryModel[] {
    return this.models.filter((m) => m.kind === kind && !m.missing);
  }

  engine(kind: T.EngineKind): T.EngineStatus | undefined {
    return this.engines.find((e) => e.kind === kind);
  }

  async init() {
    try {
      const boot = await api.bootstrap();
      this.boot = boot;
      i18n.apply(boot.settings.language, boot.systemLanguage);
      await theme.set(boot.settings.theme);
      await Promise.all([
        this.refreshModels(), this.refreshDownloads(), this.refreshEngines(), this.refreshLlm(),
        api.hardware().then((hw) => (this.hardware = hw)),
      ]);
      await listen<T.DownloadJob>("download-progress", (e) => this.#upsertJob(e.payload));
      await listen("library-changed", () => this.refreshModels());
      await listen("engines-changed", () => this.refreshEngines());
      await listen("history-changed", () => this.historyVersion++);
      this.ready = true;
    } catch (e) {
      this.fatal = errorText(e);
    }
  }

  go(page: Page, modelId: string | null = null) {
    this.page = page;
    this.pageModel = modelId;
  }

  #upsertJob(job: T.DownloadJob) {
    const i = this.downloads.findIndex((d) => d.id === job.id);
    if (i >= 0) this.downloads[i] = job;
    else this.downloads = [job, ...this.downloads];
    if (job.state === "failed" && job.error) this.toast("error", `${job.title}: ${job.error}`);
    if (job.state === "completed") this.toast("success", job.title);
  }

  async refreshModels() {
    this.models = await api.listModels();
  }
  async refreshDownloads() {
    this.downloads = await api.listDownloads();
  }
  async refreshEngines() {
    this.engines = await api.enginesStatus();
  }
  async refreshLlm() {
    this.llm = await api.llmStatus();
  }
  async refreshHardware() {
    this.hardware = await api.hardware(true);
  }

  async saveSettings(patch: Partial<T.Settings>, quiet = false) {
    if (!this.boot) return;
    const next = { ...$state.snapshot(this.boot.settings), ...patch } as T.Settings;
    try {
      this.boot = await api.saveSettings(next);
      i18n.apply(this.boot.settings.language);
      if (patch.theme) await theme.set(patch.theme);
      if (!quiet) this.toast("success", t("settings.saved"));
    } catch (e) {
      this.toast("error", errorText(e));
    }
  }

  async loadLlm(modelId: string, context?: number | null, gpuLayers?: number | null) {
    this.llmLoading = true;
    try {
      this.llm = await api.llmLoad(modelId, context, gpuLayers);
      return this.llm;
    } finally {
      this.llmLoading = false;
    }
  }

  async unloadLlm() {
    await api.llmUnload();
    this.llm = null;
  }

  toast(kind: Toast["kind"], text: string, timeout = kind === "error" ? 8000 : 3500) {
    const id = ++this.#toastId;
    this.toasts = [...this.toasts, { id, kind, text }];
    setTimeout(() => this.dismiss(id), timeout);
  }

  dismiss(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  /** Run an async action and show its error as a toast. */
  async attempt<R>(fn: () => Promise<R>): Promise<R | undefined> {
    try {
      return await fn();
    } catch (e) {
      this.toast("error", errorText(e));
      return undefined;
    }
  }
}

export const app = new AppStore();
