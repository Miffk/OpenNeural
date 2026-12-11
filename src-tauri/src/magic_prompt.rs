//! Ideogram 4.6 "magic prompt": a language model rewrites a plain prompt (or an
//! edit request with its reference images) into the structured JSON caption the
//! model was trained on. Uses the open system prompts of ideogram-oss/ideogram4.6
//! (`resources/magic_prompt`, Apache-2.0) on a local llama-server, by default the
//! pipeline's own Qwen3-VL text encoder.

use crate::error::{AppError, AppResult};
use crate::library::{self, Pipeline};
use crate::models::ComponentRole;
use crate::runtime::llm::{LlmRuntime, LoadOptions};
use base64::Engine;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const TEXT_TO_IMAGE: &str = include_str!("../resources/magic_prompt/text_to_image_v1.txt");
const IMAGE_TO_IMAGE: &str = include_str!("../resources/magic_prompt/image_to_image_v1.txt");

/// Reference images are downscaled to this size before the language model sees them.
const REFERENCE_MAX_SIDE: u32 = 1024;

/// `[NAME]` sections of a system-prompt file, lower-cased name → trimmed text.
fn sections(raw: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut current: Option<String> = None;
    let mut lines: Vec<&str> = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') && !t.contains(' ') && t.len() > 2 {
            if let Some(c) = current.take() {
                out.insert(c, lines.join("\n").trim().to_string());
            }
            current = Some(t[1..t.len() - 1].to_lowercase());
            lines.clear();
        } else {
            lines.push(line);
        }
    }
    if let Some(c) = current {
        out.insert(c, lines.join("\n").trim().to_string());
    }
    out
}

/// `width`×`height` as a `W:H` ratio in lowest terms.
pub fn aspect_ratio(width: u32, height: u32) -> String {
    fn gcd(a: u32, b: u32) -> u32 {
        if b == 0 {
            a
        } else {
            gcd(b, a % b)
        }
    }
    let g = gcd(width, height).max(1);
    format!("{}:{}", width / g, height / g)
}

pub fn text_to_image_messages(prompt: &str, width: u32, height: u32) -> Vec<Value> {
    let s = sections(TEXT_TO_IMAGE);
    let template = s.get("user").cloned().unwrap_or_else(|| "TARGET IMAGE ASPECT RATIO: {{aspect_ratio}} (width:height).".into());
    let mut user = template.replace("{{aspect_ratio}}", &aspect_ratio(width, height));
    if user.contains("{{original_prompt}}") {
        user = user.replace("{{original_prompt}}", prompt);
    } else {
        user = format!("{user}\n\n{prompt}");
    }
    vec![json!({"role": "system", "content": s["system"]}), json!({"role": "user", "content": user})]
}

/// A reference image as the language model sees it: a JPEG data URL and its original size.
pub struct Reference {
    pub data_url: String,
    pub size: (u32, u32),
}

pub fn load_reference(path: &Path) -> AppResult<Reference> {
    let img = image::open(path).map_err(|e| AppError::msg(format!("Cannot read image {}: {e}", path.display())))?;
    let size = (img.width(), img.height());
    let img = if size.0.max(size.1) > REFERENCE_MAX_SIDE { img.resize(REFERENCE_MAX_SIDE, REFERENCE_MAX_SIDE, image::imageops::FilterType::CatmullRom) } else { img };
    let mut buf = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90)
        .encode_image(&img.to_rgb8())
        .map_err(|e| AppError::msg(format!("Cannot encode image: {e}")))?;
    Ok(Reference { data_url: format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(buf)), size })
}

/// Images first, in order, then the aspect ratios and the edit request: the layout the
/// image-to-image system prompt expects. Without vision the images are left out.
pub fn image_to_image_messages(prompt: &str, refs: &[Reference], vision: bool) -> Vec<Value> {
    let s = sections(IMAGE_TO_IMAGE);
    let ratios: Vec<String> = refs.iter().enumerate().map(|(i, r)| format!("  image {}: {}", i + 1, aspect_ratio(r.size.0, r.size.1))).collect();
    let text = format!("REFERENCE IMAGE ASPECT RATIOS:\n{}\n\nUSER PROMPT:\n{prompt}", ratios.join("\n"));
    let mut user: Vec<Value> = if vision { refs.iter().map(|r| json!({"type": "image_url", "image_url": {"url": r.data_url}})).collect() } else { Vec::new() };
    user.push(json!({"type": "text", "text": text}));
    vec![json!({"role": "system", "content": s["system"]}), json!({"role": "user", "content": user})]
}

fn strip_code_fences(text: &str) -> &str {
    let t = text.trim();
    let Some(rest) = t.strip_prefix("```") else { return t };
    let rest = rest.split_once('\n').map(|x| x.1).unwrap_or("");
    rest.trim_end().strip_suffix("```").unwrap_or(rest).trim()
}

fn parse_object(response: &str) -> AppResult<Map<String, Value>> {
    match serde_json::from_str::<Value>(strip_code_fences(response)) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err(AppError::msg(format!("Magic Prompt: the language model did not return a JSON caption: {}", response.chars().take(300).collect::<String>()))),
    }
}

/// Text-to-image caption: drop `aspect_ratio` and element bounding boxes, minify.
pub fn finish_text_to_image(response: &str) -> AppResult<String> {
    let mut m = parse_object(response)?;
    m.shift_remove("aspect_ratio");
    if !m.contains_key("compositional_deconstruction") {
        return Err(AppError::msg("Magic Prompt: the caption has no compositional_deconstruction"));
    }
    if let Some(elements) = m.get_mut("compositional_deconstruction").and_then(|c| c.get_mut("elements")).and_then(Value::as_array_mut) {
        for e in elements.iter_mut().filter_map(Value::as_object_mut) {
            e.shift_remove("bbox");
        }
    }
    Ok(Value::Object(m).to_string())
}

/// Instruction caption for an edit: keep only `instruction_caption`, its keys in schema order.
pub fn finish_image_to_image(response: &str) -> AppResult<String> {
    const KEYS: [&str; 5] = ["high_level_instruction", "content_change_instructions", "content_that_stay_the_same", "style_change_instructions", "style_that_stay_the_same"];
    let m = parse_object(response)?;
    let Some(Value::Object(caption)) = m.get("instruction_caption") else {
        return Err(AppError::msg("Magic Prompt: the language model returned no instruction_caption"));
    };
    let mut ordered = Map::new();
    for k in KEYS {
        let Some(v) = caption.get(k) else { continue };
        let v = match v {
            Value::Array(entries) => Value::Array(
                entries
                    .iter()
                    .map(|e| match e.as_object() {
                        Some(o) => Value::Object(["type", "desc"].iter().filter_map(|k| o.get(*k).map(|v| (k.to_string(), v.clone()))).collect()),
                        None => e.clone(),
                    })
                    .collect(),
            ),
            other => other.clone(),
        };
        ordered.insert(k.to_string(), v);
    }
    if !ordered.contains_key("high_level_instruction") {
        return Err(AppError::msg("Magic Prompt: the instruction caption has no high_level_instruction"));
    }
    Ok(json!({ "instruction_caption": ordered }).to_string())
}

/// The language model to expand with: the pipeline's LLM text encoder, with a projector
/// from the pipeline or next to it for reference images.
pub fn pick_model(pipeline: &Pipeline) -> AppResult<(PathBuf, Option<PathBuf>)> {
    let llm = pipeline
        .components
        .get(&ComponentRole::Llm)
        .cloned()
        .ok_or_else(|| AppError::msg("Magic Prompt needs a language-model text encoder (LLM) in the model's pipeline files"))?;
    Ok((llm, pipeline.components.get(&ComponentRole::Mmproj).cloned()))
}

/// Rewrite `prompt` into a caption. Loads the language model, asks it, and unloads it again
/// so the image model has the memory.
#[allow(clippy::too_many_arguments)]
pub async fn expand(
    llm: &LlmRuntime,
    exe: &Path,
    model_path: &Path,
    mmproj: Option<PathBuf>,
    threads: u32,
    prompt: &str,
    size: (u32, u32),
    refs: &[PathBuf],
) -> AppResult<String> {
    let mut model = library::entry_from_file(model_path, "local", false, Some("Magic Prompt".into()))?;
    model.id = "magic-prompt".into();
    if mmproj.is_some() {
        model.mmproj = mmproj;
    }
    let vision = !refs.is_empty() && model.mmproj.is_some();
    let references = {
        let refs = refs.to_vec();
        tokio::task::spawn_blocking(move || refs.iter().map(|p| load_reference(p)).collect::<AppResult<Vec<_>>>()).await.map_err(|e| AppError::msg(e.to_string()))??
    };
    let messages = if refs.is_empty() { text_to_image_messages(prompt, size.0, size.1) } else { image_to_image_messages(prompt, &references, vision) };
    let opts = LoadOptions { context: 24576, gpu_layers: -1, threads, extra_args: None, use_mmproj: vision };
    llm.load(exe, &model, opts).await?;
    let answer = llm.complete(messages, 0.7, 6144, true).await;
    llm.unload().await;
    let answer = answer?;
    if refs.is_empty() {
        finish_text_to_image(&answer)
    } else {
        finish_image_to_image(&answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_prompts_parse() {
        let t = sections(TEXT_TO_IMAGE);
        assert!(t["system"].starts_with("You convert"));
        assert!(t["user"].contains("{{original_prompt}}"));
        let m = text_to_image_messages("a cat", 1920, 1080);
        assert!(m[1]["content"].as_str().unwrap().contains("16:9"));
        assert!(m[1]["content"].as_str().unwrap().ends_with("a cat"));
        assert!(sections(IMAGE_TO_IMAGE)["system"].starts_with("You are a meticulous"));
    }

    #[test]
    fn edit_messages_layout() {
        let refs = [Reference { data_url: "data:x".into(), size: (1536, 1024) }];
        let m = image_to_image_messages("make the hat red", &refs, true);
        let parts = m[1]["content"].as_array().unwrap();
        assert_eq!(parts[0]["type"], "image_url");
        assert_eq!(parts[1]["text"], "REFERENCE IMAGE ASPECT RATIOS:\n  image 1: 3:2\n\nUSER PROMPT:\nmake the hat red");
        assert_eq!(image_to_image_messages("x", &refs, false)[1]["content"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn captions_are_cleaned() {
        let t2i = finish_text_to_image(
            "```json\n{\"aspect_ratio\":\"1:1\",\"high_level_description\":\"A cat.\",\"compositional_deconstruction\":{\"background\":\"Grass.\",\"elements\":[{\"type\":\"obj\",\"bbox\":[1,2,3,4],\"desc\":\"A cat\"}]}}\n```",
        )
        .unwrap();
        assert_eq!(t2i, r#"{"high_level_description":"A cat.","compositional_deconstruction":{"background":"Grass.","elements":[{"type":"obj","desc":"A cat"}]}}"#);

        let i2i = finish_image_to_image(
            r#"{"target_canvas":{"aspect_ratio":"1:1"},"instruction_caption":{"content_that_stay_the_same":[{"desc":"The dog","type":"object_reference:object_same","extra":1}],"high_level_instruction":"Make the hat red","content_change_instructions":[],"style_change_instructions":[],"style_that_stay_the_same":[]}}"#,
        )
        .unwrap();
        assert_eq!(
            i2i,
            r#"{"instruction_caption":{"high_level_instruction":"Make the hat red","content_change_instructions":[],"content_that_stay_the_same":[{"type":"object_reference:object_same","desc":"The dog"}],"style_change_instructions":[],"style_that_stay_the_same":[]}}"#
        );
        assert!(finish_image_to_image("not json").is_err());
    }
}
