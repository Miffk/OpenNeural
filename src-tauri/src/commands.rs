//! Tauri commands invoked from the frontend.

use crate::app::{AppState, LIBRARY_CHANGED, SESSIONS_CHANGED};
use crate::catalog::{self, CatalogView, ModelRegistration, CATALOG};
use crate::downloader::{DownloadFile, DownloadJob, JobPurpose};
use crate::engines::{self, EngineStatus};
use crate::error::{AppError, AppResult};
use crate::hardware::{self, HardwareInfo, LiveUsage};
use crate::hub::{GgufVariant, HubDetails, HubModel, SearchTask};
use crate::library::{self, Chat, ChatMessage, LibraryModel, ScanReport};
use crate::models::{ComponentRole, ModelKind};
use crate::recommender::{self, FitReport, LlmCandidate};
use crate::magic_prompt;
use crate::runtime::diffusion::{self, GenMode, GenProgress, GenRequest};
use crate::runtime;
use crate::runtime::llm::{ChatEvent, ChatTurn, GenStats, LlmStatus, SamplingParams};
use crate::runtime::whisper::{self, Transcript, TranscribeOptions};
use crate::settings::{self, EngineKind, Settings};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::PathBuf;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio_util::sync::CancellationToken;

type S<'a> = State<'a, AppState>;

// ======================= bootstrap / settings =======================

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: Settings,
    pub system_language: String,
    pub version: String,
    pub data_dir: PathBuf,
    pub models_dir: PathBuf,
    pub outputs_dir: PathBuf,
    pub has_token: bool,
    pub os: String,
}

#[tauri::command]
pub async fn get_bootstrap(state: S<'_>) -> AppResult<Bootstrap> {
    let s = state.settings();
    Ok(Bootstrap {
        system_language: settings::system_language(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: state.paths.data_dir.clone(),
        models_dir: state.paths.models_dir(&s),
        outputs_dir: state.paths.outputs_dir(&s),
        has_token: settings::read_token(&state.paths).is_some(),
        os: std::env::consts::OS.to_string(),
        settings: s,
    })
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, state: S<'_>, settings: Settings) -> AppResult<Bootstrap> {
    // Engine installs are managed by the backend; never let the UI overwrite them.
    let mut s = settings;
    s.engines = state.settings().engines;
    state.save_settings(s)?;
    state.allow_asset_dirs(&app);
    get_bootstrap(state).await
}

#[tauri::command]
pub async fn set_hf_token(state: S<'_>, token: Option<String>) -> AppResult<Option<String>> {
    settings::write_token(&state.paths, token.as_deref())?;
    let t = settings::read_token(&state.paths);
    state.downloads.set_auth(t.as_ref().map(|t| format!("Bearer {t}")));
    if t.is_none() {
        return Ok(None);
    }
    Ok(Some(state.hub().whoami().await?))
}

#[tauri::command]
pub async fn save_text_file(path: PathBuf, content: String) -> AppResult<()> {
    std::fs::write(path, content)?;
    Ok(())
}

/// Let the UI show a file the user picked (a start image) through the asset protocol.
#[tauri::command]
pub fn allow_asset(app: AppHandle, path: PathBuf) -> AppResult<()> {
    if !path.is_file() {
        return Err(AppError::msg(format!("File not found: {}", path.display())));
    }
    allow_files(&app, [&path]);
    Ok(())
}

/// MIME type of an image file the chat can send to a vision model, by extension.
fn image_mime(path: &std::path::Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => return None,
    })
}

/// Read an image dropped on the chat as a data URI, the form vision models receive.
#[tauri::command]
pub async fn read_image_data_url(path: PathBuf) -> AppResult<String> {
    use base64::Engine;
    const MAX: u64 = 20 * 1024 * 1024;
    let mime = image_mime(&path).ok_or_else(|| AppError::msg("Only PNG, JPEG, WebP, GIF and BMP images can be attached"))?;
    if std::fs::metadata(&path)?.len() > MAX {
        return Err(AppError::msg("The image is larger than 20 MB"));
    }
    let bytes = tokio::fs::read(&path).await?;
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

// ======================= hardware =======================

#[tauri::command]
pub async fn get_hardware(state: S<'_>, refresh: bool) -> AppResult<HardwareInfo> {
    Ok(state.hw(refresh).await)
}

#[tauri::command]
pub async fn get_live_usage(state: S<'_>) -> AppResult<LiveUsage> {
    let known = state.hw(false).await.gpus;
    let mut sys = state.sys.lock().unwrap();
    Ok(hardware::live_usage(&mut sys, &known))
}

// ======================= catalog / hub =======================

#[tauri::command]
pub async fn get_catalog(state: S<'_>) -> AppResult<CatalogView> {
    let hw = state.hw(false).await;
    let b = state.budget().await;
    let installed = state.library.list_models()?;
    Ok(catalog::view(&hw, &b, state.settings().default_context as u64, &installed))
}

#[tauri::command]
pub async fn hub_search(state: S<'_>, query: String, task: SearchTask, sort: String, limit: u32) -> AppResult<Vec<HubModel>> {
    state.hub().search(&query, task, &sort, limit).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RatedDetails {
    pub details: HubDetails,
    pub reports: Vec<FitReport>,
    pub recommended: Option<usize>,
    pub meta: Option<crate::gguf::GgufMeta>,
    /// For non-GGUF repos: fit of all weight files together.
    pub bundle_fit: Option<FitReport>,
}

#[tauri::command]
pub async fn hub_model(state: S<'_>, repo: String) -> AppResult<RatedDetails> {
    let hub = state.hub();
    let details = hub.details(&repo).await?;
    let b = state.budget().await;
    let ctx = state.settings().default_context as u64;
    // Read the GGUF header of one variant: architecture data is shared by all quants.
    let meta = match details.variants.iter().find(|v| v.bits <= 5.0).or(details.variants.first()) {
        Some(v) => hub.remote_gguf_meta(&repo, &v.files[0].path).await.ok(),
        None => None,
    };
    let params = details.gguf.as_ref().and_then(|g| g.total_params);
    let mm = details.mmproj.iter().map(|f| f.size).min().unwrap_or(0);
    let candidates: Vec<LlmCandidate> = details
        .variants
        .iter()
        .map(|v| LlmCandidate { size_bytes: v.size, meta: meta.clone(), params, bits: Some(v.bits), mmproj_bytes: mm, context: ctx })
        .collect();
    let (recommended, reports) = recommender::recommend_variant(&b, &candidates);
    let bundle_fit = if details.variants.is_empty() {
        let weights: Vec<u64> = details
            .files
            .iter()
            .filter(|f| [".safetensors", ".ckpt", ".bin", ".gguf"].iter().any(|e| f.path.ends_with(e)))
            .map(|f| f.size)
            .collect();
        match details.suggested_kind {
            ModelKind::Speech => weights.iter().min().map(|s| recommender::whisper_fit(&b, *s)),
            ModelKind::Image | ModelKind::Video => {
                let largest = weights.iter().copied().max().unwrap_or(0);
                Some(recommender::diffusion_fit(&b, largest, largest, details.suggested_kind == ModelKind::Video))
            }
            _ => None,
        }
    } else {
        None
    };
    Ok(RatedDetails { details, reports, recommended, meta, bundle_fit })
}

// ======================= downloads =======================

fn safe_dir_name(repo: &str) -> String {
    repo.replace(['/', '\\', ':'], "__")
}

fn kind_dir(kind: ModelKind) -> &'static str {
    match kind {
        ModelKind::Llm => "llm",
        ModelKind::Image => "image",
        ModelKind::Video => "video",
        ModelKind::Speech => "speech",
        ModelKind::Component => "components",
    }
}

fn check_not_downloading(state: &AppState, files: &[DownloadFile]) -> AppResult<()> {
    let active = state.downloads.active_destinations();
    if files.iter().any(|f| active.contains_key(&f.dest)) {
        return Err(AppError::msg("This model is already being downloaded"));
    }
    Ok(())
}

#[tauri::command]
pub async fn download_variant(state: S<'_>, repo: String, variant: String, with_mmproj: bool) -> AppResult<String> {
    let hub = state.hub();
    let details = hub.details(&repo).await?;
    let v: GgufVariant = details.variants.iter().find(|x| x.name == variant).cloned().ok_or_else(|| AppError::NotFound(variant.clone()))?;
    let dir = state.models_dir().join("llm").join(safe_dir_name(&repo));
    let mut files: Vec<DownloadFile> = v
        .files
        .iter()
        .map(|f| DownloadFile { url: hub.file_url(&repo, &f.path), name: f.path.clone(), dest: dir.join(&f.path), size: f.size, sha256: f.sha256.clone(), auth: true })
        .collect();
    let mut roles: Vec<Option<ComponentRole>> = vec![None; files.len()];
    if with_mmproj {
        // Prefer a quantized projector (smaller), fall back to any.
        if let Some(mm) = details.mmproj.iter().min_by_key(|f| f.size) {
            files.push(DownloadFile { url: hub.file_url(&repo, &mm.path), name: mm.path.clone(), dest: dir.join(&mm.path), size: mm.size, sha256: mm.sha256.clone(), auth: true });
            roles.push(Some(ComponentRole::Mmproj));
        }
    }
    check_not_downloading(&state, &files)?;
    let meta = hub.remote_gguf_meta(&repo, &v.files[0].path).await.ok();
    let short = repo.rsplit('/').next().unwrap_or(&repo).trim_end_matches("-GGUF").trim_end_matches("-gguf").to_string();
    let name = match &v.quant {
        Some(q) => format!("{short} {q}"),
        None => short,
    };
    let reg = ModelRegistration {
        name: name.clone(),
        kind: ModelKind::Llm,
        repo: Some(repo.clone()),
        quant: v.quant.clone(),
        params: details.gguf.as_ref().and_then(|g| g.total_params),
        gguf: meta,
        roles,
        main: 0,
        defaults: None,
    };
    Ok(state.downloads.enqueue(name, "model", files, JobPurpose::Model(Box::new(reg))))
}

#[tauri::command]
pub async fn download_bundle(state: S<'_>, bundle_id: String) -> AppResult<String> {
    let bundle = CATALOG.bundles.iter().find(|b| b.id == bundle_id).cloned().ok_or_else(|| AppError::NotFound(bundle_id.clone()))?;
    let hub = state.hub();
    let models_dir = state.models_dir();
    let mut files = Vec::new();
    let mut roles = Vec::new();
    let mut main = 0;
    let mut listings: std::collections::HashMap<String, Vec<crate::hub::HubFile>> = Default::default();
    for (i, bf) in bundle.files.iter().enumerate() {
        if !listings.contains_key(&bf.repo) {
            listings.insert(bf.repo.clone(), hub.list_files(&bf.repo).await?);
        }
        let info = listings[&bf.repo].iter().find(|f| f.path == bf.path).cloned();
        let base = bf.path.rsplit('/').next().unwrap_or(&bf.path).to_string();
        let is_main = matches!(bf.role, ComponentRole::Model | ComponentRole::DiffusionModel);
        if is_main {
            main = i;
        }
        // Shared components (VAE, text encoders) are stored once and reused across bundles.
        let dest = if is_main {
            models_dir.join(kind_dir(bundle.kind)).join(&bundle.id).join(&base)
        } else {
            models_dir.join("components").join(safe_dir_name(&bf.repo)).join(&base)
        };
        files.push(DownloadFile {
            url: hub.file_url(&bf.repo, &bf.path),
            name: base,
            dest,
            size: info.as_ref().map(|f| f.size).unwrap_or(bf.size),
            sha256: info.and_then(|f| f.sha256),
            auth: true,
        });
        roles.push(Some(bf.role));
    }
    check_not_downloading(&state, &files)?;
    let reg = ModelRegistration {
        name: bundle.name.clone(),
        kind: bundle.kind,
        repo: Some(format!("catalog:{}", bundle.id)),
        quant: None,
        params: None,
        gguf: None,
        roles,
        main,
        defaults: Some(bundle.defaults.clone()),
    };
    Ok(state.downloads.enqueue(bundle.name, "model", files, JobPurpose::Model(Box::new(reg))))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoFileRequest {
    pub path: String,
    pub role: Option<ComponentRole>,
}

/// Download arbitrary files of a repository (e.g. a whisper model or a single checkpoint).
#[tauri::command]
pub async fn download_hub_files(state: S<'_>, repo: String, files: Vec<RepoFileRequest>, kind: ModelKind, name: Option<String>) -> AppResult<String> {
    if files.is_empty() {
        return Err(AppError::msg("No files selected"));
    }
    let hub = state.hub();
    let listing = hub.list_files(&repo).await?;
    let dir = state.models_dir().join(kind_dir(kind)).join(safe_dir_name(&repo));
    let mut dl = Vec::new();
    let mut roles = Vec::new();
    for req in &files {
        let info = listing.iter().find(|f| f.path == req.path).ok_or_else(|| AppError::NotFound(req.path.clone()))?;
        dl.push(DownloadFile {
            url: hub.file_url(&repo, &info.path),
            name: info.path.clone(),
            dest: dir.join(&info.path),
            size: info.size,
            sha256: info.sha256.clone(),
            auth: true,
        });
        roles.push(req.role);
    }
    check_not_downloading(&state, &dl)?;
    let main = roles.iter().position(|r| matches!(r, Some(ComponentRole::Model | ComponentRole::DiffusionModel)) || r.is_none()).unwrap_or(0);
    let title = name.unwrap_or_else(|| {
        let f = files[main].path.rsplit('/').next().unwrap_or(&files[main].path);
        format!("{} — {f}", repo.rsplit('/').next().unwrap_or(&repo))
    });
    let reg = ModelRegistration {
        name: title.clone(),
        kind,
        repo: Some(repo),
        quant: None,
        params: None,
        gguf: None,
        roles,
        main,
        defaults: None,
    };
    Ok(state.downloads.enqueue(title, "model", dl, JobPurpose::Model(Box::new(reg))))
}

#[tauri::command]
pub async fn download_speech(state: S<'_>, id: String) -> AppResult<String> {
    let s = CATALOG.speech.iter().find(|s| s.id == id).cloned().ok_or_else(|| AppError::NotFound(id.clone()))?;
    download_hub_files(state, s.repo.clone(), vec![RepoFileRequest { path: s.path.clone(), role: None }], ModelKind::Speech, Some(s.name.clone())).await
}

#[tauri::command]
pub fn list_downloads(state: S<'_>) -> Vec<DownloadJob> {
    state.downloads.list()
}

#[tauri::command]
pub fn pause_download(state: S<'_>, id: String) {
    state.downloads.pause(&id)
}

#[tauri::command]
pub fn resume_download(state: S<'_>, id: String) {
    state.downloads.resume(&id)
}

#[tauri::command]
pub fn cancel_download(state: S<'_>, id: String) {
    state.downloads.cancel(&id)
}

#[tauri::command]
pub fn clear_downloads(state: S<'_>) {
    state.downloads.clear_finished()
}

// ======================= library =======================

#[tauri::command]
pub fn list_models(state: S<'_>) -> AppResult<Vec<LibraryModel>> {
    state.library.list_models()
}

#[tauri::command]
pub async fn import_models(app: AppHandle, state: S<'_>, paths: Vec<PathBuf>) -> AppResult<Vec<LibraryModel>> {
    let lib = state.library.clone();
    let models_dir = state.models_dir();
    let added = tokio::task::spawn_blocking(move || -> AppResult<Vec<LibraryModel>> {
        let mut out = Vec::new();
        for p in paths {
            let mut m = library::entry_from_file(&p, "local", p.starts_with(&models_dir), None)?;
            if let Some(existing) = lib.find_by_path(&p)? {
                m.id = existing.id;
                m.settings = existing.settings;
            }
            lib.upsert_model(&m)?;
            out.push(m);
        }
        Ok(out)
    })
    .await
    .map_err(|e| AppError::msg(e.to_string()))??;
    let _ = app.emit(LIBRARY_CHANGED, ());
    Ok(added)
}

#[tauri::command]
pub async fn scan_models(app: AppHandle, state: S<'_>) -> AppResult<ScanReport> {
    let lib = state.library.clone();
    let s = state.settings();
    let models_dir = state.models_dir();
    let report = tokio::task::spawn_blocking(move || library::scan(&lib, &models_dir, &s.scan_dirs, s.scan_known_apps))
        .await
        .map_err(|e| AppError::msg(e.to_string()))??;
    let _ = app.emit(LIBRARY_CHANGED, ());
    Ok(report)
}

#[tauri::command]
pub fn update_model(app: AppHandle, state: S<'_>, model: LibraryModel) -> AppResult<()> {
    state.library.upsert_model(&model)?;
    let _ = app.emit(LIBRARY_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub async fn delete_model(app: AppHandle, state: S<'_>, id: String, delete_files: bool) -> AppResult<()> {
    if state.llm.status().await.is_some_and(|s| s.model_id == id) {
        state.llm.unload().await;
    }
    state.library.delete_model(&id, delete_files)?;
    let _ = app.emit(LIBRARY_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub async fn model_fit(state: S<'_>, id: String, context: Option<u32>) -> AppResult<FitReport> {
    let m = state.library.get_model(&id)?;
    let b = state.budget().await;
    Ok(match m.kind {
        ModelKind::Llm => recommender::llm_fit(&b, &state.llm_candidate(&m, context.unwrap_or(state.settings().default_context) as u64)),
        ModelKind::Speech => recommender::whisper_fit(&b, m.size),
        ModelKind::Image | ModelKind::Video => {
            let sizes: Vec<u64> = m
                .pipeline
                .as_ref()
                .map(|p| p.components.values().filter_map(|p| std::fs::metadata(p).ok()).map(|x| x.len()).collect())
                .unwrap_or_else(|| vec![m.size]);
            recommender::diffusion_fit(&b, sizes.iter().sum(), sizes.iter().copied().max().unwrap_or(0), m.kind == ModelKind::Video)
        }
        ModelKind::Component => recommender::whisper_fit(&b, m.size),
    })
}

// ======================= engines =======================

#[tauri::command]
pub async fn engines_status(state: S<'_>) -> AppResult<Vec<EngineStatus>> {
    let hw = state.hw(false).await;
    let s = state.settings();
    Ok(EngineKind::ALL.iter().map(|k| engines::status(&s, &hw, *k)).collect())
}

#[tauri::command]
pub async fn install_engine(state: S<'_>, kind: EngineKind, variant: Option<String>) -> AppResult<String> {
    let hw = state.hw(false).await;
    let (job, files) = engines::plan_install(&state.http, kind, variant.as_deref(), &hw, &state.paths.engines_dir()).await?;
    let title = format!("{} ({}, {})", engines::repo(kind), job.variant, job.version);
    Ok(state.downloads.enqueue(title, "engine", files, JobPurpose::Engine(job)))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineUpdate {
    pub kind: EngineKind,
    pub variant: String,
    pub installed: String,
    pub latest: String,
}

/// Newer upstream releases of the engines OpenNeural installed itself.
#[tauri::command]
pub async fn engine_updates(state: S<'_>) -> AppResult<Vec<EngineUpdate>> {
    let installed = state.settings().engines;
    let mut out = Vec::new();
    for (kind, inst) in installed {
        let specs: Vec<_> = engines::variants(kind).into_iter().filter(|v| v.id == inst.variant).collect();
        if specs.is_empty() {
            continue;
        }
        if let Ok((release, _, _)) = engines::find_build(&state.http, kind, &specs).await? {
            if release.tag != inst.version {
                out.push(EngineUpdate { kind, variant: inst.variant, installed: inst.version, latest: release.tag });
            }
        }
    }
    Ok(out)
}

#[tauri::command]
pub fn set_engine_path(state: S<'_>, kind: EngineKind, path: Option<PathBuf>) -> AppResult<()> {
    let mut s = state.settings();
    match path {
        Some(p) => {
            if !p.is_file() {
                return Err(AppError::msg("File not found"));
            }
            s.custom_engine_paths.insert(kind, p);
        }
        None => {
            s.custom_engine_paths.remove(&kind);
        }
    }
    state.save_settings(s)
}

#[tauri::command]
pub async fn remove_engine(state: S<'_>, kind: EngineKind) -> AppResult<()> {
    if kind == EngineKind::Llama {
        state.llm.unload().await;
    }
    let mut s = state.settings();
    if let Some(i) = s.engines.remove(&kind) {
        let _ = std::fs::remove_dir_all(i.dir);
    }
    state.save_settings(s)
}

// ======================= LLM / chat =======================

#[tauri::command]
pub async fn llm_load(state: S<'_>, model_id: String, context: Option<u32>, gpu_layers: Option<i32>) -> AppResult<LlmStatus> {
    let m = state.library.get_model(&model_id)?;
    if m.kind != ModelKind::Llm {
        return Err(AppError::msg("This model is not a language model"));
    }
    let exe = state.engine_exe(EngineKind::Llama)?;
    let opts = state.llm_options(&m, context, gpu_layers).await;
    let st = state.llm.load(&exe, &m, opts).await?;
    let _ = state.library.touch_model(&model_id);
    Ok(st)
}

#[tauri::command]
pub async fn llm_unload(state: S<'_>) -> AppResult<()> {
    state.llm.unload().await;
    Ok(())
}

#[tauri::command]
pub async fn llm_status(state: S<'_>) -> AppResult<Option<LlmStatus>> {
    Ok(state.llm.status().await)
}

#[tauri::command]
pub async fn llm_logs(state: S<'_>) -> AppResult<Vec<String>> {
    Ok(state.llm.logs().await)
}

#[tauri::command]
pub fn list_chats(state: S<'_>) -> AppResult<Vec<Chat>> {
    state.library.list_chats()
}

#[tauri::command]
pub fn get_messages(app: AppHandle, state: S<'_>, chat_id: String) -> AppResult<Vec<ChatMessage>> {
    let messages = state.library.messages(&chat_id)?;
    // Files the user attached may live anywhere: let the UI show the ones its sessions refer to.
    allow_files(&app, messages.iter().flat_map(|m| m.files.iter().chain(m.outputs.iter())));
    Ok(messages)
}

fn allow_files<'a>(app: &AppHandle, paths: impl IntoIterator<Item = &'a PathBuf>) {
    let scope = app.asset_protocol_scope();
    for p in paths {
        if p.is_file() {
            let _ = scope.allow_file(p);
        }
    }
}

#[tauri::command]
pub fn delete_chat(state: S<'_>, chat_id: String, delete_files: Option<bool>) -> AppResult<()> {
    state.library.delete_chat(&chat_id, delete_files.unwrap_or(false))
}

#[tauri::command]
pub fn search_chats(state: S<'_>, query: String) -> AppResult<Vec<library::SearchHit>> {
    state.library.search_chats(&query, 100)
}

/// Open an existing session or start a new one of `kind`, and mark it as just used.
fn open_session(state: &AppState, chat_id: Option<&str>, kind: &str, title: &str, model_id: Option<&str>) -> AppResult<Chat> {
    let now = library::now();
    // The UI may name a new session itself, so it can show it before the first reply arrives.
    let existing = match chat_id {
        Some(id) => match state.library.get_chat(id) {
            Ok(c) => Some(c),
            Err(AppError::NotFound(_)) => None,
            Err(e) => return Err(e),
        },
        None => None,
    };
    let valid_id = chat_id.filter(|id| !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    let mut chat = match existing {
        Some(c) => c,
        None => Chat {
            id: valid_id.map(str::to_string).unwrap_or_else(library::new_id),
            kind: kind.into(),
            title: title_from(title),
            model_id: None,
            system_prompt: None,
            created_at: now.clone(),
            updated_at: now.clone(),
        },
    };
    if let Some(m) = model_id {
        chat.model_id = Some(m.into());
    }
    chat.updated_at = now;
    state.library.save_chat(&chat)?;
    Ok(chat)
}

fn message(chat_id: &str, role: &str, content: String) -> ChatMessage {
    ChatMessage {
        id: library::new_id(),
        chat_id: chat_id.into(),
        role: role.into(),
        content,
        images: vec![],
        stats: None,
        files: vec![],
        outputs: vec![],
        created_at: library::now(),
    }
}

#[tauri::command]
pub fn update_chat(state: S<'_>, chat: Chat) -> AppResult<()> {
    state.library.save_chat(&chat)
}

#[tauri::command]
pub fn truncate_chat(state: S<'_>, chat_id: String, from_message_id: String) -> AppResult<()> {
    state.library.delete_messages_from(&chat_id, &from_message_id)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatRequest {
    pub chat_id: Option<String>,
    pub model_id: String,
    pub content: String,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub system_prompt: Option<String>,
    pub params: SamplingParams,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatResponse {
    pub chat: Chat,
    pub assistant: ChatMessage,
}

fn title_from(text: &str) -> String {
    let t: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut s: String = t.chars().take(60).collect();
    if t.chars().count() > 60 {
        s.push('…');
    }
    if s.is_empty() {
        "New chat".into()
    } else {
        s
    }
}

#[tauri::command]
pub async fn chat_send(app: AppHandle, state: S<'_>, request: ChatRequest, on_event: Channel<ChatEvent>) -> AppResult<ChatResponse> {
    let model = state.library.get_model(&request.model_id)?;
    // Make sure the right model is running.
    let loaded = state.llm.status().await;
    if loaded.as_ref().map(|s| s.model_id.as_str()) != Some(model.id.as_str()) {
        let exe = state.engine_exe(EngineKind::Llama)?;
        let opts = state.llm_options(&model, None, None).await;
        state.llm.load(&exe, &model, opts).await?;
    }
    let mut chat = open_session(&state, request.chat_id.as_deref(), "chat", &request.content, Some(&model.id))?;
    if request.chat_id.is_none() {
        chat.system_prompt = model.settings.system_prompt.clone();
    }
    if request.system_prompt.is_some() {
        chat.system_prompt = request.system_prompt.clone();
    }
    state.library.save_chat(&chat)?;

    if !request.content.is_empty() || !request.images.is_empty() {
        state.library.add_message(&ChatMessage { images: request.images.clone(), ..message(&chat.id, "user", request.content.clone()) })?;
    }
    let _ = app.emit(SESSIONS_CHANGED, ());
    let history = state.library.messages(&chat.id)?;
    let mut turns: Vec<ChatTurn> = Vec::new();
    if let Some(sp) = chat.system_prompt.as_ref().filter(|s| !s.trim().is_empty()) {
        turns.push(ChatTurn { role: "system".into(), content: sp.clone(), images: vec![] });
    }
    turns.extend(context_turns(&history));
    let params = SamplingParams {
        temperature: request.params.temperature.or(model.settings.temperature),
        top_p: request.params.top_p.or(model.settings.top_p),
        max_tokens: request.params.max_tokens,
    };
    let result = state
        .llm
        .chat(&turns, &params, |ev| {
            let _ = on_event.send(ev);
        })
        .await;
    let (content, reasoning, stats) = match result {
        Ok(r) => r,
        Err(e) => {
            // Keep the failure in the thread, so the user sees what happened and can retry.
            let failed = ChatMessage { stats: Some(json!({"model": model.name, "error": e.to_string()})), ..message(&chat.id, "assistant", String::new()) };
            state.library.add_message(&failed)?;
            let _ = app.emit(SESSIONS_CHANGED, ());
            let _ = on_event.send(ChatEvent::Error { message: e.to_string() });
            return Err(e);
        }
    };
    let assistant = ChatMessage { stats: Some(json!({"reasoning": reasoning, "stats": stats, "model": model.name})), ..message(&chat.id, "assistant", content) };
    state.library.add_message(&assistant)?;
    let _ = app.emit(SESSIONS_CHANGED, ());
    Ok(ChatResponse { chat, assistant })
}

fn is_failed_reply(m: &ChatMessage) -> bool {
    m.role == "assistant" && m.stats.as_ref().is_some_and(|s| s.get("error").is_some_and(|e| !e.is_null()))
}

/// The thread as the model should see it: a turn whose reply failed is left out
/// together with its question, so roles keep alternating as chat templates expect.
fn context_turns(history: &[ChatMessage]) -> Vec<ChatTurn> {
    let mut turns: Vec<ChatTurn> = Vec::new();
    for m in history {
        if is_failed_reply(m) {
            if turns.last().is_some_and(|t| t.role == "user") {
                turns.pop();
            }
            continue;
        }
        turns.push(ChatTurn { role: m.role.clone(), content: m.content.clone(), images: m.images.clone() });
    }
    turns
}

#[tauri::command]
pub fn chat_stop(state: S<'_>) {
    state.llm.stop_generation();
}

// ======================= images / video =======================

/// A turn in a session: the session (updated) and the reply message.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionReply {
    pub chat: Chat,
    pub message: ChatMessage,
}

/// Where `sd-cli` should write live previews, if this build supports them.
async fn preview_path(state: &AppState, exe: &std::path::Path, mode: GenMode) -> Option<PathBuf> {
    if mode != GenMode::Image || !diffusion::supports_preview(exe).await {
        return None;
    }
    let dir = state.paths.tmp_dir();
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join(format!("preview-{}.png", library::new_id())))
}

#[tauri::command]
pub async fn generate_media(
    app: AppHandle,
    state: S<'_>,
    model_id: String,
    request: GenRequest,
    chat_id: Option<String>,
    on_progress: Channel<GenProgress>,
) -> AppResult<SessionReply> {
    let model = state.library.get_model(&model_id)?;
    let pipeline = model.pipeline.clone().ok_or_else(|| AppError::msg("This model has no image/video pipeline"))?;
    let exe = state.engine_exe(EngineKind::Diffusion)?;
    let _guard = state.diffusion_lock.try_lock().map_err(|_| AppError::msg("Another generation is already running"))?;
    let video = request.mode == GenMode::Video;
    let chat = open_session(&state, chat_id.as_deref(), if video { "video" } else { "image" }, &request.prompt, Some(&model.id))?;
    let mut user = message(&chat.id, "user", request.prompt.clone());
    user.files = request.init_image.iter().chain(request.ref_images.iter()).map(PathBuf::from).collect();
    allow_files(&app, &user.files);
    user.stats = Some(json!({"request": request}));
    state.library.add_message(&user)?;
    let _ = app.emit(SESSIONS_CHANGED, ());

    // Free VRAM held by a loaded LLM.
    if state.llm.status().await.is_some() {
        state.llm.unload().await;
    }
    let cancel = CancellationToken::new();
    *state.gen_cancel.lock().unwrap() = Some(cancel.clone());
    let out_dir = state.outputs_dir().join(if video { "videos" } else { "images" });
    let threads = state.threads().await;
    let preview = preview_path(&state, &exe, request.mode).await;
    let mut caption: Option<String> = None;
    let res = async {
        let mut run = request.clone();
        if request.magic_prompt && !video {
            let _ = on_progress.send(GenProgress::new("prompt", 0, 0, None));
            let (llm_path, mmproj) = magic_prompt::pick_model(&pipeline)?;
            let mmproj = mmproj.or_else(|| model.mmproj.clone());
            let llama = state.engine_exe(EngineKind::Llama).map_err(|_| AppError::msg("Magic Prompt runs on llama.cpp: install it in Settings → Engines"))?;
            let size = match request.ref_images.first() {
                Some(r) if request.fit_reference => runtime::snapback::image_size(r).unwrap_or((request.width, request.height)),
                _ => (request.width, request.height),
            };
            let expand = magic_prompt::expand(&state.llm, &llama, &llm_path, mmproj, threads, &request.prompt, size, &request.ref_images);
            let c = tokio::select! {
                c = expand => c?,
                _ = cancel.cancelled() => {
                    state.llm.unload().await;
                    return Err(AppError::Cancelled);
                }
            };
            run.prompt = c.clone();
            caption = Some(c);
        }
        diffusion::generate(&exe, &pipeline, &run, &out_dir, preview, threads, cancel.clone(), |p| {
            let _ = on_progress.send(p);
        })
        .await
    }
    .await;
    *state.gen_cancel.lock().unwrap() = None;
    let mut reply = message(&chat.id, "assistant", String::new());
    match res {
        Ok(r) => {
            let _ = state.library.touch_model(&model_id);
            reply.outputs = r.outputs;
            reply.stats = Some(json!({"model": model.name, "request": request, "seed": r.seed, "elapsedSecs": r.elapsed_secs, "command": r.command, "caption": caption}));
        }
        Err(e) => reply.stats = Some(json!({"model": model.name, "error": e.to_string(), "cancelled": matches!(e, AppError::Cancelled)})),
    }
    state.library.add_message(&reply)?;
    let _ = app.emit(SESSIONS_CHANGED, ());
    Ok(SessionReply { chat, message: reply })
}

#[tauri::command]
pub fn cancel_generation(state: S<'_>) {
    if let Some(c) = state.gen_cancel.lock().unwrap().take() {
        c.cancel();
    }
}

// ======================= speech =======================

#[tauri::command]
pub async fn transcribe(
    app: AppHandle,
    state: S<'_>,
    model_id: String,
    audio_path: PathBuf,
    options: TranscribeOptions,
    chat_id: Option<String>,
    on_progress: Channel<u32>,
) -> AppResult<SessionReply> {
    let model = state.library.get_model(&model_id)?;
    if model.kind != ModelKind::Speech {
        return Err(AppError::msg("This model is not a speech recognition model"));
    }
    let exe = state.engine_exe(EngineKind::Whisper)?;
    let file_name = audio_path.file_name().and_then(|s| s.to_str()).unwrap_or("audio").to_string();
    let chat = open_session(&state, chat_id.as_deref(), "speech", &file_name, Some(&model.id))?;
    let mut user = message(&chat.id, "user", file_name);
    user.files = vec![audio_path.clone()];
    user.stats = Some(json!({"options": options}));
    state.library.add_message(&user)?;
    let _ = app.emit(SESSIONS_CHANGED, ());

    let cancel = CancellationToken::new();
    *state.stt_cancel.lock().unwrap() = Some(cancel.clone());
    let mut opts = options;
    if opts.threads == 0 {
        opts.threads = state.threads().await;
    }
    let tmp = state.paths.tmp_dir();
    let res = whisper::transcribe(&exe, &model.path, &audio_path, &opts, &tmp, cancel, |p| {
        let _ = on_progress.send(p);
    })
    .await;
    *state.stt_cancel.lock().unwrap() = None;
    let mut reply = message(&chat.id, "assistant", String::new());
    match res {
        Ok(transcript) => {
            let out_dir = state.outputs_dir().join("transcripts");
            std::fs::create_dir_all(&out_dir)?;
            let stem = audio_path.file_stem().and_then(|s| s.to_str()).unwrap_or("audio");
            let out = out_dir.join(format!("{stem}-{}.txt", chrono::Local::now().format("%Y%m%d-%H%M%S")));
            std::fs::write(&out, whisper::render(&transcript, "txt"))?;
            let _ = state.library.touch_model(&model_id);
            reply.content = transcript.text.clone();
            reply.outputs = vec![out];
            reply.stats = Some(json!({"model": model.name, "transcript": transcript}));
        }
        Err(e) => reply.stats = Some(json!({"model": model.name, "error": e.to_string(), "cancelled": matches!(e, AppError::Cancelled)})),
    }
    state.library.add_message(&reply)?;
    let _ = app.emit(SESSIONS_CHANGED, ());
    Ok(SessionReply { chat, message: reply })
}

#[tauri::command]
pub fn cancel_transcription(state: S<'_>) {
    if let Some(c) = state.stt_cancel.lock().unwrap().take() {
        c.cancel();
    }
}

#[tauri::command]
pub fn render_transcript(transcript: Transcript, format: String) -> String {
    whisper::render(&transcript, &format)
}

// ======================= comparison =======================

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CompareEvent {
    Loading { index: usize },
    Loaded { index: usize, load_secs: f64 },
    Token { index: usize, text: String },
    Progress { index: usize, progress: GenProgress },
    Done { index: usize, result: CompareResult },
    Error { index: usize, message: String },
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareResult {
    pub model_id: String,
    pub model_name: String,
    pub output: String,
    pub outputs: Vec<PathBuf>,
    pub load_secs: Option<f64>,
    pub stats: Option<GenStats>,
    pub elapsed_secs: f64,
    pub error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmCompareRequest {
    #[serde(default)]
    pub chat_id: Option<String>,
    pub model_ids: Vec<String>,
    pub prompt: String,
    pub system_prompt: Option<String>,
    pub params: SamplingParams,
}

#[tauri::command]
pub async fn compare_llms(app: AppHandle, state: S<'_>, request: LlmCompareRequest, on_event: Channel<CompareEvent>) -> AppResult<SessionReply> {
    let exe = state.engine_exe(EngineKind::Llama)?;
    let chat = open_session(&state, request.chat_id.as_deref(), "compare", &request.prompt, None)?;
    let user = ChatMessage { stats: Some(json!({"mode": "llm", "modelIds": request.model_ids})), ..message(&chat.id, "user", request.prompt.clone()) };
    state.library.add_message(&user)?;
    let _ = app.emit(SESSIONS_CHANGED, ());
    let cancel = CancellationToken::new();
    *state.compare_cancel.lock().unwrap() = Some(cancel.clone());
    let mut results = Vec::new();
    for (index, id) in request.model_ids.iter().enumerate() {
        if cancel.is_cancelled() {
            break;
        }
        let started = std::time::Instant::now();
        let mut r = CompareResult { model_id: id.clone(), ..Default::default() };
        let res: AppResult<()> = async {
            let m = state.library.get_model(id)?;
            r.model_name = m.name.clone();
            let _ = on_event.send(CompareEvent::Loading { index });
            let opts = state.llm_options(&m, None, None).await;
            let st = state.llm.load(&exe, &m, opts).await?;
            r.load_secs = Some(st.load_secs);
            let _ = on_event.send(CompareEvent::Loaded { index, load_secs: st.load_secs });
            let mut turns = Vec::new();
            if let Some(sp) = request.system_prompt.as_ref().filter(|s| !s.trim().is_empty()) {
                turns.push(ChatTurn { role: "system".into(), content: sp.clone(), images: vec![] });
            }
            turns.push(ChatTurn { role: "user".into(), content: request.prompt.clone(), images: vec![] });
            let (content, _, stats) = state
                .llm
                .chat(&turns, &request.params, |ev| {
                    if let ChatEvent::Token { text } | ChatEvent::Reasoning { text } = ev {
                        let _ = on_event.send(CompareEvent::Token { index, text });
                    }
                })
                .await?;
            r.output = content;
            r.stats = Some(stats);
            Ok(())
        }
        .await;
        r.elapsed_secs = started.elapsed().as_secs_f64();
        match res {
            Ok(()) => {
                let _ = on_event.send(CompareEvent::Done { index, result: r.clone() });
            }
            Err(e) => {
                r.error = Some(e.to_string());
                let _ = on_event.send(CompareEvent::Error { index, message: e.to_string() });
            }
        }
        results.push(r);
    }
    *state.compare_cancel.lock().unwrap() = None;
    finish_compare(&app, &state, &chat, "llm", results)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaCompareRequest {
    #[serde(default)]
    pub chat_id: Option<String>,
    pub model_ids: Vec<String>,
    pub request: GenRequest,
}

#[tauri::command]
pub async fn compare_media(app: AppHandle, state: S<'_>, request: MediaCompareRequest, on_event: Channel<CompareEvent>) -> AppResult<SessionReply> {
    let exe = state.engine_exe(EngineKind::Diffusion)?;
    let _guard = state.diffusion_lock.try_lock().map_err(|_| AppError::msg("Another generation is already running"))?;
    let chat = open_session(&state, request.chat_id.as_deref(), "compare", &request.request.prompt, None)?;
    let user = ChatMessage {
        stats: Some(json!({"mode": "image", "modelIds": request.model_ids, "request": request.request})),
        ..message(&chat.id, "user", request.request.prompt.clone())
    };
    state.library.add_message(&user)?;
    let _ = app.emit(SESSIONS_CHANGED, ());
    state.llm.unload().await;
    let cancel = CancellationToken::new();
    *state.compare_cancel.lock().unwrap() = Some(cancel.clone());
    // Same seed for every model so the comparison is fair.
    let mut req = request.request.clone();
    if req.seed < 0 {
        req.seed = crate::runtime::random_seed();
    }
    let out_dir = state.outputs_dir().join("compare");
    let threads = state.threads().await;
    let mut results = Vec::new();
    for (index, id) in request.model_ids.iter().enumerate() {
        if cancel.is_cancelled() {
            break;
        }
        let mut r = CompareResult { model_id: id.clone(), ..Default::default() };
        let res: AppResult<()> = async {
            let m = state.library.get_model(id)?;
            r.model_name = m.name.clone();
            let p = m.pipeline.clone().ok_or_else(|| AppError::msg("No pipeline"))?;
            let _ = on_event.send(CompareEvent::Loading { index });
            let preview = preview_path(&state, &exe, req.mode).await;
            let g = diffusion::generate(&exe, &p, &req, &out_dir, preview, threads, cancel.child_token(), |progress| {
                let _ = on_event.send(CompareEvent::Progress { index, progress });
            })
            .await?;
            r.outputs = g.outputs;
            r.elapsed_secs = g.elapsed_secs;
            Ok(())
        }
        .await;
        match res {
            Ok(()) => {
                let _ = on_event.send(CompareEvent::Done { index, result: r.clone() });
            }
            Err(e) => {
                r.error = Some(e.to_string());
                let _ = on_event.send(CompareEvent::Error { index, message: e.to_string() });
            }
        }
        results.push(r);
    }
    *state.compare_cancel.lock().unwrap() = None;
    finish_compare(&app, &state, &chat, "image", results)
}

fn finish_compare(app: &AppHandle, state: &AppState, chat: &Chat, mode: &str, results: Vec<CompareResult>) -> AppResult<SessionReply> {
    let mut reply = message(&chat.id, "assistant", String::new());
    reply.outputs = results.iter().flat_map(|r| r.outputs.clone()).collect();
    reply.stats = Some(json!({"mode": mode, "results": results}));
    state.library.add_message(&reply)?;
    let _ = app.emit(SESSIONS_CHANGED, ());
    Ok(SessionReply { chat: chat.clone(), message: reply })
}

#[tauri::command]
pub fn cancel_compare(state: S<'_>) {
    if let Some(c) = state.compare_cancel.lock().unwrap().take() {
        c.cancel();
    }
    state.llm.stop_generation();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: &str, content: &str, error: bool) -> ChatMessage {
        let mut m = message("c", role, content.into());
        if error {
            m.stats = Some(json!({"error": "llama-server error 500"}));
        }
        m
    }

    #[test]
    fn failed_turns_are_left_out_of_the_context() {
        let history = vec![
            msg("user", "hi", false),
            msg("assistant", "hello", false),
            msg("user", "broken question", false),
            msg("assistant", "", true),
            msg("user", "next question", false),
        ];
        let turns = context_turns(&history);
        let roles: Vec<_> = turns.iter().map(|t| (t.role.as_str(), t.content.as_str())).collect();
        assert_eq!(roles, [("user", "hi"), ("assistant", "hello"), ("user", "next question")]);
    }

    #[test]
    fn image_types_by_extension() {
        assert_eq!(image_mime(std::path::Path::new("a/B.JPG")), Some("image/jpeg"));
        assert_eq!(image_mime(std::path::Path::new("x.webp")), Some("image/webp"));
        assert_eq!(image_mime(std::path::Path::new("x.mp3")), None);
        assert_eq!(image_mime(std::path::Path::new("noext")), None);
    }

    #[test]
    fn replies_with_stats_but_no_error_are_kept() {
        let mut ok = msg("assistant", "fine", false);
        ok.stats = Some(json!({"error": null, "model": "x"}));
        let turns = context_turns(&[msg("user", "q", false), ok]);
        assert_eq!(turns.len(), 2);
    }
}
