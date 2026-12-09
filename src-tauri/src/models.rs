//! Shared model types and file-name heuristics (quantization, split files, roles).

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum ModelKind {
    /// Text / vision language model (GGUF, llama.cpp).
    Llm,
    /// Text-to-image diffusion model (stable-diffusion.cpp).
    Image,
    /// Text/image-to-video model (stable-diffusion.cpp: Wan, LTX…).
    Video,
    /// Speech recognition (whisper.cpp ggml models).
    Speech,
    /// Pipeline part: VAE, text encoder, CLIP, mmproj…
    Component,
}

impl ModelKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ModelKind::Llm => "llm",
            ModelKind::Image => "image",
            ModelKind::Video => "video",
            ModelKind::Speech => "speech",
            ModelKind::Component => "component",
        }
    }
    pub fn parse(s: &str) -> Option<ModelKind> {
        Some(match s {
            "llm" => ModelKind::Llm,
            "image" => ModelKind::Image,
            "video" => ModelKind::Video,
            "speech" => ModelKind::Speech,
            "component" => ModelKind::Component,
            _ => return None,
        })
    }
}

/// Role of a file inside a diffusion pipeline; maps 1:1 to `sd-cli` options.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ComponentRole {
    /// Full checkpoint (`-m`): SD 1.x / 2.x / SDXL single-file models.
    Model,
    /// Diffusion transformer only (`--diffusion-model`): FLUX, Wan, Z-Image…
    DiffusionModel,
    /// Wan 2.2 A14B high-noise expert (`--high-noise-diffusion-model`).
    HighNoiseDiffusionModel,
    Vae,
    ClipL,
    ClipG,
    T5xxl,
    /// LLM text encoder (`--llm`): Qwen-Image, Z-Image…
    Llm,
    ClipVision,
    /// Multimodal projector for vision LLMs (`--mmproj` of llama-server).
    Mmproj,
}

impl ComponentRole {
    pub fn sd_flag(&self) -> Option<&'static str> {
        Some(match self {
            ComponentRole::Model => "--model",
            ComponentRole::DiffusionModel => "--diffusion-model",
            ComponentRole::HighNoiseDiffusionModel => "--high-noise-diffusion-model",
            ComponentRole::Vae => "--vae",
            ComponentRole::ClipL => "--clip_l",
            ComponentRole::ClipG => "--clip_g",
            ComponentRole::T5xxl => "--t5xxl",
            ComponentRole::Llm => "--llm",
            ComponentRole::ClipVision => "--clip_vision",
            ComponentRole::Mmproj => return None,
        })
    }
}

static QUANT_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?:^|[-_.])((?:UD-)?(?:IQ[1-4]_(?:XXS|XS|S|M|NL)|Q[2-8]_K(?:_[SMLX]{1,2})?|Q[4-8]_[01]|Q8_K_XL|TQ[12]_0|MXFP4(?:_MOE)?|BF16|F16|F32|FP16|FP8|FP32|INT8|NVFP4))(?:[-_.]|$)")
        .unwrap()
});
static SPLIT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)-(\d{5})-of-(\d{5})\.gguf$").unwrap());

/// Detect quantization label from a file name, e.g. `Qwen3-8B-Q4_K_M.gguf` → `Q4_K_M`.
pub fn quant_from_name(name: &str) -> Option<String> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    QUANT_RE
        .captures_iter(base)
        .last()
        .map(|c| c[1].to_uppercase().replace("FP16", "F16").replace("FP32", "F32"))
}

/// Approximate bits per weight for a quantization label (for quality ranking).
pub fn bits_per_weight(quant: &str) -> f64 {
    let q = quant.to_uppercase();
    let q = q.trim_start_matches("UD-");
    match q {
        "F32" | "FP32" => 32.0,
        "F16" | "BF16" => 16.0,
        "Q8_0" | "Q8_K_XL" | "FP8" | "INT8" => 8.5,
        "Q6_K" | "Q6_K_L" | "Q6_K_XL" => 6.56,
        "Q5_K_M" | "Q5_K_L" | "Q5_K_XL" => 5.69,
        "Q5_K_S" | "Q5_K" => 5.54,
        "Q5_0" | "Q5_1" => 5.5,
        "Q4_K_M" | "Q4_K_L" | "Q4_K_XL" | "Q4_K" => 4.85,
        "Q4_K_S" => 4.58,
        "Q4_0" | "Q4_1" | "IQ4_NL" | "NVFP4" => 4.5,
        "MXFP4" | "MXFP4_MOE" => 4.25,
        "IQ4_XS" => 4.25,
        "Q3_K_L" | "Q3_K_XL" => 4.27,
        "Q3_K_M" | "Q3_K" => 3.91,
        "IQ3_M" => 3.7,
        "Q3_K_S" | "IQ3_S" => 3.5,
        "IQ3_XS" => 3.3,
        "IQ3_XXS" => 3.06,
        "Q2_K" | "Q2_K_L" | "Q2_K_XL" => 2.96,
        "IQ2_M" => 2.7,
        "IQ2_S" => 2.5,
        "IQ2_XS" => 2.31,
        "IQ2_XXS" => 2.06,
        "TQ2_0" => 2.06,
        "IQ1_M" => 1.75,
        "TQ1_0" => 1.69,
        "IQ1_S" => 1.56,
        _ => 8.0,
    }
}

/// Split GGUF info: (part number, total parts) for `name-00001-of-00003.gguf`.
pub fn split_info(name: &str) -> Option<(u32, u32)> {
    SPLIT_RE.captures(name).and_then(|c| Some((c[1].parse().ok()?, c[2].parse().ok()?)))
}

/// Strip the split suffix: `a-00001-of-00003.gguf` → `a.gguf`.
pub fn split_base(name: &str) -> String {
    SPLIT_RE.replace(name, ".gguf").into_owned()
}

/// Auxiliary GGUF files that are not standalone LLM weights.
pub fn is_aux_gguf(path: &str) -> bool {
    let base = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    base.starts_with("mmproj") || base.starts_with("mtp-") || base.starts_with("dflash-") || base.contains("imatrix")
}

pub fn is_mmproj(path: &str) -> bool {
    path.rsplit('/').next().unwrap_or(path).to_lowercase().starts_with("mmproj")
}

/// Guess a diffusion component role from a file path (used for HF repos and local import).
pub fn guess_role(path: &str) -> Option<ComponentRole> {
    let p = path.to_lowercase();
    let base = p.rsplit(['/', '\\']).next().unwrap_or(&p);
    if base.contains("mmproj") {
        return Some(ComponentRole::Mmproj);
    }
    if p.contains("/vae/") || base.contains("vae") || base == "ae.safetensors" || base.starts_with("ae.") {
        return Some(ComponentRole::Vae);
    }
    if base.contains("clip_vision") || base.contains("clip-vision") {
        return Some(ComponentRole::ClipVision);
    }
    if base.contains("clip_l") || base.contains("clip-l") {
        return Some(ComponentRole::ClipL);
    }
    if base.contains("clip_g") || base.contains("clip-g") {
        return Some(ComponentRole::ClipG);
    }
    if base.contains("t5xxl") || base.contains("t5-v1_1") || base.contains("umt5") || base.contains("t5_xxl") {
        return Some(ComponentRole::T5xxl);
    }
    if p.contains("text_encoder") || base.starts_with("qwen") {
        return Some(ComponentRole::Llm);
    }
    if base.contains("high_noise") || base.contains("high-noise") || base.contains("highnoise") {
        return Some(ComponentRole::HighNoiseDiffusionModel);
    }
    if p.contains("diffusion_model") || p.contains("/unet/") || base.contains("flux") || base.contains("wan") || base.contains("z_image") {
        return Some(ComponentRole::DiffusionModel);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quant_detection() {
        assert_eq!(quant_from_name("Qwen3-8B-Q4_K_M.gguf").as_deref(), Some("Q4_K_M"));
        assert_eq!(quant_from_name("gpt-oss-20b-MXFP4.gguf").as_deref(), Some("MXFP4"));
        assert_eq!(quant_from_name("model-IQ3_XXS.gguf").as_deref(), Some("IQ3_XXS"));
        assert_eq!(quant_from_name("Qwen3-4B-Instruct-2507-UD-Q8_K_XL.gguf").as_deref(), Some("UD-Q8_K_XL"));
        assert_eq!(quant_from_name("flux1-schnell-q4_k.gguf").as_deref(), Some("Q4_K"));
        assert_eq!(quant_from_name("qwen2.5-7b-instruct-fp16-00001-of-00004.gguf").as_deref(), Some("F16"));
        assert_eq!(quant_from_name("Qwen4-35B-A3B-Q4_K_M-00001-of-00003.gguf").as_deref(), Some("Q4_K_M"));
        assert_eq!(quant_from_name("README.md"), None);
    }

    #[test]
    fn split_detection() {
        assert_eq!(split_info("a/Model-Q4_K_M-00002-of-00003.gguf"), Some((2, 3)));
        assert_eq!(split_base("Model-Q4_K_M-00002-of-00003.gguf"), "Model-Q4_K_M.gguf");
        assert_eq!(split_info("model.gguf"), None);
    }

    #[test]
    fn aux_files() {
        assert!(is_aux_gguf("mmproj-gemma-4-E2B-it-BF16.gguf"));
        assert!(is_aux_gguf("mtp-Qwen3.5-4B-Q4_0.gguf"));
        assert!(!is_aux_gguf("Qwen3.5-4B-Q4_K_M.gguf"));
    }

    #[test]
    fn roles() {
        assert_eq!(guess_role("split_files/vae/wan_2.1_vae.safetensors"), Some(ComponentRole::Vae));
        assert_eq!(guess_role("ae.safetensors"), Some(ComponentRole::Vae));
        assert_eq!(guess_role("clip_l.safetensors"), Some(ComponentRole::ClipL));
        assert_eq!(guess_role("umt5-xxl-encoder-Q4_K_M.gguf"), Some(ComponentRole::T5xxl));
        assert_eq!(guess_role("split_files/text_encoders/qwen_3_4b.safetensors"), Some(ComponentRole::Llm));
        assert_eq!(guess_role("split_files/diffusion_models/wan2.1_t2v_1.3B_fp16.safetensors"), Some(ComponentRole::DiffusionModel));
        assert_eq!(guess_role("v1-5-pruned-emaonly.safetensors"), None);
    }

    #[test]
    fn bpw_order() {
        assert!(bits_per_weight("Q8_0") > bits_per_weight("Q6_K"));
        assert!(bits_per_weight("Q4_K_M") > bits_per_weight("IQ3_M"));
        assert!(bits_per_weight("UD-Q4_K_XL") > bits_per_weight("Q4_0"));
    }
}
