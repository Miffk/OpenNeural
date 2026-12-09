//! Persistent user settings (JSON file in the app config directory).

use crate::error::AppResult;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

/// Inference engines the app can drive.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum EngineKind {
    /// llama.cpp (`llama-server`) — text / vision LLMs.
    Llama,
    /// whisper.cpp (`whisper-cli`) — speech recognition.
    Whisper,
    /// stable-diffusion.cpp (`sd-cli`) — images and video.
    Diffusion,
}

impl EngineKind {
    pub const ALL: [EngineKind; 3] = [EngineKind::Llama, EngineKind::Whisper, EngineKind::Diffusion];
}

/// A downloaded and unpacked engine build.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInstall {
    pub variant: String,
    pub version: String,
    pub dir: PathBuf,
    pub executable: PathBuf,
    pub installed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// UI language code (`en`, `ru`, …). `None` = follow the operating system.
    pub language: Option<String>,
    pub theme: ThemeMode,
    /// Where downloaded models are stored. `None` = `<app data>/models`.
    pub models_dir: Option<PathBuf>,
    /// Where generated images / videos / transcripts go. `None` = `<app data>/outputs`.
    pub outputs_dir: Option<PathBuf>,
    /// Extra folders scanned for local models.
    pub scan_dirs: Vec<PathBuf>,
    /// Also look into LM Studio / Ollama / Hugging Face cache folders.
    pub scan_known_apps: bool,
    pub max_parallel_downloads: u32,
    /// Default LLM context size (tokens).
    pub default_context: u32,
    /// CPU threads for inference. `None` = auto (physical cores).
    pub threads: Option<u32>,
    /// VRAM kept free for the desktop / other apps when planning offload (MiB).
    pub vram_reserve_mb: u64,
    /// RAM kept free for the OS when planning CPU inference (MiB).
    pub ram_reserve_mb: u64,
    /// Alternative Hugging Face endpoint (mirror), e.g. `https://hf-mirror.com`.
    pub hf_endpoint: Option<String>,
    /// Installed engine builds.
    pub engines: HashMap<EngineKind, EngineInstall>,
    /// User-provided engine executables (take priority over installed builds).
    pub custom_engine_paths: HashMap<EngineKind, PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: None,
            theme: ThemeMode::System,
            models_dir: None,
            outputs_dir: None,
            scan_dirs: Vec::new(),
            scan_known_apps: true,
            max_parallel_downloads: 2,
            default_context: 8192,
            threads: None,
            vram_reserve_mb: 768,
            ram_reserve_mb: 2048,
            hf_endpoint: None,
            engines: HashMap::new(),
            custom_engine_paths: HashMap::new(),
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
                log::warn!("settings file is invalid ({e}), using defaults");
                Settings::default()
            }),
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self, path: &Path) -> AppResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn hf_endpoint(&self) -> String {
        self.hf_endpoint
            .as_deref()
            .map(|s| s.trim().trim_end_matches('/'))
            .filter(|s| !s.is_empty())
            .unwrap_or("https://huggingface.co")
            .to_string()
    }
}

/// Resolved filesystem locations used by the app.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
}

impl AppPaths {
    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }
    pub fn token_file(&self) -> PathBuf {
        self.config_dir.join("hf_token")
    }
    pub fn db_file(&self) -> PathBuf {
        self.data_dir.join("library.sqlite3")
    }
    pub fn engines_dir(&self) -> PathBuf {
        self.data_dir.join("engines")
    }
    pub fn models_dir(&self, s: &Settings) -> PathBuf {
        s.models_dir.clone().unwrap_or_else(|| self.data_dir.join("models"))
    }
    pub fn outputs_dir(&self, s: &Settings) -> PathBuf {
        s.outputs_dir.clone().unwrap_or_else(|| self.data_dir.join("outputs"))
    }
    pub fn tmp_dir(&self) -> PathBuf {
        self.data_dir.join("tmp")
    }
}

/// Hugging Face access token, stored in a separate file readable only by the user.
pub fn read_token(paths: &AppPaths) -> Option<String> {
    std::fs::read_to_string(paths.token_file())
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn write_token(paths: &AppPaths, token: Option<&str>) -> AppResult<()> {
    let file = paths.token_file();
    match token.map(str::trim).filter(|t| !t.is_empty()) {
        None => {
            if file.exists() {
                std::fs::remove_file(file)?;
            }
        }
        Some(t) => {
            std::fs::create_dir_all(&paths.config_dir)?;
            std::fs::write(&file, t)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
            }
        }
    }
    Ok(())
}

/// Best-effort detection of the OS UI language, normalised to a short code.
pub fn system_language() -> String {
    let raw = sys_locale::get_locale().unwrap_or_else(|| "en-US".into());
    normalize_lang(&raw)
}

pub fn normalize_lang(raw: &str) -> String {
    let lower = raw.to_lowercase().replace('_', "-");
    let base = lower.split(['-', '.', '@']).next().unwrap_or("en");
    match base {
        "pt" => "pt".into(),
        "zh" => "zh".into(),
        "" | "c" | "posix" => "en".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lang_normalization() {
        assert_eq!(normalize_lang("ru_RU.UTF-8"), "ru");
        assert_eq!(normalize_lang("en-US"), "en");
        assert_eq!(normalize_lang("zh-Hans-CN"), "zh");
        assert_eq!(normalize_lang("C"), "en");
        assert_eq!(normalize_lang("pt_BR"), "pt");
    }

    #[test]
    fn settings_roundtrip_with_missing_fields() {
        let s: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(s.theme, ThemeMode::Dark);
        assert_eq!(s.max_parallel_downloads, 2);
    }
}
