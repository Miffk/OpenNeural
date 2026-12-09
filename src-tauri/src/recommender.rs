//! Hardware-aware recommendations: will a model fit, how many layers go to the
//! GPU, roughly how fast will it run, and which quantization to pick.

use crate::gguf::GgufMeta;
use crate::hardware::HardwareInfo;
use serde::{Deserialize, Serialize};

const GB: f64 = 1_000_000_000.0;
const MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum FitLevel {
    TooLarge = 0,
    CpuOnly = 1,
    Partial = 2,
    FullGpu = 3,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitReport {
    pub fit: FitLevel,
    pub weights_bytes: u64,
    pub kv_bytes: u64,
    pub overhead_bytes: u64,
    pub required_bytes: u64,
    /// Layers to offload (`-ngl`); `None` when no GPU is used.
    pub gpu_layers: Option<u32>,
    pub total_layers: Option<u32>,
    pub gpu_name: Option<String>,
    /// Fraction of the model placed on the GPU (0..1).
    pub gpu_fraction: f64,
    /// Rough generation speed estimate (tokens per second) for LLMs.
    pub est_tokens_per_sec: Option<f64>,
    /// Suggested extra engine flags (e.g. `--offload-to-cpu`, `--vae-tiling`).
    pub flags: Vec<String>,
    /// i18n keys with extra hints for the UI.
    pub notes: Vec<String>,
}

/// Memory budgets derived from hardware + user reserves.
#[derive(Debug, Clone)]
pub struct Budget {
    pub gpu_bytes: u64,
    pub gpu_bandwidth: f64,
    pub gpu_name: Option<String>,
    pub ram_bytes: u64,
    pub ram_bandwidth: f64,
}

impl Budget {
    pub fn from_hw(hw: &HardwareInfo, vram_reserve_mb: u64, ram_reserve_mb: u64) -> Budget {
        let (gpu_bytes, gpu_bandwidth, gpu_name) = match hw.best_gpu() {
            Some((_, g)) => {
                let usable = match g.vram_free {
                    // Driver reports real free memory: keep a small safety margin.
                    Some(free) if free > 0 => free.saturating_sub(256 * MIB),
                    _ => g.vram_total.saturating_sub(vram_reserve_mb * MIB),
                };
                (usable, g.bandwidth_gbps.unwrap_or(300.0), Some(g.name.clone()))
            }
            None => (0, 0.0, None),
        };
        let total = hw.memory.total;
        let ram_bytes = hw.memory.available.max(total / 2).saturating_sub(ram_reserve_mb * MIB);
        Budget { gpu_bytes, gpu_bandwidth, gpu_name, ram_bytes, ram_bandwidth: hw.ram_bandwidth_gbps }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmCandidate {
    pub size_bytes: u64,
    #[serde(default)]
    pub meta: Option<GgufMeta>,
    /// Total parameters, if known (used when GGUF metadata is unavailable).
    #[serde(default)]
    pub params: Option<u64>,
    #[serde(default)]
    pub bits: Option<f64>,
    #[serde(default)]
    pub mmproj_bytes: u64,
    pub context: u64,
}

fn estimate_kv(c: &LlmCandidate) -> u64 {
    if let Some(kv) = c.meta.as_ref().and_then(|m| m.kv_cache_bytes(c.context)) {
        return kv;
    }
    // Heuristic for GQA models: ~0.08 GB per billion params per 4K tokens.
    let params_b = c
        .params
        .map(|p| p as f64 / GB)
        .unwrap_or_else(|| c.size_bytes as f64 * 8.0 / c.bits.unwrap_or(4.85) / GB);
    (params_b * 0.08 * (c.context as f64 / 4096.0) * GB) as u64
}

fn estimate_layers(c: &LlmCandidate) -> u32 {
    if let Some(l) = c.meta.as_ref().and_then(|m| m.block_count) {
        return l as u32 + 1; // +1 for the output layer, as llama.cpp counts it
    }
    let params_b = c.params.map(|p| p as f64 / GB).unwrap_or(c.size_bytes as f64 * 8.0 / c.bits.unwrap_or(4.85) / GB);
    match params_b {
        p if p < 2.0 => 25,
        p if p < 5.0 => 37,
        p if p < 10.0 => 33,
        p if p < 20.0 => 41,
        p if p < 40.0 => 49,
        p if p < 80.0 => 81,
        _ => 96,
    }
}

/// Plan how an LLM fits into this machine.
pub fn llm_fit(b: &Budget, c: &LlmCandidate) -> FitReport {
    let weights = c.size_bytes + c.mmproj_bytes;
    let kv = estimate_kv(c);
    // Compute buffers grow with context.
    let overhead = (350 * MIB) + (c.context / 4096) * (60 * MIB);
    let total = weights + kv + overhead;
    let layers = estimate_layers(c);
    let active = c.meta.as_ref().map(|m| m.active_fraction()).unwrap_or(1.0);
    let bytes_per_token = c.size_bytes as f64 * active;

    let speed = |gpu_frac: f64| -> Option<f64> {
        let gpu_t = if gpu_frac > 0.0 && b.gpu_bandwidth > 0.0 { bytes_per_token * gpu_frac / (b.gpu_bandwidth * GB * 0.65) } else { 0.0 };
        let cpu_t = if gpu_frac < 1.0 { bytes_per_token * (1.0 - gpu_frac) / (b.ram_bandwidth * GB * 0.55) } else { 0.0 };
        let t = gpu_t + cpu_t;
        (t > 0.0).then(|| (1.0 / t).min(500.0))
    };

    let mut r = FitReport {
        fit: FitLevel::TooLarge,
        weights_bytes: weights,
        kv_bytes: kv,
        overhead_bytes: overhead,
        required_bytes: total,
        gpu_layers: None,
        total_layers: Some(layers),
        gpu_name: b.gpu_name.clone(),
        gpu_fraction: 0.0,
        est_tokens_per_sec: None,
        flags: vec![],
        notes: vec![],
    };

    if b.gpu_bytes > 0 {
        if total <= b.gpu_bytes {
            r.fit = FitLevel::FullGpu;
            r.gpu_layers = Some(layers);
            r.gpu_fraction = 1.0;
            r.est_tokens_per_sec = speed(1.0);
            return r;
        }
        let per_layer = ((weights + kv) as f64 / layers as f64).max(1.0);
        let fit_layers = ((b.gpu_bytes.saturating_sub(overhead)) as f64 / per_layer).floor() as u32;
        let fit_layers = fit_layers.min(layers.saturating_sub(1));
        if fit_layers >= 1 {
            let frac = fit_layers as f64 / layers as f64;
            let cpu_part = ((weights + kv) as f64 * (1.0 - frac)) as u64;
            if cpu_part <= b.ram_bytes {
                r.fit = FitLevel::Partial;
                r.gpu_layers = Some(fit_layers);
                r.gpu_fraction = frac;
                r.est_tokens_per_sec = speed(frac);
                if active < 0.6 {
                    // MoE: keeping experts on CPU is usually faster than splitting layers.
                    r.notes.push("fit.note.moeCpuExperts".into());
                }
                return r;
            }
        }
    }
    if total <= b.ram_bytes {
        r.fit = FitLevel::CpuOnly;
        r.gpu_layers = if b.gpu_bytes > 0 { Some(0) } else { None };
        r.est_tokens_per_sec = speed(0.0);
        if b.gpu_bytes == 0 {
            r.notes.push("fit.note.noGpu".into());
        }
    } else {
        r.notes.push("fit.note.notEnoughMemory".into());
    }
    r
}

/// Pick the best quantization among variants. Returns the index of the
/// recommended variant (if any fits) and a report for every variant.
pub fn recommend_variant(b: &Budget, variants: &[LlmCandidate]) -> (Option<usize>, Vec<FitReport>) {
    let reports: Vec<FitReport> = variants.iter().map(|v| llm_fit(b, v)).collect();
    let bits = |i: usize| variants[i].bits.unwrap_or(8.0);
    let pick = |level: FitLevel, max_bits: f64| -> Option<usize> {
        let idx: Vec<usize> = (0..variants.len()).filter(|&i| reports[i].fit == level).collect();
        idx.iter()
            .copied()
            .filter(|&i| bits(i) <= max_bits)
            .max_by(|&a, &b2| bits(a).partial_cmp(&bits(b2)).unwrap().then(variants[b2].size_bytes.cmp(&variants[a].size_bytes)))
            .or_else(|| idx.iter().copied().min_by(|&a, &b2| bits(a).partial_cmp(&bits(b2)).unwrap()))
    };
    let full = pick(FitLevel::FullGpu, 8.5);
    // Partial offload: speed depends on how much stays on the GPU, so prefer
    // ~Q4_K_M (best size/quality trade-off) over larger quants.
    let partial = {
        let idx: Vec<usize> = (0..variants.len()).filter(|&i| reports[i].fit == FitLevel::Partial).collect();
        idx.iter()
            .copied()
            .filter(|&i| (4.5..=5.0).contains(&bits(i)))
            .max_by(|&a, &b2| bits(a).partial_cmp(&bits(b2)).unwrap())
            .or_else(|| idx.iter().copied().filter(|&i| bits(i) >= 4.5).min_by(|&a, &b2| bits(a).partial_cmp(&bits(b2)).unwrap()))
            .or_else(|| idx.iter().copied().max_by(|&a, &b2| bits(a).partial_cmp(&bits(b2)).unwrap()))
    };
    let chosen = match (full, partial) {
        // A heavily-quantized full-GPU fit is worse than a mostly-offloaded Q4+.
        (Some(f), Some(p)) if bits(f) < 3.5 && bits(p) >= 4.5 && reports[p].gpu_fraction >= 0.7 => Some(p),
        (Some(f), _) => Some(f),
        (None, Some(p)) => Some(p),
        (None, None) => pick(FitLevel::CpuOnly, 4.85),
    };
    (chosen, reports)
}

/// Diffusion pipelines (images / video): sum of all component files.
pub fn diffusion_fit(b: &Budget, total_weights: u64, largest_component: u64, video: bool) -> FitReport {
    let overhead = if video { 2500 * MIB + total_weights / 5 } else { 1200 * MIB + total_weights * 15 / 100 };
    let need = total_weights + overhead;
    let mut r = FitReport {
        fit: FitLevel::TooLarge,
        weights_bytes: total_weights,
        kv_bytes: 0,
        overhead_bytes: overhead,
        required_bytes: need,
        gpu_layers: None,
        total_layers: None,
        gpu_name: b.gpu_name.clone(),
        gpu_fraction: 0.0,
        est_tokens_per_sec: None,
        flags: vec![],
        notes: vec![],
    };
    if b.gpu_bytes > 0 {
        if need <= b.gpu_bytes {
            r.fit = FitLevel::FullGpu;
            r.gpu_fraction = 1.0;
            if need as f64 > b.gpu_bytes as f64 * 0.85 {
                r.flags.push("--vae-tiling".into());
            }
            return r;
        }
        // sd.cpp can keep weights in RAM and stream each stage to VRAM.
        let stage_overhead = if video { 2000 * MIB + largest_component * 15 / 100 } else { 1000 * MIB + largest_component / 10 };
        if largest_component + stage_overhead <= b.gpu_bytes && total_weights <= b.ram_bytes {
            r.fit = FitLevel::Partial;
            r.gpu_fraction = (b.gpu_bytes as f64 / need as f64).min(1.0);
            r.flags.push("--offload-to-cpu".into());
            r.flags.push("--vae-tiling".into());
            r.notes.push("fit.note.offloadToCpu".into());
            return r;
        }
    }
    if need <= b.ram_bytes {
        r.fit = FitLevel::CpuOnly;
        r.notes.push(if video { "fit.note.videoCpuSlow".into() } else { "fit.note.imageCpuSlow".into() });
    } else {
        r.notes.push("fit.note.notEnoughMemory".into());
    }
    r
}

/// Whisper models are small; the question is mostly GPU vs CPU speed.
pub fn whisper_fit(b: &Budget, size: u64) -> FitReport {
    let need = size + size / 5 + 300 * MIB;
    let fit = if b.gpu_bytes >= need {
        FitLevel::FullGpu
    } else if b.ram_bytes >= need {
        FitLevel::CpuOnly
    } else {
        FitLevel::TooLarge
    };
    FitReport {
        fit,
        weights_bytes: size,
        kv_bytes: 0,
        overhead_bytes: need - size,
        required_bytes: need,
        gpu_layers: None,
        total_layers: None,
        gpu_name: b.gpu_name.clone(),
        gpu_fraction: if fit == FitLevel::FullGpu { 1.0 } else { 0.0 },
        est_tokens_per_sec: None,
        flags: vec![],
        notes: vec![],
    }
}

/// Recommended whisper.cpp model file for this machine.
pub fn recommend_whisper(hw: &HardwareInfo, b: &Budget) -> &'static str {
    let cores = hw.cpu.physical_cores;
    if b.gpu_bytes >= 3 * 1024 * MIB {
        "ggml-large-v3-turbo.bin"
    } else if b.gpu_bytes >= 1500 * MIB {
        "ggml-large-v3-turbo-q5_0.bin"
    } else if cores >= 12 {
        "ggml-medium-q5_0.bin"
    } else if cores >= 6 {
        "ggml-small.bin"
    } else if cores >= 4 {
        "ggml-base.bin"
    } else {
        "ggml-tiny.bin"
    }
}

/// Default llama.cpp thread count: physical cores (hyper-threads do not help).
pub fn default_threads(hw: &HardwareInfo) -> u32 {
    hw.cpu.physical_cores.clamp(1, 64) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget(gpu_gb: f64, ram_gb: f64) -> Budget {
        Budget {
            gpu_bytes: (gpu_gb * GB) as u64,
            gpu_bandwidth: 360.0,
            gpu_name: if gpu_gb > 0.0 { Some("Test GPU".into()) } else { None },
            ram_bytes: (ram_gb * GB) as u64,
            ram_bandwidth: 50.0,
        }
    }

    fn llama8b(size_gb: f64, bits: f64) -> LlmCandidate {
        LlmCandidate {
            size_bytes: (size_gb * GB) as u64,
            meta: Some(GgufMeta {
                architecture: Some("llama".into()),
                block_count: Some(32),
                embedding_length: Some(4096),
                head_count: Some(32),
                head_count_kv: Some(8),
                ..Default::default()
            }),
            params: None,
            bits: Some(bits),
            mmproj_bytes: 0,
            context: 8192,
        }
    }

    #[test]
    fn full_gpu_partial_cpu() {
        let c = llama8b(4.9, 4.85);
        assert_eq!(llm_fit(&budget(12.0, 16.0), &c).fit, FitLevel::FullGpu);
        let p = llm_fit(&budget(4.0, 16.0), &c);
        assert_eq!(p.fit, FitLevel::Partial);
        assert!(p.gpu_layers.unwrap() > 10 && p.gpu_layers.unwrap() < 33, "{:?}", p.gpu_layers);
        assert_eq!(llm_fit(&budget(0.0, 16.0), &c).fit, FitLevel::CpuOnly);
        assert_eq!(llm_fit(&budget(0.0, 4.0), &c).fit, FitLevel::TooLarge);
    }

    #[test]
    fn speed_estimates_are_ordered() {
        let c = llama8b(4.9, 4.85);
        let g = llm_fit(&budget(12.0, 16.0), &c).est_tokens_per_sec.unwrap();
        let p = llm_fit(&budget(4.0, 16.0), &c).est_tokens_per_sec.unwrap();
        let cpu = llm_fit(&budget(0.0, 16.0), &c).est_tokens_per_sec.unwrap();
        assert!(g > p && p > cpu, "{g} {p} {cpu}");
        assert!(g > 30.0 && g < 80.0, "{g}");
        assert!(cpu > 3.0 && cpu < 10.0, "{cpu}");
    }

    #[test]
    fn picks_best_quant_that_fits() {
        let variants = vec![llama8b(3.2, 3.06), llama8b(4.9, 4.85), llama8b(5.7, 5.69), llama8b(6.6, 6.56), llama8b(8.5, 8.5), llama8b(16.0, 16.0)];
        // 12 GB GPU → Q8_0 fits fully (16-bit is never preferred over Q8).
        let (i, _) = recommend_variant(&budget(11.0, 32.0), &variants);
        assert_eq!(i, Some(4));
        // 7 GB GPU → Q4_K_M fits fully.
        let (i, _) = recommend_variant(&budget(7.0, 16.0), &variants);
        assert_eq!(i, Some(1));
        // 6 GB GPU → only Q3 fits fully; mostly-offloaded Q4_K_M is the better choice.
        let (i, r) = recommend_variant(&budget(6.0, 16.0), &variants);
        assert_eq!(i, Some(1));
        assert_eq!(r[1].fit, FitLevel::Partial);
        // CPU only with 16 GB → Q4_K_M.
        let (i, _) = recommend_variant(&budget(0.0, 16.0), &variants);
        assert_eq!(i, Some(1));
        // Nothing fits.
        let (i, _) = recommend_variant(&budget(0.0, 2.0), &variants);
        assert_eq!(i, None);
    }

    #[test]
    fn diffusion_offload() {
        let gb = |x: f64| (x * GB) as u64;
        assert_eq!(diffusion_fit(&budget(24.0, 32.0), gb(12.0), gb(7.0), false).fit, FitLevel::FullGpu);
        let r = diffusion_fit(&budget(8.0, 32.0), gb(12.0), gb(6.0), false);
        assert_eq!(r.fit, FitLevel::Partial);
        assert!(r.flags.contains(&"--offload-to-cpu".to_string()));
        assert_eq!(diffusion_fit(&budget(0.0, 32.0), gb(6.0), gb(4.0), true).fit, FitLevel::CpuOnly);
    }
}
