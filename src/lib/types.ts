// Types mirroring the Rust backend (serde camelCase).

export type ThemeMode = "system" | "light" | "dark";
export type EngineKind = "llama" | "whisper" | "diffusion";
export type ModelKind = "llm" | "image" | "video" | "speech" | "component";
export type ComponentRole =
  | "model" | "diffusion_model" | "high_noise_diffusion_model" | "vae" | "clip_l" | "clip_g"
  | "t5xxl" | "llm" | "clip_vision" | "mmproj";
export type FitLevel = "tooLarge" | "cpuOnly" | "partial" | "fullGpu";
export type SearchTask = "llm" | "image" | "video" | "speech" | "any";

export interface EngineInstall {
  variant: string;
  version: string;
  dir: string;
  executable: string;
  installedAt: string;
}

export interface Settings {
  language: string | null;
  theme: ThemeMode;
  modelsDir: string | null;
  outputsDir: string | null;
  scanDirs: string[];
  scanKnownApps: boolean;
  maxParallelDownloads: number;
  defaultContext: number;
  threads: number | null;
  vramReserveMb: number;
  ramReserveMb: number;
  hfEndpoint: string | null;
  engines: Partial<Record<EngineKind, EngineInstall>>;
  customEnginePaths: Partial<Record<EngineKind, string>>;
}

export interface Bootstrap {
  settings: Settings;
  systemLanguage: string;
  version: string;
  dataDir: string;
  modelsDir: string;
  outputsDir: string;
  hasToken: boolean;
  os: string;
}

export interface GpuInfo {
  name: string;
  vendor: "nvidia" | "amd" | "intel" | "apple" | "other";
  kind: "discrete" | "integrated" | "virtual" | "unknown";
  vramTotal: number;
  vramFree: number | null;
  driverVersion: string | null;
  cudaVersion: [number, number] | null;
  supportsCuda: boolean;
  supportsVulkan: boolean;
  bandwidthGbps: number | null;
  source: string;
}

export interface HardwareInfo {
  os: string;
  osVersion: string;
  arch: string;
  hostname: string;
  cpu: { brand: string; vendor: string; physicalCores: number; logicalCores: number; frequencyMhz: number; features: string[] };
  memory: { total: number; available: number; swapTotal: number };
  gpus: GpuInfo[];
  modelsDisk: { mountPoint: string; total: number; available: number } | null;
  vulkanAvailable: boolean;
  ramBandwidthGbps: number;
}

export interface LiveUsage {
  ramTotal: number;
  ramUsed: number;
  cpuPercent: number;
  gpus: { name: string; vramTotal: number; vramUsed: number | null; utilization: number | null; temperature: number | null }[];
}

export interface FitReport {
  fit: FitLevel;
  weightsBytes: number;
  kvBytes: number;
  overheadBytes: number;
  requiredBytes: number;
  gpuLayers: number | null;
  totalLayers: number | null;
  gpuName: string | null;
  gpuFraction: number;
  estTokensPerSec: number | null;
  flags: string[];
  notes: string[];
}

export interface LocalizedText { en: string; ru?: string | null }

export interface CatalogLlm { id: string; name: string; repo: string; params: number; q4Size: number; context: number; tags: string[]; desc: LocalizedText }
export interface BundleFile { repo: string; path: string; size: number; role: ComponentRole }
export interface GenDefaults {
  steps?: number | null; cfgScale?: number | null; width?: number | null; height?: number | null; sampler?: string | null;
  frames?: number | null; fps?: number | null; flowShift?: number | null; negativePrompt?: string | null; flags?: string[];
  editMode?: "init" | "reference" | null;
}
export interface CatalogBundle { id: string; kind: ModelKind; name: string; tags: string[]; desc: LocalizedText; files: BundleFile[]; defaults: GenDefaults }
export interface CatalogSpeech { id: string; name: string; repo: string; path: string; size: number; desc: LocalizedText }
export interface Rated<T> { item: T; fit: FitReport; recommended: boolean; installed: boolean }
export interface CatalogView { llm: Rated<CatalogLlm>[]; image: Rated<CatalogBundle>[]; video: Rated<CatalogBundle>[]; speech: Rated<CatalogSpeech>[] }

export interface HubModel { id: string; author: string | null; downloads: number; likes: number; pipelineTag: string | null; tags: string[]; lastModified: string | null; gated: boolean; libraryName: string | null }
export interface HubFile { path: string; size: number; sha256: string | null }
export interface GgufVariant { name: string; quant: string | null; bits: number; size: number; files: HubFile[] }
export interface GgufMeta {
  architecture: string | null; name: string | null; sizeLabel: string | null; blockCount: number | null; contextLength: number | null;
  embeddingLength: number | null; headCount: number | null; headCountKv: number | null; expertCount: number | null; expertUsedCount: number | null;
  fileType: number | null; tensorCount: number; truncated: boolean;
}
export interface HubDetails {
  model: HubModel; license: string | null; gguf: { architecture: string | null; contextLength: number | null; totalParams: number | null } | null;
  files: HubFile[]; variants: GgufVariant[]; mmproj: HubFile[]; suggestedKind: ModelKind; description: string | null;
}
export interface RatedDetails { details: HubDetails; reports: FitReport[]; recommended: number | null; meta: GgufMeta | null; bundleFit: FitReport | null }

export type JobState = "queued" | "running" | "paused" | "verifying" | "installing" | "completed" | "failed" | "cancelled";
export interface DownloadJob {
  id: string; title: string; category: "model" | "engine"; state: JobState; total: number; done: number; speed: number;
  etaSecs: number | null; files: { name: string; size: number; done: number }[]; error: string | null; createdAt: string; resultId: string | null;
}

export interface ModelSettings { context?: number | null; gpuLayers?: number | null; temperature?: number | null; topP?: number | null; systemPrompt?: string | null; extraArgs?: string | null }
export interface Pipeline { components: Partial<Record<ComponentRole, string>>; defaults: GenDefaults }
export interface LibraryModel {
  id: string; name: string; kind: ModelKind; format: string; path: string; extraFiles: string[]; mmproj: string | null; size: number;
  source: string; repo: string | null; quant: string | null; params: number | null; gguf: GgufMeta | null; role: ComponentRole | null;
  pipeline: Pipeline | null; settings: ModelSettings; managed: boolean; addedAt: string; lastUsedAt: string | null; missing: boolean;
}
export interface ScanReport { added: number; skipped: number; errors: string[] }

export interface VariantSpec { id: string; backend: "cuda" | "vulkan" | "rocm" | "cpu" }
export interface EngineStatus {
  kind: EngineKind; executable: string | null; source: "custom" | "installed" | "path" | null; install: EngineInstall | null;
  recommendedVariant: string | null; variants: VariantSpec[];
}

export interface EngineUpdate { kind: EngineKind; variant: string; installed: string; latest: string }

export interface LoadOptions { context: number; gpuLayers: number; threads: number; extraArgs: string | null; useMmproj: boolean }
export interface LlmStatus { modelId: string; modelName: string; options: LoadOptions; port: number; loadSecs: number; vision: boolean }
export interface GenStats { promptTokens: number | null; completionTokens: number; tokensPerSec: number | null; promptTokensPerSec: number | null; ttftMs: number | null; totalMs: number }
export type ChatEvent =
  | { type: "token"; text: string }
  | { type: "reasoning"; text: string }
  | { type: "done"; content: string; reasoning: string; stats: GenStats }
  | { type: "error"; message: string };
export type SessionKind = "chat" | "image" | "video" | "speech" | "compare";
export interface Chat { id: string; kind: SessionKind; title: string; modelId: string | null; systemPrompt: string | null; createdAt: string; updatedAt: string }
export interface ChatMessage {
  id: string; chatId: string; role: "user" | "assistant" | "system"; content: string; images: string[]; stats: any;
  files: string[]; outputs: string[]; createdAt: string;
}
export interface SessionReply { chat: Chat; message: ChatMessage }
export interface SearchHit { chat: Chat; snippet: string | null }
export interface SamplingParams { temperature?: number | null; topP?: number | null; maxTokens?: number | null }

export type GenMode = "image" | "video";
export interface GenRequest {
  mode: GenMode; prompt: string; negativePrompt: string; width: number; height: number; steps: number; cfgScale: number; seed: number;
  sampler?: string | null; batch: number; initImage?: string | null; strength?: number | null; frames?: number | null; fps?: number | null;
  flowShift?: number | null; flags: string[]; extraArgs?: string | null;
  /** Reference images of an edit, passed as `--ref-image`. */
  refImages?: string[]; fitReference?: boolean; snapback?: boolean; magicPrompt?: boolean;
}
export interface GenProgress { stage: string; step: number; total: number; speed: string | null; preview?: string }

export interface TranscribeOptions { language: string; translate: boolean; threads: number; useGpu: boolean }
export interface Segment { startMs: number; endMs: number; text: string }
export interface Transcript { text: string; language: string | null; segments: Segment[]; elapsedSecs: number }

export interface CompareResult { modelId: string; modelName: string; output: string; outputs: string[]; loadSecs: number | null; stats: GenStats | null; elapsedSecs: number; error: string | null }
export type CompareEvent =
  | { type: "loading"; index: number }
  | { type: "loaded"; index: number; loadSecs: number }
  | { type: "token"; index: number; text: string }
  | { type: "progress"; index: number; progress: GenProgress }
  | { type: "done"; index: number; result: CompareResult }
  | { type: "error"; index: number; message: string };
