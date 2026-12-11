//! Local model library and sessions stored in SQLite, plus import / scanning
//! of model files from disk (including LM Studio, Ollama and HF cache folders).

use crate::error::{AppError, AppResult};
use crate::gguf::{self, GgufMeta};
use crate::models::{self, ComponentRole, ModelKind};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModelSettings {
    pub context: Option<u32>,
    /// `None` = automatic (from the recommender), `-1` = all layers.
    pub gpu_layers: Option<i32>,
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub system_prompt: Option<String>,
    /// Extra command-line arguments passed to the engine.
    pub extra_args: Option<String>,
}

/// Generation defaults for diffusion pipelines.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GenDefaults {
    pub steps: Option<u32>,
    pub cfg_scale: Option<f32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub sampler: Option<String>,
    pub frames: Option<u32>,
    pub fps: Option<u32>,
    pub flow_shift: Option<f32>,
    pub negative_prompt: Option<String>,
    /// Extra `sd-cli` flags, e.g. `--diffusion-fa`, `--offload-to-cpu`.
    pub flags: Vec<String>,
    /// How attached images are used: `init` (img2img start image) or `reference`
    /// (instruction editing with `--ref-image`).
    pub edit_mode: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pipeline {
    pub components: BTreeMap<ComponentRole, PathBuf>,
    pub defaults: GenDefaults,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryModel {
    pub id: String,
    pub name: String,
    pub kind: ModelKind,
    /// gguf | safetensors | ggml | ckpt
    pub format: String,
    /// Main file (first part for split GGUF).
    pub path: PathBuf,
    /// Remaining split parts.
    #[serde(default)]
    pub extra_files: Vec<PathBuf>,
    #[serde(default)]
    pub mmproj: Option<PathBuf>,
    pub size: u64,
    /// huggingface | local | ollama | lmstudio | hf-cache
    pub source: String,
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub quant: Option<String>,
    #[serde(default)]
    pub params: Option<u64>,
    #[serde(default)]
    pub gguf: Option<GgufMeta>,
    /// Component role (for `kind == component`) or main role of a diffusion model.
    #[serde(default)]
    pub role: Option<ComponentRole>,
    #[serde(default)]
    pub pipeline: Option<Pipeline>,
    #[serde(default)]
    pub settings: ModelSettings,
    /// Files live in the app's models folder (deleting the entry deletes them).
    #[serde(default)]
    pub managed: bool,
    pub added_at: String,
    #[serde(default)]
    pub last_used_at: Option<String>,
    #[serde(default)]
    pub missing: bool,
}

impl LibraryModel {
    pub fn all_files(&self) -> Vec<PathBuf> {
        let mut v = vec![self.path.clone()];
        v.extend(self.extra_files.iter().cloned());
        if let Some(m) = &self.mmproj {
            v.push(m.clone());
        }
        v
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub id: String,
    /// chat | image | video | speech | compare
    #[serde(default = "default_session_kind")]
    pub kind: String,
    pub title: String,
    pub model_id: Option<String>,
    pub system_prompt: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn default_session_kind() -> String {
    "chat".into()
}

/// A session found by search, with the matching piece of text.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub chat: Chat,
    pub snippet: Option<String>,
}

fn snippet_around(text: &str, needle_lower: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let pos = lower.find(needle_lower)?;
    // Work in chars so we never cut a multi-byte character.
    let char_pos = lower[..pos].chars().count();
    let chars: Vec<char> = text.chars().collect();
    let start = char_pos.saturating_sub(40);
    let end = (char_pos + needle_lower.chars().count() + 80).min(chars.len());
    let mut s: String = chars[start..end].iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    if start > 0 {
        s.insert(0, '…');
    }
    if end < chars.len() {
        s.push('…');
    }
    Some(s)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub chat_id: String,
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub stats: Option<Value>,
    /// Files the user attached (start image, audio file…).
    #[serde(default)]
    pub files: Vec<PathBuf>,
    /// Files produced by the model (images, videos, transcripts).
    #[serde(default)]
    pub outputs: Vec<PathBuf>,
    pub created_at: String,
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub struct Library {
    conn: Mutex<Connection>,
}

impl Library {
    pub fn open(path: &Path) -> AppResult<Library> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> AppResult<Library> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> AppResult<Library> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS models (id TEXT PRIMARY KEY, kind TEXT NOT NULL, path TEXT NOT NULL UNIQUE, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS chats (id TEXT PRIMARY KEY, updated_at TEXT NOT NULL, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS messages (id TEXT PRIMARY KEY, chat_id TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE, created_at TEXT NOT NULL, data TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS messages_chat ON messages(chat_id, created_at);",
        )?;
        Ok(Library { conn: Mutex::new(conn) })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---------- models ----------

    pub fn list_models(&self) -> AppResult<Vec<LibraryModel>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT data FROM models")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            match serde_json::from_str::<LibraryModel>(&r?) {
                Ok(mut m) => {
                    m.missing = !m.path.exists();
                    out.push(m);
                }
                Err(e) => log::warn!("skipping corrupt library row: {e}"),
            }
        }
        out.sort_by(|a, b| b.added_at.cmp(&a.added_at));
        Ok(out)
    }

    pub fn get_model(&self, id: &str) -> AppResult<LibraryModel> {
        let data: Option<String> = self.conn().query_row("SELECT data FROM models WHERE id=?1", [id], |r| r.get(0)).optional()?;
        let data = data.ok_or_else(|| AppError::NotFound(format!("model {id}")))?;
        Ok(serde_json::from_str(&data)?)
    }

    pub fn find_by_path(&self, path: &Path) -> AppResult<Option<LibraryModel>> {
        let data: Option<String> = self
            .conn()
            .query_row("SELECT data FROM models WHERE path=?1", [path.to_string_lossy()], |r| r.get(0))
            .optional()?;
        Ok(match data {
            Some(d) => Some(serde_json::from_str(&d)?),
            None => None,
        })
    }

    pub fn upsert_model(&self, m: &LibraryModel) -> AppResult<()> {
        let conn = self.conn();
        // A different entry may already own this path (re-import): replace it.
        conn.execute("DELETE FROM models WHERE path=?1 AND id<>?2", params![m.path.to_string_lossy(), m.id])?;
        conn.execute(
            "INSERT INTO models (id, kind, path, data) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET kind=excluded.kind, path=excluded.path, data=excluded.data",
            params![m.id, m.kind.as_str(), m.path.to_string_lossy(), serde_json::to_string(m)?],
        )?;
        Ok(())
    }

    pub fn delete_model(&self, id: &str, delete_files: bool) -> AppResult<()> {
        let m = self.get_model(id)?;
        if delete_files && m.managed {
            for f in m.all_files() {
                if f.exists() {
                    std::fs::remove_file(&f)?;
                }
            }
            // Remove now-empty repo folder.
            if let Some(dir) = m.path.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        }
        self.conn().execute("DELETE FROM models WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn touch_model(&self, id: &str) -> AppResult<()> {
        if let Ok(mut m) = self.get_model(id) {
            m.last_used_at = Some(now());
            self.upsert_model(&m)?;
        }
        Ok(())
    }

    // ---------- chats ----------

    pub fn list_chats(&self) -> AppResult<Vec<Chat>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT data FROM chats ORDER BY updated_at DESC")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            if let Ok(c) = serde_json::from_str(&r?) {
                out.push(c);
            }
        }
        Ok(out)
    }

    pub fn save_chat(&self, c: &Chat) -> AppResult<()> {
        self.conn().execute(
            "INSERT INTO chats (id, updated_at, data) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET updated_at=excluded.updated_at, data=excluded.data",
            params![c.id, c.updated_at, serde_json::to_string(c)?],
        )?;
        Ok(())
    }

    pub fn get_chat(&self, id: &str) -> AppResult<Chat> {
        let d: Option<String> = self.conn().query_row("SELECT data FROM chats WHERE id=?1", [id], |r| r.get(0)).optional()?;
        Ok(serde_json::from_str(&d.ok_or_else(|| AppError::NotFound(format!("chat {id}")))?)?)
    }

    /// Delete a session; with `delete_files`, also the images / videos / transcripts it produced.
    pub fn delete_chat(&self, id: &str, delete_files: bool) -> AppResult<()> {
        if delete_files {
            for m in self.messages(id)? {
                for p in m.outputs {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        let conn = self.conn();
        conn.execute("DELETE FROM messages WHERE chat_id=?1", [id])?;
        conn.execute("DELETE FROM chats WHERE id=?1", [id])?;
        Ok(())
    }

    /// Sessions whose title or messages contain `query` (case-insensitive), newest first.
    pub fn search_chats(&self, query: &str, limit: usize) -> AppResult<Vec<SearchHit>> {
        let needle = query.trim().to_lowercase();
        let chats = self.list_chats()?;
        if needle.is_empty() {
            return Ok(chats.into_iter().take(limit).map(|chat| SearchHit { chat, snippet: None }).collect());
        }
        let mut hits = Vec::new();
        for chat in chats {
            if hits.len() >= limit {
                break;
            }
            if chat.title.to_lowercase().contains(&needle) {
                hits.push(SearchHit { chat, snippet: None });
                continue;
            }
            let snippet = self.messages(&chat.id)?.iter().find_map(|m| snippet_around(&m.content, &needle));
            if snippet.is_some() {
                hits.push(SearchHit { chat, snippet });
            }
        }
        Ok(hits)
    }

    pub fn messages(&self, chat_id: &str) -> AppResult<Vec<ChatMessage>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT data FROM messages WHERE chat_id=?1 ORDER BY created_at, rowid")?;
        let rows = stmt.query_map([chat_id], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            if let Ok(m) = serde_json::from_str(&r?) {
                out.push(m);
            }
        }
        Ok(out)
    }

    pub fn add_message(&self, m: &ChatMessage) -> AppResult<()> {
        self.conn().execute(
            "INSERT OR REPLACE INTO messages (id, chat_id, created_at, data) VALUES (?1, ?2, ?3, ?4)",
            params![m.id, m.chat_id, m.created_at, serde_json::to_string(m)?],
        )?;
        Ok(())
    }

    pub fn delete_messages_from(&self, chat_id: &str, message_id: &str) -> AppResult<()> {
        let conn = self.conn();
        let created: Option<String> = conn
            .query_row("SELECT created_at FROM messages WHERE id=?1 AND chat_id=?2", params![message_id, chat_id], |r| r.get(0))
            .optional()?;
        if let Some(c) = created {
            conn.execute("DELETE FROM messages WHERE chat_id=?1 AND created_at>=?2", params![chat_id, c])?;
        }
        Ok(())
    }
}

// ======================= import / classification =======================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Classified {
    pub kind: ModelKind,
    pub format: String,
    pub role: Option<ComponentRole>,
    pub gguf: Option<GgufMeta>,
}

fn is_ggml_bin(path: &Path) -> bool {
    let mut b = [0u8; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut b)).is_ok() && (&b == b"lmgg" || &b == b"ggml" || &b == b"ggjt")
}

/// Read the JSON header of a safetensors file.
fn safetensors_keys(path: &Path) -> Option<Vec<String>> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut len = [0u8; 8];
    f.read_exact(&mut len).ok()?;
    let n = u64::from_le_bytes(len);
    if n == 0 || n > 200 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; n as usize];
    f.read_exact(&mut buf).ok()?;
    let v: Value = serde_json::from_slice(&buf).ok()?;
    Some(v.as_object()?.keys().filter(|k| *k != "__metadata__").cloned().collect())
}

pub fn classify_safetensors_keys(keys: &[String], size: u64, path_hint: &str) -> (ModelKind, Option<ComponentRole>) {
    let has = |p: &str| keys.iter().any(|k| k.starts_with(p));
    let contains = |p: &str| keys.iter().any(|k| k.contains(p));
    if has("model.diffusion_model.") && (has("first_stage_model.") || has("cond_stage_model.") || has("conditioner.")) {
        return (ModelKind::Image, Some(ComponentRole::Model));
    }
    if has("vision_model.encoder") {
        return (ModelKind::Component, Some(ComponentRole::ClipVision));
    }
    if has("text_model.encoder.layers.") || has("text_model.embeddings") {
        let layers = keys.iter().filter_map(|k| k.strip_prefix("text_model.encoder.layers.")?.split('.').next()?.parse::<u32>().ok()).max().unwrap_or(0);
        return (ModelKind::Component, Some(if layers >= 20 { ComponentRole::ClipG } else { ComponentRole::ClipL }));
    }
    if has("encoder.block.") || (has("shared.weight") && contains(".layer.0.SelfAttention")) {
        return (ModelKind::Component, Some(ComponentRole::T5xxl));
    }
    if has("model.layers.") && contains("embed_tokens") {
        return (ModelKind::Component, Some(ComponentRole::Llm));
    }
    let vae_like = (has("decoder.") || has("encoder.")) && (contains("conv_in") || contains("decoder.conv1") || contains("decoder.up")) && keys.len() < 2000 && size < 3_000_000_000;
    if vae_like {
        return (ModelKind::Component, Some(ComponentRole::Vae));
    }
    let video = (has("blocks.0.self_attn") && has("patch_embedding")) || has("model.diffusion_model.blocks.0.self_attn") || contains("adaln_single") && contains("transformer_blocks") && path_hint.contains("ltx");
    if video {
        return (ModelKind::Video, Some(ComponentRole::DiffusionModel));
    }
    if has("double_blocks.") || has("model.diffusion_model.double_blocks.") || has("joint_blocks.") || has("transformer_blocks.") || has("layers.0.attention") || has("cap_embedder") || has("input_blocks.") {
        return (ModelKind::Image, Some(ComponentRole::DiffusionModel));
    }
    match models::guess_role(path_hint) {
        Some(r @ (ComponentRole::DiffusionModel | ComponentRole::HighNoiseDiffusionModel)) => (ModelKind::Image, Some(r)),
        Some(r) => (ModelKind::Component, Some(r)),
        None => (ModelKind::Image, Some(ComponentRole::Model)),
    }
}

/// Inspect a file and decide what kind of model it is.
pub fn classify(path: &Path) -> AppResult<Classified> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let size = std::fs::metadata(path)?.len();
    let hint = path.to_string_lossy().to_lowercase();
    let mut magic = [0u8; 4];
    let _ = std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut magic));
    if &magic == b"GGUF" {
        let meta = gguf::read_file(path).ok();
        let arch = meta.as_ref().and_then(|m| m.architecture.clone()).unwrap_or_default();
        let (kind, role) = if meta.as_ref().is_some_and(|m| m.is_diffusion()) {
            let video = matches!(arch.as_str(), "wan" | "ltxv" | "hyvid") || hint.contains("wan2") || hint.contains("ltx");
            let role = if hint.contains("high_noise") || hint.contains("highnoise") { ComponentRole::HighNoiseDiffusionModel } else { ComponentRole::DiffusionModel };
            // Without a known architecture, stable-diffusion.cpp conversions of VAEs and
            // text encoders look the same: tell them apart by the file name.
            let component = if gguf::is_diffusion_arch(&arch) { None } else { models::guess_role(&hint) };
            match component {
                Some(r @ (ComponentRole::Vae | ComponentRole::ClipL | ComponentRole::ClipG | ComponentRole::T5xxl | ComponentRole::Llm | ComponentRole::ClipVision)) => (ModelKind::Component, Some(r)),
                _ => (if video { ModelKind::Video } else { ModelKind::Image }, Some(role)),
            }
        } else if arch == "t5" || arch == "t5encoder" || hint.contains("umt5") || hint.contains("t5xxl") || hint.contains("t5-v1_1") {
            (ModelKind::Component, Some(ComponentRole::T5xxl))
        } else if arch == "clip" || models::is_mmproj(&hint) {
            (ModelKind::Component, Some(ComponentRole::Mmproj))
        } else {
            (ModelKind::Llm, None)
        };
        return Ok(Classified { kind, format: "gguf".into(), role, gguf: meta });
    }
    if ext == "bin" && is_ggml_bin(path) {
        return Ok(Classified { kind: ModelKind::Speech, format: "ggml".into(), role: None, gguf: None });
    }
    if ext == "safetensors" || ext == "sft" {
        let keys = safetensors_keys(path).ok_or_else(|| AppError::msg("Cannot read safetensors header"))?;
        let (kind, role) = classify_safetensors_keys(&keys, size, &hint);
        return Ok(Classified { kind, format: "safetensors".into(), role, gguf: None });
    }
    if ext == "ckpt" || ext == "pth" {
        return Ok(Classified { kind: ModelKind::Image, format: "ckpt".into(), role: Some(ComponentRole::Model), gguf: None });
    }
    Err(AppError::msg("Unsupported file type. Supported: .gguf, .safetensors, .ckpt, whisper ggml .bin"))
}

fn display_name(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    models::split_base(&format!("{stem}.gguf")).trim_end_matches(".gguf").to_string()
}

/// Collect sibling parts of a split GGUF (`-00001-of-0000N`).
fn split_parts(path: &Path) -> Vec<PathBuf> {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let Some((_, total)) = models::split_info(name) else { return Vec::new() };
    let dir = path.parent().unwrap_or(Path::new("."));
    let prefix = &name[..name.len() - "-00001-of-00003.gguf".len()];
    (2..=total)
        .map(|i| dir.join(format!("{prefix}-{i:05}-of-{total:05}.gguf")))
        .filter(|p| p.exists())
        .collect()
}

/// Find an mmproj file next to a vision LLM.
fn sibling_mmproj(path: &Path) -> Option<PathBuf> {
    let dir = path.parent()?;
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| models::is_mmproj(n) && n.to_lowercase().ends_with(".gguf")))
        .min_by_key(|p| {
            // Prefer the smaller (quantized) projector.
            std::fs::metadata(p).map(|m| m.len()).unwrap_or(u64::MAX)
        })
}

/// Build a library entry for a file on disk.
pub fn entry_from_file(path: &Path, source: &str, managed: bool, name: Option<String>) -> AppResult<LibraryModel> {
    let c = classify(path)?;
    let extra_files = split_parts(path);
    let size = std::fs::metadata(path)?.len() + extra_files.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum::<u64>();
    let mmproj = if c.kind == ModelKind::Llm { sibling_mmproj(path) } else { None };
    let quant = models::quant_from_name(&path.to_string_lossy());
    let mut m = LibraryModel {
        id: new_id(),
        name: name.unwrap_or_else(|| display_name(path)),
        kind: c.kind,
        format: c.format,
        path: path.to_path_buf(),
        extra_files,
        mmproj,
        size,
        source: source.to_string(),
        repo: None,
        quant,
        params: None,
        gguf: c.gguf,
        role: c.role,
        pipeline: None,
        settings: ModelSettings::default(),
        managed,
        added_at: now(),
        last_used_at: None,
        missing: false,
    };
    if matches!(m.kind, ModelKind::Image | ModelKind::Video) {
        let mut p = Pipeline::default();
        p.components.insert(m.role.unwrap_or(ComponentRole::Model), path.to_path_buf());
        m.pipeline = Some(p);
    }
    Ok(m)
}

const MODEL_EXTS: &[&str] = &["gguf", "safetensors", "sft", "ckpt", "bin"];

fn walk_models(dir: &Path, max_depth: usize, out: &mut Vec<PathBuf>) {
    for e in walkdir::WalkDir::new(dir).max_depth(max_depth).follow_links(true).into_iter().flatten() {
        if !e.file_type().is_file() {
            continue;
        }
        let p = e.path();
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !MODEL_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        // Skip non-first split parts, projectors and tiny files.
        if models::split_info(name).is_some_and(|(i, _)| i != 1) || models::is_aux_gguf(name) {
            continue;
        }
        if e.metadata().map(|m| m.len() < 8 * 1024 * 1024).unwrap_or(true) {
            continue;
        }
        if ext == "bin" && !is_ggml_bin(p) {
            continue;
        }
        out.push(p.to_path_buf());
    }
}

/// Ollama stores GGUF blobs without extension; resolve them through manifests.
fn ollama_models() -> Vec<(PathBuf, String, Option<PathBuf>)> {
    let root = std::env::var_os("OLLAMA_MODELS").map(PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".ollama").join("models")));
    let Some(root) = root else { return Vec::new() };
    let manifests = root.join("manifests");
    let mut out = Vec::new();
    for e in walkdir::WalkDir::new(&manifests).max_depth(6).into_iter().flatten() {
        if !e.file_type().is_file() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
        let blob = |media: &str| {
            v.get("layers")?.as_array()?.iter().find(|l| l.get("mediaType").and_then(Value::as_str) == Some(media))?.get("digest")?.as_str().map(|d| root.join("blobs").join(d.replace(':', "-")))
        };
        let Some(model) = blob("application/vnd.ollama.image.model").filter(|p| p.exists()) else { continue };
        let rel = e.path().strip_prefix(&manifests).unwrap_or(e.path());
        let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        let name = if parts.len() >= 2 {
            let tag = &parts[parts.len() - 1];
            let model_name = &parts[parts.len() - 2];
            format!("{model_name}:{tag} (Ollama)")
        } else {
            "Ollama model".into()
        };
        out.push((model, name, blob("application/vnd.ollama.image.projector").filter(|p| p.exists())));
    }
    out
}

fn known_app_dirs() -> Vec<(PathBuf, &'static str)> {
    let mut v = Vec::new();
    if let Some(h) = dirs::home_dir() {
        v.push((h.join(".lmstudio").join("models"), "lmstudio"));
        v.push((h.join(".cache").join("lm-studio").join("models"), "lmstudio"));
        let hf = std::env::var_os("HF_HOME").map(|p| PathBuf::from(p).join("hub")).unwrap_or_else(|| h.join(".cache").join("huggingface").join("hub"));
        v.push((hf, "hf-cache"));
    }
    v
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub added: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

/// Scan folders for model files and add new ones to the library.
pub fn scan(lib: &Library, managed_dir: &Path, dirs: &[PathBuf], known_apps: bool) -> AppResult<ScanReport> {
    let mut report = ScanReport::default();
    // (path, source, managed, display name, mmproj)
    type Candidate = (PathBuf, String, bool, Option<String>, Option<PathBuf>);
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut found = Vec::new();
    if managed_dir.exists() {
        walk_models(managed_dir, 6, &mut found);
        candidates.extend(found.drain(..).map(|p| (p, "local".to_string(), true, None, None)));
    }
    for d in dirs {
        walk_models(d, 8, &mut found);
        candidates.extend(found.drain(..).map(|p| (p, "local".to_string(), false, None, None)));
    }
    if known_apps {
        for (d, src) in known_app_dirs() {
            if d.exists() {
                walk_models(&d, 8, &mut found);
                candidates.extend(found.drain(..).filter(|p| p.extension().is_some_and(|e| e == "gguf")).map(|p| (p, src.to_string(), false, None, None)));
            }
        }
        for (p, name, proj) in ollama_models() {
            candidates.push((p, "ollama".into(), false, Some(name), proj));
        }
    }
    for (path, source, managed, name, mmproj) in candidates {
        if lib.find_by_path(&path)?.is_some() {
            report.skipped += 1;
            continue;
        }
        match entry_from_file(&path, &source, managed, name) {
            Ok(mut m) => {
                if mmproj.is_some() {
                    m.mmproj = mmproj;
                }
                lib.upsert_model(&m)?;
                report.added += 1;
            }
            Err(e) => report.errors.push(format!("{}: {e}", path.display())),
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn classify_checkpoints() {
        let (k, r) = classify_safetensors_keys(&keys(&["model.diffusion_model.input_blocks.0.0.weight", "first_stage_model.decoder.conv_in.weight", "cond_stage_model.transformer.x"]), 4 << 30, "x");
        assert_eq!((k, r), (ModelKind::Image, Some(ComponentRole::Model)));
        let (k, r) = classify_safetensors_keys(&keys(&["decoder.conv_in.weight", "encoder.conv_in.weight"]), 300 << 20, "ae.safetensors");
        assert_eq!((k, r), (ModelKind::Component, Some(ComponentRole::Vae)));
        let (k, r) = classify_safetensors_keys(&keys(&["blocks.0.self_attn.q.weight", "patch_embedding.weight"]), 3 << 30, "wan");
        assert_eq!((k, r), (ModelKind::Video, Some(ComponentRole::DiffusionModel)));
        let (k, r) = classify_safetensors_keys(&keys(&["text_model.encoder.layers.11.mlp.fc1.weight", "text_model.embeddings.x"]), 250 << 20, "clip_l");
        assert_eq!((k, r), (ModelKind::Component, Some(ComponentRole::ClipL)));
        let (k, r) = classify_safetensors_keys(&keys(&["encoder.block.0.layer.0.SelfAttention.q.weight", "shared.weight"]), 9 << 30, "t5");
        assert_eq!((k, r), (ModelKind::Component, Some(ComponentRole::T5xxl)));
        let (k, r) = classify_safetensors_keys(&keys(&["double_blocks.0.img_attn.qkv.weight"]), 12 << 30, "flux");
        assert_eq!((k, r), (ModelKind::Image, Some(ComponentRole::DiffusionModel)));
    }

    #[test]
    fn library_crud() {
        let lib = Library::open_in_memory().unwrap();
        let m = LibraryModel {
            id: "a".into(),
            name: "Test".into(),
            kind: ModelKind::Llm,
            format: "gguf".into(),
            path: PathBuf::from("/nonexistent/test.gguf"),
            extra_files: vec![],
            mmproj: None,
            size: 1,
            source: "local".into(),
            repo: None,
            quant: Some("Q4_K_M".into()),
            params: None,
            gguf: None,
            role: None,
            pipeline: None,
            settings: ModelSettings::default(),
            managed: false,
            added_at: now(),
            last_used_at: None,
            missing: false,
        };
        lib.upsert_model(&m).unwrap();
        let list = lib.list_models().unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].missing);
        assert!(lib.find_by_path(Path::new("/nonexistent/test.gguf")).unwrap().is_some());
        lib.delete_model("a", false).unwrap();
        assert!(lib.list_models().unwrap().is_empty());

        let chat = Chat { id: "c".into(), kind: "chat".into(), title: "t".into(), model_id: None, system_prompt: None, created_at: now(), updated_at: now() };
        lib.save_chat(&chat).unwrap();
        for (i, role) in ["user", "assistant", "user"].iter().enumerate() {
            lib.add_message(&ChatMessage { id: format!("m{i}"), chat_id: "c".into(), role: role.to_string(), content: "x".into(), images: vec![], stats: None, files: vec![], outputs: vec![], created_at: format!("2026-01-01T00:00:0{i}Z") }).unwrap();
        }
        assert_eq!(lib.messages("c").unwrap().len(), 3);
        lib.delete_messages_from("c", "m1").unwrap();
        assert_eq!(lib.messages("c").unwrap().len(), 1);
        lib.delete_chat("c", false).unwrap();
        assert!(lib.list_chats().unwrap().is_empty());
    }

    #[test]
    fn import_gguf_file() {
        let dir = std::env::temp_dir().join(format!("on-test-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("tiny-Q4_K_M.gguf");
        use crate::gguf::tests::*;
        std::fs::write(&p, build_gguf(&[("general.architecture", 8, s("qwen3")), ("qwen3.block_count", 4, u32v(28))])).unwrap();
        let m = entry_from_file(&p, "local", false, None).unwrap();
        assert_eq!(m.kind, ModelKind::Llm);
        assert_eq!(m.quant.as_deref(), Some("Q4_K_M"));
        assert_eq!(m.gguf.unwrap().block_count, Some(28));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn diffusion_gguf_detection() {
        use crate::gguf::tests::*;
        let dir = std::env::temp_dir().join(format!("on-test-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let classify_bytes = |name: &str, kv: &[(&str, u32, Vec<u8>)]| {
            let p = dir.join(name);
            std::fs::write(&p, build_gguf(kv)).unwrap();
            let c = classify(&p).unwrap();
            (c.kind, c.role)
        };
        // ComfyUI-GGUF conversion: an architecture llama.cpp does not know.
        let k = classify_bytes("Ideogram-4.6-dev-Q4_K_S.gguf", &[("general.architecture", 8, s("ideogram")), ("general.file_type", 4, u32v(14))]);
        assert_eq!(k, (ModelKind::Image, Some(ComponentRole::DiffusionModel)));
        let k = classify_bytes("NewModel-Q4_K_S.gguf", &[("general.architecture", 8, s("brand_new_dit"))]);
        assert_eq!(k, (ModelKind::Image, Some(ComponentRole::DiffusionModel)));
        // stable-diffusion.cpp conversions name no architecture.
        let k = classify_bytes("ideogram_4.6-Q4_K_M.gguf", &[("converter.name", 8, s("stable-diffusion.cpp"))]);
        assert_eq!(k, (ModelKind::Image, Some(ComponentRole::DiffusionModel)));
        let k = classify_bytes("wan_2.1_vae-f16.gguf", &[("converter.name", 8, s("stable-diffusion.cpp"))]);
        assert_eq!(k, (ModelKind::Component, Some(ComponentRole::Vae)));
        // A language model of an architecture missing from every list stays a language model.
        let k = classify_bytes(
            "Future-LM-Q4_K_M.gguf",
            &[("general.architecture", 8, s("future_lm")), ("future_lm.block_count", 4, u32v(32)), ("future_lm.context_length", 4, u32v(32768)), ("tokenizer.ggml.model", 8, s("gpt2"))],
        );
        assert_eq!(k, (ModelKind::Llm, None));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod session_tests {
    use super::*;

    #[test]
    fn snippet_is_char_safe() {
        let s = snippet_around("Привет, это длинный текст про квантизацию моделей GGUF и не только", "квантизац").unwrap();
        assert!(s.contains("квантизацию"));
        assert!(snippet_around("abc", "zzz").is_none());
    }

    #[test]
    fn old_chats_default_to_chat_kind() {
        let c: Chat = serde_json::from_str(r#"{"id":"1","title":"t","modelId":null,"systemPrompt":null,"createdAt":"","updatedAt":""}"#).unwrap();
        assert_eq!(c.kind, "chat");
        let m: ChatMessage = serde_json::from_str(r#"{"id":"1","chatId":"1","role":"user","content":"x","createdAt":""}"#).unwrap();
        assert!(m.outputs.is_empty() && m.files.is_empty());
    }
}
