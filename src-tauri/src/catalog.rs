//! Curated catalog of popular models (bundled JSON) with per-machine fit reports,
//! and registration of finished downloads in the library.

use crate::downloader::DownloadFile;
use crate::error::{AppError, AppResult};
use crate::gguf::{self, GgufMeta};
use crate::hardware::HardwareInfo;
use crate::library::{self, GenDefaults, Library, LibraryModel, ModelSettings, Pipeline};
use crate::models::{self, ComponentRole, ModelKind};
use crate::recommender::{self, Budget, FitLevel, FitReport, LlmCandidate};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalizedText {
    pub en: String,
    #[serde(default)]
    pub ru: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogLlm {
    pub id: String,
    pub name: String,
    pub repo: String,
    pub params: u64,
    pub q4_size: u64,
    pub context: u64,
    pub tags: Vec<String>,
    pub desc: LocalizedText,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleFile {
    pub repo: String,
    pub path: String,
    pub size: u64,
    pub role: ComponentRole,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogBundle {
    pub id: String,
    pub kind: ModelKind,
    pub name: String,
    pub tags: Vec<String>,
    pub desc: LocalizedText,
    pub files: Vec<BundleFile>,
    pub defaults: GenDefaults,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSpeech {
    pub id: String,
    pub name: String,
    pub repo: String,
    pub path: String,
    pub size: u64,
    pub desc: LocalizedText,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Catalog {
    pub llm: Vec<CatalogLlm>,
    pub bundles: Vec<CatalogBundle>,
    pub speech: Vec<CatalogSpeech>,
}

pub static CATALOG: Lazy<Catalog> = Lazy::new(|| serde_json::from_str(include_str!("../resources/catalog.json")).expect("valid catalog.json"));

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rated<T: Serialize> {
    pub item: T,
    pub fit: FitReport,
    pub recommended: bool,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogView {
    pub llm: Vec<Rated<CatalogLlm>>,
    pub image: Vec<Rated<CatalogBundle>>,
    pub video: Vec<Rated<CatalogBundle>>,
    pub speech: Vec<Rated<CatalogSpeech>>,
}

fn usable(f: &FitReport) -> bool {
    match f.fit {
        FitLevel::FullGpu => true,
        FitLevel::Partial => f.gpu_fraction >= 0.5,
        FitLevel::CpuOnly => f.est_tokens_per_sec.unwrap_or(0.0) >= 6.0,
        FitLevel::TooLarge => false,
    }
}

/// Rate every catalog entry for this machine and mark the best choices.
pub fn view(hw: &HardwareInfo, b: &Budget, default_ctx: u64, installed: &[LibraryModel]) -> CatalogView {
    let is_installed_repo = |repo: &str| installed.iter().any(|m| m.repo.as_deref() == Some(repo));
    let mut llm: Vec<Rated<CatalogLlm>> = CATALOG
        .llm
        .iter()
        .map(|m| {
            let fit = recommender::llm_fit(
                b,
                &LlmCandidate { size_bytes: m.q4_size, meta: None, params: Some(m.params), bits: Some(4.85), mmproj_bytes: 0, context: default_ctx.min(m.context) },
            );
            Rated { installed: is_installed_repo(&m.repo), item: m.clone(), fit, recommended: false }
        })
        .collect();
    // Recommend the three largest models that run comfortably.
    let mut good: Vec<usize> = (0..llm.len()).filter(|&i| usable(&llm[i].fit)).collect();
    good.sort_by(|&a, &b2| llm[b2].item.params.cmp(&llm[a].item.params));
    for i in good.into_iter().take(3) {
        llm[i].recommended = true;
    }

    let rate_bundles = |kind: ModelKind| -> Vec<Rated<CatalogBundle>> {
        let mut v: Vec<Rated<CatalogBundle>> = CATALOG
            .bundles
            .iter()
            .filter(|bd| bd.kind == kind)
            .map(|bd| {
                let total: u64 = bd.files.iter().map(|f| f.size).sum();
                let largest = bd.files.iter().map(|f| f.size).max().unwrap_or(0);
                let fit = recommender::diffusion_fit(b, total, largest, kind == ModelKind::Video);
                let installed = installed.iter().any(|m| m.repo.as_deref() == Some(&format!("catalog:{}", bd.id)));
                Rated { item: bd.clone(), fit, recommended: false, installed }
            })
            .collect();
        // Best = full-GPU fit with the largest weights; else first partial fit.
        let best = (0..v.len())
            .filter(|&i| v[i].fit.fit == FitLevel::FullGpu)
            .max_by_key(|&i| v[i].fit.weights_bytes)
            .or_else(|| (0..v.len()).filter(|&i| v[i].fit.fit == FitLevel::Partial).min_by_key(|&i| v[i].fit.weights_bytes))
            .or_else(|| (0..v.len()).filter(|&i| v[i].fit.fit == FitLevel::CpuOnly).min_by_key(|&i| v[i].fit.weights_bytes));
        if let Some(i) = best {
            v[i].recommended = true;
        }
        v
    };

    let rec_whisper = recommender::recommend_whisper(hw, b);
    let speech = CATALOG
        .speech
        .iter()
        .map(|s| Rated {
            fit: recommender::whisper_fit(b, s.size),
            recommended: s.path == rec_whisper,
            installed: installed.iter().any(|m| m.path.file_name().and_then(|n| n.to_str()) == Some(s.path.as_str())),
            item: s.clone(),
        })
        .collect();

    CatalogView { llm, image: rate_bundles(ModelKind::Image), video: rate_bundles(ModelKind::Video), speech }
}

/// Everything needed to create library entries once a download finishes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRegistration {
    pub name: String,
    pub kind: ModelKind,
    /// HF repo, or `catalog:<bundle id>` for curated bundles.
    pub repo: Option<String>,
    pub quant: Option<String>,
    pub params: Option<u64>,
    pub gguf: Option<GgufMeta>,
    /// Role of each downloaded file (same order as the job's files).
    pub roles: Vec<Option<ComponentRole>>,
    /// Index of the main file.
    pub main: usize,
    pub defaults: Option<GenDefaults>,
}

fn component_entry(path: &std::path::Path, role: ComponentRole, repo: Option<&str>) -> AppResult<LibraryModel> {
    let size = std::fs::metadata(path)?.len();
    let format = if path.extension().is_some_and(|e| e == "gguf") { "gguf" } else { "safetensors" };
    Ok(LibraryModel {
        id: library::new_id(),
        name: path.file_stem().and_then(|s| s.to_str()).unwrap_or("component").to_string(),
        kind: ModelKind::Component,
        format: format.into(),
        path: path.to_path_buf(),
        extra_files: vec![],
        mmproj: None,
        size,
        source: "huggingface".into(),
        repo: repo.map(str::to_string),
        quant: models::quant_from_name(&path.to_string_lossy()),
        params: None,
        gguf: None,
        role: Some(role),
        pipeline: None,
        settings: ModelSettings::default(),
        managed: true,
        added_at: library::now(),
        last_used_at: None,
        missing: false,
    })
}

/// Create library entries for a finished model download. Returns the main entry id.
pub fn register(lib: &Library, reg: &ModelRegistration, files: &[DownloadFile]) -> AppResult<String> {
    let main = files.get(reg.main).ok_or_else(|| AppError::msg("download has no main file"))?;
    let mut extra = Vec::new();
    let mut mmproj = None;
    let mut components: HashMap<ComponentRole, std::path::PathBuf> = HashMap::new();
    for (i, f) in files.iter().enumerate() {
        if i == reg.main {
            continue;
        }
        match reg.roles.get(i).copied().flatten() {
            Some(ComponentRole::Mmproj) => mmproj = Some(f.dest.clone()),
            Some(role) => {
                components.insert(role, f.dest.clone());
                // Components are also listed separately so other pipelines can reuse them.
                if lib.find_by_path(&f.dest)?.is_none() {
                    lib.upsert_model(&component_entry(&f.dest, role, None)?)?;
                }
            }
            None => extra.push(f.dest.clone()),
        }
    }
    let gguf = reg.gguf.clone().or_else(|| {
        if main.dest.extension().is_some_and(|e| e == "gguf") {
            gguf::read_file(&main.dest).ok()
        } else {
            None
        }
    });
    let size: u64 = std::iter::once(&main.dest).chain(extra.iter()).filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
    let main_role = reg.roles.get(reg.main).copied().flatten();
    let pipeline = if matches!(reg.kind, ModelKind::Image | ModelKind::Video) {
        let mut p = Pipeline { components: components.into_iter().collect(), defaults: reg.defaults.clone().unwrap_or_default() };
        p.components.insert(main_role.unwrap_or(ComponentRole::Model), main.dest.clone());
        Some(p)
    } else {
        None
    };
    let existing = lib.find_by_path(&main.dest)?;
    let entry = LibraryModel {
        id: existing.as_ref().map(|e| e.id.clone()).unwrap_or_else(library::new_id),
        name: reg.name.clone(),
        kind: reg.kind,
        format: if main.dest.extension().is_some_and(|e| e == "gguf") {
            "gguf".into()
        } else if main.dest.extension().is_some_and(|e| e == "bin") {
            "ggml".into()
        } else {
            "safetensors".into()
        },
        path: main.dest.clone(),
        extra_files: extra,
        mmproj,
        size,
        source: "huggingface".into(),
        repo: reg.repo.clone(),
        quant: reg.quant.clone().or_else(|| models::quant_from_name(&main.name)),
        params: reg.params,
        gguf,
        role: main_role,
        pipeline,
        settings: existing.map(|e| e.settings).unwrap_or_default(),
        managed: true,
        added_at: library::now(),
        last_used_at: None,
        missing: false,
    };
    lib.upsert_model(&entry)?;
    Ok(entry.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::*;

    fn hw(vram_gb: u64, ram_gb: u64) -> HardwareInfo {
        HardwareInfo {
            os: "linux".into(),
            os_version: String::new(),
            arch: "x86_64".into(),
            hostname: String::new(),
            cpu: CpuInfo { brand: "Test".into(), vendor: String::new(), physical_cores: 8, logical_cores: 16, frequency_mhz: 0, features: vec![] },
            memory: MemoryInfo { total: ram_gb << 30, available: (ram_gb << 30) * 3 / 4, swap_total: 0 },
            gpus: if vram_gb > 0 {
                vec![GpuInfo {
                    name: "RTX".into(),
                    vendor: GpuVendor::Nvidia,
                    kind: GpuKind::Discrete,
                    vram_total: vram_gb << 30,
                    vram_free: None,
                    driver_version: None,
                    cuda_version: Some((12, 4)),
                    supports_cuda: true,
                    supports_vulkan: true,
                    bandwidth_gbps: Some(360.0),
                    source: "nvml".into(),
                }]
            } else {
                vec![]
            },
            models_disk: None,
            vulkan_available: vram_gb > 0,
            ram_bandwidth_gbps: 50.0,
        }
    }

    #[test]
    fn catalog_parses_and_recommends() {
        assert!(!CATALOG.llm.is_empty() && !CATALOG.bundles.is_empty() && !CATALOG.speech.is_empty());
        let h = hw(12, 32);
        let b = Budget::from_hw(&h, 768, 2048);
        let v = view(&h, &b, 8192, &[]);
        let rec: Vec<&str> = v.llm.iter().filter(|r| r.recommended).map(|r| r.item.id.as_str()).collect();
        assert_eq!(rec.len(), 3, "{rec:?}");
        assert!(v.image.iter().any(|r| r.recommended));
        assert!(v.speech.iter().any(|r| r.recommended && r.item.path == "ggml-large-v3-turbo.bin"));

        let weak = hw(0, 8);
        let b = Budget::from_hw(&weak, 768, 2048);
        let v = view(&weak, &b, 4096, &[]);
        let rec: Vec<&str> = v.llm.iter().filter(|r| r.recommended).map(|r| r.item.id.as_str()).collect();
        assert!(rec.iter().all(|id| ["qwen3.5-0.8b", "gemma-3-1b", "gemma-4-e2b", "qwen3.5-4b"].contains(id)), "{rec:?}");
    }
}
