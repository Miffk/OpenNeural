//! Application state shared by all commands, plus cross-module orchestration.

use crate::catalog;
use crate::downloader::{DownloadFile, DownloadManager, JobPurpose};
use crate::engines;
use crate::error::{AppError, AppResult};
use crate::hardware::{self, HardwareInfo};
use crate::hub::{self, Hub};
use crate::library::{Library, LibraryModel};
use crate::recommender::{self, Budget, LlmCandidate};
use crate::runtime::llm::{LlmRuntime, LoadOptions};
use crate::settings::{self, AppPaths, EngineKind, Settings};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

pub const SESSIONS_CHANGED: &str = "sessions-changed";
pub const LIBRARY_CHANGED: &str = "library-changed";
pub const ENGINES_CHANGED: &str = "engines-changed";

pub struct AppState {
    pub paths: AppPaths,
    pub settings: RwLock<Settings>,
    pub library: Arc<Library>,
    pub http: reqwest::Client,
    pub downloads: Arc<DownloadManager>,
    pub hardware: RwLock<Option<HardwareInfo>>,
    pub sys: Mutex<sysinfo::System>,
    pub llm: Arc<LlmRuntime>,
    pub gen_cancel: Mutex<Option<CancellationToken>>,
    pub stt_cancel: Mutex<Option<CancellationToken>>,
    pub compare_cancel: Mutex<Option<CancellationToken>>,
    pub diffusion_lock: tokio::sync::Mutex<()>,
}

impl AppState {
    pub fn init(app: &AppHandle) -> AppResult<AppState> {
        let data_dir = app.path().app_data_dir()?;
        let config_dir = app.path().app_config_dir()?;
        let paths = AppPaths { data_dir, config_dir };
        std::fs::create_dir_all(&paths.data_dir)?;
        let settings = Settings::load(&paths.settings_file());
        let library = Arc::new(Library::open(&paths.db_file())?);
        let http = hub::http_client();
        let downloads = DownloadManager::new(app.clone(), http.clone(), settings.max_parallel_downloads);
        let token = settings::read_token(&paths);
        downloads.set_auth(token.map(|t| format!("Bearer {t}")));
        let state = AppState {
            paths,
            settings: RwLock::new(settings),
            library,
            llm: Arc::new(LlmRuntime::new(http.clone())),
            http,
            downloads,
            hardware: RwLock::new(None),
            sys: Mutex::new(sysinfo::System::new()),
            gen_cancel: Mutex::new(None),
            stt_cancel: Mutex::new(None),
            compare_cancel: Mutex::new(None),
            diffusion_lock: tokio::sync::Mutex::new(()),
        };
        state.allow_asset_dirs(app);
        Ok(state)
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    pub fn save_settings(&self, s: Settings) -> AppResult<()> {
        s.save(&self.paths.settings_file())?;
        self.downloads.set_parallel(s.max_parallel_downloads);
        *self.settings.write().unwrap() = s;
        Ok(())
    }

    /// Let the webview display generated images / videos from the outputs folder.
    pub fn allow_asset_dirs(&self, app: &AppHandle) {
        let s = self.settings();
        let scope = app.asset_protocol_scope();
        let _ = scope.allow_directory(self.paths.outputs_dir(&s), true);
        let _ = scope.allow_directory(&self.paths.data_dir, true);
    }

    pub fn hub(&self) -> Hub {
        let s = self.settings();
        Hub::new(self.http.clone(), s.hf_endpoint(), settings::read_token(&self.paths))
    }

    pub fn models_dir(&self) -> PathBuf {
        self.paths.models_dir(&self.settings())
    }

    pub fn outputs_dir(&self) -> PathBuf {
        self.paths.outputs_dir(&self.settings())
    }

    /// Cached hardware scan (performed on first use).
    pub async fn hw(&self, refresh: bool) -> HardwareInfo {
        if !refresh {
            if let Some(h) = self.hardware.read().unwrap().clone() {
                return h;
            }
        }
        let dir = self.models_dir();
        let h = tokio::task::spawn_blocking(move || hardware::detect(&dir)).await.unwrap_or_else(|_| hardware::detect(std::path::Path::new(".")));
        *self.hardware.write().unwrap() = Some(h.clone());
        h
    }

    pub async fn budget(&self) -> Budget {
        let hw = self.hw(false).await;
        let s = self.settings();
        Budget::from_hw(&hw, s.vram_reserve_mb, s.ram_reserve_mb)
    }

    pub async fn threads(&self) -> u32 {
        match self.settings().threads {
            Some(t) if t > 0 => t,
            _ => recommender::default_threads(&self.hw(false).await),
        }
    }

    pub fn engine_exe(&self, kind: EngineKind) -> AppResult<PathBuf> {
        engines::resolve(&self.settings(), kind).map(|(p, _)| p).ok_or_else(|| {
            AppError::msg(match kind {
                EngineKind::Llama => "llama.cpp engine is not installed. Open the Engines page and install it.",
                EngineKind::Whisper => "whisper.cpp engine is not installed. Open the Engines page and install it.",
                EngineKind::Diffusion => "stable-diffusion.cpp engine is not installed. Open the Engines page and install it.",
            })
        })
    }

    pub fn llm_candidate(&self, model: &LibraryModel, ctx: u64) -> LlmCandidate {
        LlmCandidate {
            size_bytes: model.size,
            meta: model.gguf.clone(),
            params: model.params,
            bits: model.quant.as_deref().map(crate::models::bits_per_weight),
            mmproj_bytes: model.mmproj.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0),
            context: ctx,
        }
    }

    /// Load options for an LLM: user overrides, otherwise derived from the recommender.
    pub async fn llm_options(&self, model: &LibraryModel, ctx_override: Option<u32>, ngl_override: Option<i32>) -> LoadOptions {
        let s = self.settings();
        let max_ctx = model.gguf.as_ref().and_then(|g| g.context_length).unwrap_or(u32::MAX as u64);
        let ctx = ctx_override.or(model.settings.context).unwrap_or(s.default_context).min(max_ctx.min(u32::MAX as u64) as u32).max(512);
        let gpu_layers = match ngl_override.or(model.settings.gpu_layers) {
            Some(n) => n,
            None => {
                let fit = recommender::llm_fit(&self.budget().await, &self.llm_candidate(model, ctx as u64));
                match fit.fit {
                    recommender::FitLevel::FullGpu => -1,
                    _ => fit.gpu_layers.map(|n| n as i32).unwrap_or(0),
                }
            }
        };
        LoadOptions { context: ctx, gpu_layers, threads: self.threads().await, extra_args: model.settings.extra_args.clone(), use_mmproj: model.mmproj.is_some() }
    }
}

/// Called by the download manager when every file of a job is on disk.
pub async fn on_download_complete(app: &AppHandle, purpose: JobPurpose, files: Vec<DownloadFile>) -> AppResult<Option<String>> {
    let state = app.state::<AppState>();
    match purpose {
        JobPurpose::Model(reg) => {
            let lib = state.library.clone();
            let id = tokio::task::spawn_blocking(move || catalog::register(&lib, &reg, &files)).await.map_err(|e| AppError::msg(e.to_string()))??;
            let _ = app.emit(LIBRARY_CHANGED, &id);
            Ok(Some(id))
        }
        JobPurpose::Engine(job) => {
            let kind = job.kind;
            let install = tokio::task::spawn_blocking(move || engines::install(&job, &files)).await.map_err(|e| AppError::msg(e.to_string()))??;
            let mut s = state.settings();
            s.engines.insert(kind, install);
            state.save_settings(s)?;
            let _ = app.emit(ENGINES_CHANGED, ());
            Ok(None)
        }
    }
}
