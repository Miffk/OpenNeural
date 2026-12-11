// Thin typed wrappers around Tauri commands.
import { invoke, Channel } from "@tauri-apps/api/core";
import type * as T from "./types";

export const api = {
  bootstrap: () => invoke<T.Bootstrap>("get_bootstrap"),
  saveSettings: (settings: T.Settings) => invoke<T.Bootstrap>("save_settings", { settings }),
  setHfToken: (token: string | null) => invoke<string | null>("set_hf_token", { token }),
  saveTextFile: (path: string, content: string) => invoke<void>("save_text_file", { path, content }),
  allowAsset: (path: string) => invoke<void>("allow_asset", { path }),
  readImageDataUrl: (path: string) => invoke<string>("read_image_data_url", { path }),

  hardware: (refresh = false) => invoke<T.HardwareInfo>("get_hardware", { refresh }),
  liveUsage: () => invoke<T.LiveUsage>("get_live_usage"),

  catalog: () => invoke<T.CatalogView>("get_catalog"),
  hubSearch: (query: string, task: T.SearchTask, sort = "downloads", limit = 40) =>
    invoke<T.HubModel[]>("hub_search", { query, task, sort, limit }),
  hubModel: (repo: string) => invoke<T.RatedDetails>("hub_model", { repo }),

  downloadVariant: (repo: string, variant: string, withMmproj: boolean) => invoke<string>("download_variant", { repo, variant, withMmproj }),
  downloadBundle: (bundleId: string) => invoke<string>("download_bundle", { bundleId }),
  downloadHubFiles: (repo: string, files: { path: string; role: T.ComponentRole | null }[], kind: T.ModelKind, name?: string) =>
    invoke<string>("download_hub_files", { repo, files, kind, name: name ?? null }),
  downloadSpeech: (id: string) => invoke<string>("download_speech", { id }),
  listDownloads: () => invoke<T.DownloadJob[]>("list_downloads"),
  pauseDownload: (id: string) => invoke<void>("pause_download", { id }),
  resumeDownload: (id: string) => invoke<void>("resume_download", { id }),
  cancelDownload: (id: string) => invoke<void>("cancel_download", { id }),
  clearDownloads: () => invoke<void>("clear_downloads"),

  listModels: () => invoke<T.LibraryModel[]>("list_models"),
  importModels: (paths: string[]) => invoke<T.LibraryModel[]>("import_models", { paths }),
  scanModels: () => invoke<T.ScanReport>("scan_models"),
  updateModel: (model: T.LibraryModel) => invoke<void>("update_model", { model }),
  deleteModel: (id: string, deleteFiles: boolean) => invoke<void>("delete_model", { id, deleteFiles }),
  modelFit: (id: string, context?: number) => invoke<T.FitReport>("model_fit", { id, context: context ?? null }),

  enginesStatus: () => invoke<T.EngineStatus[]>("engines_status"),
  installEngine: (kind: T.EngineKind, variant: string | null) => invoke<string>("install_engine", { kind, variant }),
  engineUpdates: () => invoke<T.EngineUpdate[]>("engine_updates"),
  setEnginePath: (kind: T.EngineKind, path: string | null) => invoke<void>("set_engine_path", { kind, path }),
  removeEngine: (kind: T.EngineKind) => invoke<void>("remove_engine", { kind }),

  llmLoad: (modelId: string, context?: number | null, gpuLayers?: number | null) =>
    invoke<T.LlmStatus>("llm_load", { modelId, context: context ?? null, gpuLayers: gpuLayers ?? null }),
  llmUnload: () => invoke<void>("llm_unload"),
  llmStatus: () => invoke<T.LlmStatus | null>("llm_status"),
  llmLogs: () => invoke<string[]>("llm_logs"),
  listChats: () => invoke<T.Chat[]>("list_chats"),
  getMessages: (chatId: string) => invoke<T.ChatMessage[]>("get_messages", { chatId }),
  deleteChat: (chatId: string, deleteFiles = false) => invoke<void>("delete_chat", { chatId, deleteFiles }),
  searchChats: (query: string) => invoke<T.SearchHit[]>("search_chats", { query }),
  updateChat: (chat: T.Chat) => invoke<void>("update_chat", { chat }),
  truncateChat: (chatId: string, fromMessageId: string) => invoke<void>("truncate_chat", { chatId, fromMessageId }),
  chatSend: (
    request: { chatId: string | null; modelId: string; content: string; images: string[]; systemPrompt: string | null; params: T.SamplingParams },
    onEvent: (e: T.ChatEvent) => void,
  ) => {
    const ch = new Channel<T.ChatEvent>();
    ch.onmessage = onEvent;
    return invoke<{ chat: T.Chat; assistant: T.ChatMessage }>("chat_send", { request, onEvent: ch });
  },
  chatStop: () => invoke<void>("chat_stop"),

  generateMedia: (modelId: string, request: T.GenRequest, chatId: string | null, onProgress: (p: T.GenProgress) => void) => {
    const ch = new Channel<T.GenProgress>();
    ch.onmessage = onProgress;
    return invoke<T.SessionReply>("generate_media", { modelId, request, chatId, onProgress: ch });
  },
  cancelGeneration: () => invoke<void>("cancel_generation"),

  transcribe: (modelId: string, audioPath: string, options: T.TranscribeOptions, chatId: string | null, onProgress: (p: number) => void) => {
    const ch = new Channel<number>();
    ch.onmessage = onProgress;
    return invoke<T.SessionReply>("transcribe", { modelId, audioPath, options, chatId, onProgress: ch });
  },
  cancelTranscription: () => invoke<void>("cancel_transcription"),
  renderTranscript: (transcript: T.Transcript, format: string) => invoke<string>("render_transcript", { transcript, format }),

  compareLlms: (
    request: { chatId: string | null; modelIds: string[]; prompt: string; systemPrompt: string | null; params: T.SamplingParams },
    onEvent: (e: T.CompareEvent) => void,
  ) => {
    const ch = new Channel<T.CompareEvent>();
    ch.onmessage = onEvent;
    return invoke<T.SessionReply>("compare_llms", { request, onEvent: ch });
  },
  compareMedia: (request: { chatId: string | null; modelIds: string[]; request: T.GenRequest }, onEvent: (e: T.CompareEvent) => void) => {
    const ch = new Channel<T.CompareEvent>();
    ch.onmessage = onEvent;
    return invoke<T.SessionReply>("compare_media", { request, onEvent: ch });
  },
  cancelCompare: () => invoke<void>("cancel_compare"),
};
