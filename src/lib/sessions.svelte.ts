// Sessions: every chat, image, video, transcription and comparison is a session
// with its own thread. This store keeps the list, the open thread, the runs in
// progress (so navigating away never loses a stream) and the composer settings.
import { api } from "./api";
import { app } from "./stores.svelte";
import { t } from "./i18n/index.svelte";
import { errorText } from "./format";
import type * as T from "./types";

export type CompareKind = "llm" | "image";

export interface Lane {
  modelId: string; name: string; status: "waiting" | "loading" | "running" | "done" | "error";
  text: string; progress: T.GenProgress | null; result: T.CompareResult | null; error: string | null; loadSecs: number | null;
}

/** A turn that is being produced right now. */
export interface Run {
  sessionId: string;
  kind: T.SessionKind;
  user: T.ChatMessage;
  text: string;
  reasoning: string;
  loadingModel: boolean;
  progress: T.GenProgress | null;
  preview: string | null;
  percent: number;
  width: number;
  height: number;
  count: number;
  lanes: Lane[];
  compareKind: CompareKind;
  startedAt: number;
}

export interface GenPrefs {
  width: number; height: number; steps: number; cfg: number; seed: number; sampler: string; negative: string;
  batch: number; strength: number; frames: number; fps: number; flowShift: number | null;
  offload: boolean; vaeTiling: boolean; flashAttn: boolean; extraFlags: string[];
  /** Edits: put back the pixels of the reference that the edit did not mean to change. */
  snapback: boolean;
  /** Rewrite the prompt into a detailed caption with the pipeline's own text encoder first. */
  magicPrompt: boolean;
}

export interface Prefs {
  kind: T.SessionKind;
  models: Partial<Record<T.SessionKind, string>>;
  compareKind: CompareKind;
  compareModels: Partial<Record<CompareKind, string[]>>;
  temperature: number | null;
  systemPrompt: string;
  image: GenPrefs;
  video: GenPrefs;
  compareImage: GenPrefs;
  speech: { language: string; translate: boolean; useGpu: boolean };
  /** Model whose recommended settings were last applied, per mode. */
  defaultsFor: Partial<Record<"image" | "video", string>>;
}

/** `refs` are the reference images of an edit (models that take `--ref-image`). */
export interface Draft { text: string; images: string[]; file: string | null; refs: string[] }

const PREFS_KEY = "openneural.prefs";

function genDefaults(video: boolean): GenPrefs {
  return {
    width: video ? 832 : 512, height: video ? 480 : 512, steps: 20, cfg: video ? 6 : 7, seed: -1, sampler: "", negative: "",
    batch: 1, strength: 0.75, frames: 33, fps: 16, flowShift: null, offload: false, vaeTiling: false, flashAttn: false, extraFlags: [],
    snapback: true, magicPrompt: false,
  };
}

function loadPrefs(): Prefs {
  const base: Prefs = {
    kind: "chat", models: {}, compareKind: "llm", compareModels: {}, temperature: null, systemPrompt: "",
    image: genDefaults(false), video: genDefaults(true), compareImage: { ...genDefaults(false), seed: 42 },
    speech: { language: "auto", translate: false, useGpu: true }, defaultsFor: {},
  };
  try {
    const saved = JSON.parse(localStorage.getItem(PREFS_KEY) ?? "{}");
    return {
      ...base, ...saved,
      image: { ...base.image, ...saved.image }, video: { ...base.video, ...saved.video },
      compareImage: { ...base.compareImage, ...saved.compareImage }, speech: { ...base.speech, ...saved.speech },
    };
  } catch {
    return base;
  }
}

export const MODEL_KIND: Record<T.SessionKind, T.ModelKind> = {
  chat: "llm", image: "image", video: "video", speech: "speech", compare: "llm",
};
export const ENGINE_OF: Record<T.SessionKind, T.EngineKind> = {
  chat: "llama", image: "diffusion", video: "diffusion", speech: "whisper", compare: "llama",
};

const newId = () => crypto.randomUUID();
const emptyDraft = (): Draft => ({ text: "", images: [], file: null, refs: [] });
const EMPTY_DRAFT: Draft = emptyDraft();
/** Models that edit from reference images rather than denoising a start image. */
const REFERENCE_EDIT = /ideogram|kontext|qwen.?image.?edit|flux.?2/i;
const isCancel = (e: unknown) => /cancel/i.test(errorText(e));

class SessionStore {
  list = $state<T.Chat[]>([]);
  currentId = $state<string>(newId());
  threads = $state<Record<string, T.ChatMessage[]>>({});
  runs = $state<Record<string, Run>>({});
  drafts = $state<Record<string, Draft>>({});
  prefs = $state<Prefs>(loadPrefs());

  get current(): T.Chat | undefined {
    return this.list.find((c) => c.id === this.currentId);
  }

  /** Kind of the open session: fixed once it has a turn, otherwise the user's choice. */
  get kind(): T.SessionKind {
    return this.current?.kind ?? this.runs[this.currentId]?.kind ?? this.prefs.kind;
  }

  get thread(): T.ChatMessage[] {
    return this.threads[this.currentId] ?? [];
  }

  get draft(): Draft {
    return this.drafts[this.currentId] ?? EMPTY_DRAFT;
  }

  constructor() {
    this.drafts[this.currentId] = emptyDraft();
  }

  #setCurrent(id: string) {
    this.currentId = id;
    this.drafts[id] ??= emptyDraft();
  }

  /** Model chosen for a kind in the open session (its own model, else the last one used). */
  modelFor(kind: T.SessionKind): string | null {
    const own = this.current?.kind === kind ? this.current.modelId : null;
    const candidates = [own, this.prefs.models[kind], kind === "chat" ? app.llm?.modelId : null];
    const available = app.modelsOf(MODEL_KIND[kind]);
    for (const id of candidates) if (id && available.some((m) => m.id === id)) return id;
    return available[0]?.id ?? null;
  }

  setModel(kind: T.SessionKind, id: string) {
    this.prefs.models[kind] = id;
    if (kind === "image" || kind === "video") this.applyModelDefaults(kind, id);
    this.savePrefs();
  }

  compareModels(): string[] {
    const kind = this.prefs.compareKind;
    const available = app.modelsOf(kind === "llm" ? "llm" : "image").map((m) => m.id);
    return (this.prefs.compareModels[kind] ?? []).filter((id) => available.includes(id));
  }

  toggleCompareModel(id: string) {
    const kind = this.prefs.compareKind;
    const cur = this.compareModels();
    this.prefs.compareModels[kind] = cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id];
    this.savePrefs();
  }

  /** Apply a model's recommended generation settings and the memory flags the recommender suggests. */
  async applyModelDefaults(kind: "image" | "video", id: string) {
    const m = app.models.find((x) => x.id === id);
    if (!m) return;
    this.prefs.defaultsFor[kind] = id;
    const d = m.pipeline?.defaults ?? {};
    const base = genDefaults(kind === "video");
    const flags = d.flags ?? [];
    const known = ["--offload-to-cpu", "--vae-tiling", "--diffusion-fa"];
    const p: GenPrefs = {
      ...this.prefs[kind],
      width: d.width ?? base.width, height: d.height ?? base.height, steps: d.steps ?? base.steps, cfg: d.cfgScale ?? base.cfg,
      sampler: d.sampler ?? "", negative: d.negativePrompt ?? "", frames: d.frames ?? base.frames, fps: d.fps ?? base.fps,
      flowShift: d.flowShift ?? null, extraFlags: flags.filter((f) => !known.includes(f)),
      offload: flags.includes("--offload-to-cpu"), vaeTiling: flags.includes("--vae-tiling"), flashAttn: flags.includes("--diffusion-fa"),
    };
    try {
      const fit = await api.modelFit(id);
      if (fit.flags.includes("--offload-to-cpu")) p.offload = true;
      if (fit.flags.includes("--vae-tiling")) p.vaeTiling = true;
    } catch {
      /* keep the model's own defaults */
    }
    this.prefs[kind] = p;
    this.savePrefs();
  }

  setKind(kind: T.SessionKind) {
    if (this.current) return;
    this.prefs.kind = kind;
    this.savePrefs();
  }

  savePrefs() {
    localStorage.setItem(PREFS_KEY, JSON.stringify($state.snapshot(this.prefs)));
  }

  async refresh() {
    this.list = await api.listChats();
  }

  /** Start a fresh, empty session (the "Create" screen). */
  create(kind?: T.SessionKind) {
    const empty = !this.current && !this.runs[this.currentId];
    if (!empty) this.#setCurrent(newId());
    if (kind) this.setKind(kind);
    app.view = "session";
  }

  async open(id: string) {
    this.#setCurrent(id);
    app.view = "session";
    await this.loadThread(id);
    // A comparison continues with the models it was started with.
    if (this.current?.kind === "compare") {
      const last = [...(this.threads[id] ?? [])].reverse().find((m) => m.role === "user" && m.stats?.modelIds);
      if (last) {
        const kind: CompareKind = last.stats.mode === "image" ? "image" : "llm";
        this.prefs.compareKind = kind;
        this.prefs.compareModels[kind] = last.stats.modelIds;
      }
    }
  }

  async loadThread(id: string) {
    try {
      this.threads[id] = await api.getMessages(id);
    } catch {
      this.threads[id] = [];
    }
  }

  async rename(chat: T.Chat, title: string) {
    const trimmed = title.trim();
    if (!trimmed || trimmed === chat.title) return;
    await app.attempt(() => api.updateChat({ ...$state.snapshot(chat), title: trimmed }));
    await this.refresh();
  }

  async setSystemPrompt(prompt: string) {
    const chat = this.current;
    if (!chat) {
      this.prefs.systemPrompt = prompt;
      this.savePrefs();
      return;
    }
    await app.attempt(() => api.updateChat({ ...$state.snapshot(chat), systemPrompt: prompt.trim() || null }));
    await this.refresh();
  }

  async remove(id: string, deleteFiles = false) {
    if (this.runs[id]) return;
    await app.attempt(() => api.deleteChat(id, deleteFiles));
    delete this.threads[id];
    if (this.currentId === id) this.#setCurrent(newId());
    await this.refresh();
  }

  /** True when the engine a kind needs is busy with another run. */
  engineBusy(kind: T.SessionKind): boolean {
    const engine = this.#engine(kind, this.prefs.compareKind);
    return Object.values(this.runs).some((r) => this.#engine(r.kind, r.compareKind) === engine);
  }

  #engine(kind: T.SessionKind, compareKind: CompareKind): T.EngineKind {
    return kind === "compare" ? (compareKind === "llm" ? "llama" : "diffusion") : ENGINE_OF[kind];
  }

  #pendingUser(sessionId: string, content: string, extra: Partial<T.ChatMessage> = {}): T.ChatMessage {
    return {
      id: "pending", chatId: sessionId, role: "user", content, images: [], stats: null, files: [], outputs: [],
      createdAt: new Date().toISOString(), ...extra,
    };
  }

  #start(sessionId: string, kind: T.SessionKind, user: T.ChatMessage, extra: Partial<Run> = {}): Run {
    this.runs[sessionId] = {
      sessionId, kind, user, text: "", reasoning: "", loadingModel: false, progress: null, preview: null, percent: 0,
      width: 1, height: 1, count: 1, lanes: [], compareKind: this.prefs.compareKind, startedAt: Date.now(), ...extra,
    };
    return this.runs[sessionId];
  }

  async #finish(sessionId: string) {
    await this.loadThread(sessionId);
    delete this.runs[sessionId];
    await this.refresh();
  }

  async stop(sessionId: string) {
    const run = this.runs[sessionId];
    if (!run) return;
    if (run.kind === "chat") await api.chatStop();
    else if (run.kind === "image" || run.kind === "video") await api.cancelGeneration();
    else if (run.kind === "speech") await api.cancelTranscription();
    else await api.cancelCompare();
  }

  /** Send what is in the composer of the open session. */
  async submit() {
    const id = this.currentId;
    const draft = this.draft;
    const kind = this.kind;
    if (this.runs[id]) return;
    if (kind === "chat") {
      const model = this.modelFor("chat");
      if (!model || (!draft.text.trim() && !draft.images.length)) return;
      const text = draft.text.trim(), images = [...draft.images];
      this.drafts[id] = emptyDraft();
      await this.sendChat(id, model, text, images);
    } else if (kind === "image" || kind === "video") {
      const model = this.modelFor(kind);
      if (!model || !draft.text.trim()) return;
      const text = draft.text.trim();
      const refs = kind === "image" && this.editMode(model) === "reference" ? [...draft.refs] : [];
      const init = refs.length ? null : draft.file;
      this.drafts[id] = { ...emptyDraft(), file: draft.file, refs: [...draft.refs] };
      await this.generate(id, kind, model, text, init, undefined, refs);
    } else if (kind === "speech") {
      const model = this.modelFor("speech");
      if (!model || !draft.file) return;
      const file = draft.file;
      this.drafts[id] = emptyDraft();
      await this.transcribe(id, model, file);
    } else {
      const ids = this.compareModels();
      if (ids.length < 2 || !draft.text.trim()) return;
      const text = draft.text.trim();
      this.drafts[id] = emptyDraft();
      await this.compare(id, ids, text);
    }
  }

  async sendChat(sessionId: string, modelId: string, content: string, images: string[], regenerate = false) {
    const model = app.models.find((m) => m.id === modelId);
    const user = this.#pendingUser(sessionId, content, { images });
    const run = this.#start(sessionId, "chat", user, { loadingModel: app.llm?.modelId !== modelId });
    let sent = false;
    try {
      if (app.llm?.modelId !== modelId) {
        await app.loadLlm(modelId, model?.settings.context, model?.settings.gpuLayers);
        run.loadingModel = false;
      }
      sent = true;
      const systemPrompt = (this.current?.id === sessionId ? this.current.systemPrompt : this.prefs.systemPrompt) || model?.settings.systemPrompt || null;
      await api.chatSend(
        {
          chatId: sessionId, modelId, content: regenerate ? "" : content, images: regenerate ? [] : images,
          systemPrompt: systemPrompt?.trim() || null, params: { temperature: this.prefs.temperature ?? model?.settings.temperature ?? null },
        },
        (e) => {
          const r = this.runs[sessionId];
          if (!r) return;
          if (e.type === "token") r.text += e.text;
          else if (e.type === "reasoning") r.reasoning += e.text;
        },
      );
    } catch (e) {
      // The model never got the message: give the text back so it is not lost.
      if (!sent && !regenerate && !this.drafts[sessionId]?.text) this.drafts[sessionId] = { ...emptyDraft(), text: content, images };
      if (!isCancel(e)) {
        await this.loadThread(sessionId);
        // A failure stored in the thread is shown there; anything else as a toast.
        const last = this.threads[sessionId]?.at(-1);
        if (!(last?.role === "assistant" && last.stats?.error)) app.toast("error", errorText(e));
      }
    } finally {
      await this.#finish(sessionId);
    }
  }

  async regenerate(sessionId: string) {
    const msgs = this.threads[sessionId] ?? [];
    const last = msgs[msgs.length - 1];
    const chat = this.list.find((c) => c.id === sessionId);
    if (!last || last.role !== "assistant" || !chat || this.runs[sessionId]) return;
    const model = this.modelFor("chat");
    if (!model) return;
    await app.attempt(() => api.truncateChat(sessionId, last.id));
    this.threads[sessionId] = msgs.slice(0, -1);
    await this.sendChat(sessionId, model, "", [], true);
  }

  /** How a model uses an attached picture: as references to edit, or as a start image to denoise. */
  editMode(modelId: string | null | undefined): "reference" | "init" {
    const m = app.models.find((x) => x.id === modelId);
    if (!m) return "init";
    const set = m.pipeline?.defaults?.editMode;
    if (set === "reference" || set === "init") return set;
    return REFERENCE_EDIT.test(`${m.name} ${m.path}`) ? "reference" : "init";
  }

  /** The model can expand prompts itself: its pipeline has an LLM text encoder. */
  hasMagicPrompt(modelId: string | null | undefined): boolean {
    return !!app.models.find((x) => x.id === modelId)?.pipeline?.components.llm;
  }

  buildRequest(mode: T.GenMode, p: GenPrefs, prompt: string, initImage: string | null, refs: string[] = []): T.GenRequest {
    const flags = [...p.extraFlags];
    if (p.offload) flags.push("--offload-to-cpu");
    if (p.vaeTiling) flags.push("--vae-tiling");
    if (p.flashAttn) flags.push("--diffusion-fa");
    return {
      mode, prompt, negativePrompt: p.negative, width: p.width, height: p.height, steps: p.steps, cfgScale: p.cfg, seed: p.seed,
      sampler: p.sampler || null, batch: mode === "video" ? 1 : p.batch, initImage, strength: initImage ? p.strength : null,
      frames: mode === "video" ? p.frames : null, fps: mode === "video" ? p.fps : null, flowShift: mode === "video" ? p.flowShift : null, flags,
      refImages: refs, fitReference: refs.length > 0, snapback: refs.length > 0 && p.snapback, magicPrompt: mode === "image" && p.magicPrompt,
    };
  }

  async generate(
    sessionId: string, mode: T.GenMode, modelId: string, prompt: string, initImage: string | null, override?: Partial<T.GenRequest>, refs: string[] = [],
  ) {
    const req = { ...this.buildRequest(mode, $state.snapshot(this.prefs[mode]) as GenPrefs, prompt, initImage, refs), ...override };
    req.magicPrompt = !!req.magicPrompt && this.hasMagicPrompt(modelId);
    const files = [...(req.initImage ? [req.initImage] : []), ...(req.refImages ?? [])];
    const user = this.#pendingUser(sessionId, prompt, { files, stats: { request: req } });
    this.#start(sessionId, mode, user, {
      width: req.width, height: req.height, count: req.batch,
      progress: { stage: req.magicPrompt ? "prompt" : "loading", step: 0, total: 0, speed: null },
    });
    if (app.llm) app.toast("info", t("gen.llmUnloaded"));
    try {
      await api.generateMedia(modelId, req, sessionId, (p) => {
        const r = this.runs[sessionId];
        if (!r) return;
        if (p.preview) r.preview = p.preview;
        else r.progress = p;
        r.percent = Math.max(r.percent, genPercent(r.progress));
      });
      app.llm = null;
    } catch (e) {
      if (!isCancel(e)) app.toast("error", errorText(e));
    } finally {
      await this.#finish(sessionId);
    }
  }

  async transcribe(sessionId: string, modelId: string, file: string) {
    const s = this.prefs.speech;
    const user = this.#pendingUser(sessionId, file.split(/[\\/]/).pop() ?? file, { files: [file] });
    this.#start(sessionId, "speech", user);
    try {
      await api.transcribe(
        modelId, file, { language: s.language === "auto" ? "" : s.language, translate: s.translate, threads: 0, useGpu: s.useGpu }, sessionId,
        (p) => {
          const r = this.runs[sessionId];
          if (r) r.percent = p;
        },
      );
    } catch (e) {
      if (!isCancel(e)) app.toast("error", errorText(e));
    } finally {
      await this.#finish(sessionId);
    }
  }

  async compare(sessionId: string, modelIds: string[], prompt: string) {
    const kind = this.prefs.compareKind;
    const user = this.#pendingUser(sessionId, prompt, { stats: { mode: kind, modelIds } });
    const p = $state.snapshot(this.prefs.compareImage) as GenPrefs;
    const run = this.#start(sessionId, "compare", user, {
      compareKind: kind, width: p.width, height: p.height,
      lanes: modelIds.map((id) => ({
        modelId: id, name: app.models.find((m) => m.id === id)?.name ?? id, status: "waiting",
        text: "", progress: null, result: null, error: null, loadSecs: null,
      })),
    });
    const onEvent = (e: T.CompareEvent) => {
      const lane = this.runs[sessionId]?.lanes[e.index];
      if (!lane) return;
      switch (e.type) {
        case "loading": lane.status = "loading"; break;
        case "loaded": lane.status = "running"; lane.loadSecs = e.loadSecs; break;
        case "token": lane.status = "running"; lane.text += e.text; break;
        case "progress": lane.status = "running"; if (!e.progress.preview) lane.progress = e.progress; break;
        case "done": lane.status = e.result.error ? "error" : "done"; lane.result = e.result; lane.error = e.result.error; break;
        case "error": lane.status = "error"; lane.error = e.message; break;
      }
    };
    void run;
    try {
      if (kind === "llm") {
        await api.compareLlms({ chatId: sessionId, modelIds, prompt, systemPrompt: this.prefs.systemPrompt.trim() || null, params: {} }, onEvent);
      } else {
        await api.compareMedia({ chatId: sessionId, modelIds, request: { ...this.buildRequest("image", p, prompt, null), magicPrompt: false } }, onEvent);
      }
      await app.refreshLlm();
    } catch (e) {
      if (!isCancel(e)) app.toast("error", errorText(e));
    } finally {
      await this.#finish(sessionId);
    }
  }
}

/** Lanes rebuilt from the stored results of a finished comparison. */
export function lanesFromResults(results: T.CompareResult[]): Lane[] {
  return results.map((r) => ({
    modelId: r.modelId, name: r.modelName, status: r.error ? "error" : "done", text: r.output, progress: null,
    result: r, error: r.error, loadSecs: r.loadSecs,
  }));
}

/** Overall progress of an image/video generation, 0–100. */
export function genPercent(p: T.GenProgress | null): number {
  if (!p) return 0;
  switch (p.stage) {
    case "loading": return p.total ? Math.round((4 * p.step) / p.total) : 2;
    case "sampling": return p.total ? 5 + Math.round((85 * p.step) / p.total) : 5;
    case "decoding": return 93;
    case "saving": return 98;
    default: return 0;
  }
}

export const sessions = new SessionStore();
