//! Hugging Face Hub client: search, repository details, file lists, remote GGUF headers.

use crate::error::{AppError, AppResult};
use crate::gguf::{self, GgufMeta};
use crate::models::{self, ModelKind};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, RANGE};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::Duration;

pub const USER_AGENT: &str = concat!("OpenNeural/", env!("CARGO_PKG_VERSION"));

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .build()
        .expect("http client")
}

#[derive(Clone)]
pub struct Hub {
    http: reqwest::Client,
    pub endpoint: String,
    token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubModel {
    pub id: String,
    pub author: Option<String>,
    pub downloads: u64,
    pub likes: u64,
    pub pipeline_tag: Option<String>,
    pub tags: Vec<String>,
    pub last_modified: Option<String>,
    pub gated: bool,
    pub library_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubFile {
    pub path: String,
    pub size: u64,
    pub sha256: Option<String>,
}

/// One downloadable quantization of a GGUF model (possibly split in parts).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GgufVariant {
    pub name: String,
    pub quant: Option<String>,
    pub bits: f64,
    pub size: u64,
    pub files: Vec<HubFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubGgufInfo {
    pub architecture: Option<String>,
    pub context_length: Option<u64>,
    pub total_params: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubDetails {
    pub model: HubModel,
    pub license: Option<String>,
    pub gguf: Option<HubGgufInfo>,
    pub files: Vec<HubFile>,
    pub variants: Vec<GgufVariant>,
    pub mmproj: Vec<HubFile>,
    pub suggested_kind: ModelKind,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SearchTask {
    Llm,
    Image,
    Video,
    Speech,
    Any,
}

/// Pipeline tags that are definitely not chat LLMs.
const NON_LLM_TAGS: &[&str] = &[
    "text-to-image",
    "image-to-image",
    "text-to-video",
    "image-to-video",
    "image-text-to-video",
    "automatic-speech-recognition",
    "text-to-speech",
    "text-to-audio",
    "feature-extraction",
    "sentence-similarity",
];

fn parse_model(v: &Value) -> Option<HubModel> {
    let id = v.get("id").or_else(|| v.get("modelId"))?.as_str()?.to_string();
    let gated = match v.get("gated") {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => !s.is_empty() && s != "false",
        _ => false,
    };
    Some(HubModel {
        author: v.get("author").and_then(Value::as_str).map(str::to_string).or_else(|| id.split('/').next().map(str::to_string)),
        downloads: v.get("downloads").and_then(Value::as_u64).unwrap_or(0),
        likes: v.get("likes").and_then(Value::as_u64).unwrap_or(0),
        pipeline_tag: v.get("pipeline_tag").and_then(Value::as_str).map(str::to_string),
        tags: v
            .get("tags")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_string)).collect())
            .unwrap_or_default(),
        last_modified: v.get("lastModified").and_then(Value::as_str).map(str::to_string),
        library_name: v.get("library_name").and_then(Value::as_str).map(str::to_string),
        gated,
        id,
    })
}

/// Percent-encode each path segment of a repo file path.
fn encode_path(path: &str) -> String {
    path.split('/')
        .map(|seg| url::form_urlencoded::byte_serialize(seg.as_bytes()).collect::<String>().replace('+', "%20"))
        .collect::<Vec<_>>()
        .join("/")
}

/// Group GGUF files of a repo into variants (one per quantization, merging split parts).
pub fn group_variants(files: &[HubFile]) -> (Vec<GgufVariant>, Vec<HubFile>) {
    let mut groups: BTreeMap<String, Vec<HubFile>> = BTreeMap::new();
    let mut mmproj = Vec::new();
    for f in files.iter().filter(|f| f.path.to_lowercase().ends_with(".gguf")) {
        if models::is_mmproj(&f.path) {
            mmproj.push(f.clone());
            continue;
        }
        if models::is_aux_gguf(&f.path) {
            continue;
        }
        groups.entry(models::split_base(&f.path)).or_default().push(f.clone());
    }
    let mut variants: Vec<GgufVariant> = groups
        .into_iter()
        .map(|(name, mut files)| {
            files.sort_by(|a, b| a.path.cmp(&b.path));
            let quant = models::quant_from_name(&name);
            GgufVariant {
                bits: quant.as_deref().map(models::bits_per_weight).unwrap_or(8.0),
                size: files.iter().map(|f| f.size).sum(),
                quant,
                name,
                files,
            }
        })
        .collect();
    variants.sort_by_key(|v| v.size);
    (variants, mmproj)
}

fn suggest_kind(model: &HubModel, files: &[HubFile], gguf_arch: Option<&str>) -> ModelKind {
    let tag = model.pipeline_tag.as_deref().unwrap_or("");
    let id = model.id.to_lowercase();
    if tag == "automatic-speech-recognition" || (id.contains("whisper") && files.iter().any(|f| f.path.ends_with(".bin"))) {
        return ModelKind::Speech;
    }
    if tag.contains("to-video") || id.contains("wan2") || id.contains("ltx-video") || id.contains("hunyuanvideo") {
        return ModelKind::Video;
    }
    if tag == "text-to-image" || tag == "image-to-image" {
        return ModelKind::Image;
    }
    if let Some(a) = gguf_arch {
        let m = GgufMeta { architecture: Some(a.to_string()), ..Default::default() };
        if m.is_diffusion() {
            return if a == "wan" || a == "ltxv" || a == "hyvid" { ModelKind::Video } else { ModelKind::Image };
        }
        return ModelKind::Llm;
    }
    if files.iter().any(|f| f.path.ends_with(".gguf")) {
        ModelKind::Llm
    } else {
        ModelKind::Image
    }
}

impl Hub {
    pub fn new(http: reqwest::Client, endpoint: String, token: Option<String>) -> Hub {
        Hub { http, endpoint, token }
    }

    fn auth_headers(&self) -> HeaderMap {
        let mut h = HeaderMap::new();
        if let Some(t) = &self.token {
            if let Ok(v) = HeaderValue::from_str(&format!("Bearer {t}")) {
                h.insert(AUTHORIZATION, v);
            }
        }
        h
    }

    pub fn file_url(&self, repo: &str, path: &str) -> String {
        format!("{}/{}/resolve/main/{}", self.endpoint, repo, encode_path(path))
    }

    pub fn auth_header_value(&self) -> Option<String> {
        self.token.as_ref().map(|t| format!("Bearer {t}"))
    }

    async fn get_json(&self, url: &str, query: &[(&str, String)]) -> AppResult<(Value, Option<String>)> {
        let resp = self.http.get(url).headers(self.auth_headers()).query(query).send().await?;
        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(AppError::msg("Access denied by Hugging Face: this model is gated or private. Add an access token in Settings and accept the license on the model page."));
        }
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(AppError::NotFound(url.to_string()));
        }
        let next = resp
            .headers()
            .get(reqwest::header::LINK)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_next_link);
        let resp = resp.error_for_status()?;
        Ok((resp.json().await?, next))
    }

    pub async fn search(&self, query: &str, task: SearchTask, sort: &str, limit: u32) -> AppResult<Vec<HubModel>> {
        let mut q: Vec<(&str, String)> = vec![
            ("sort", if sort.is_empty() { "downloads".into() } else { sort.to_string() }),
            ("direction", "-1".into()),
            ("limit", limit.clamp(1, 100).to_string()),
        ];
        let text = query.trim();
        match task {
            SearchTask::Llm => q.push(("filter", "gguf".into())),
            SearchTask::Image => q.push(("pipeline_tag", "text-to-image".into())),
            SearchTask::Video => q.push(("pipeline_tag", "text-to-video".into())),
            SearchTask::Speech => {
                q.push(("search", if text.is_empty() { "whisper".into() } else { format!("whisper {text}").trim().to_string() }));
            }
            SearchTask::Any => {}
        }
        if !text.is_empty() && task != SearchTask::Speech {
            q.push(("search", text.to_string()));
        }
        let (v, _) = self.get_json(&format!("{}/api/models", self.endpoint), &q).await?;
        let mut list: Vec<HubModel> = v.as_array().map(|a| a.iter().filter_map(parse_model).collect()).unwrap_or_default();
        if task == SearchTask::Llm {
            list.retain(|m| !m.pipeline_tag.as_deref().is_some_and(|t| NON_LLM_TAGS.contains(&t)));
        }
        if task == SearchTask::Speech {
            list.retain(|m| m.id.to_lowercase().contains("whisper"));
        }
        Ok(list)
    }

    /// All files of a repository (recursive, follows pagination).
    pub async fn list_files(&self, repo: &str) -> AppResult<Vec<HubFile>> {
        let mut url = format!("{}/api/models/{}/tree/main", self.endpoint, repo);
        let mut query = vec![("recursive", "true".to_string())];
        let mut out = Vec::new();
        for _ in 0..50 {
            let (v, next) = self.get_json(&url, &query).await?;
            for item in v.as_array().into_iter().flatten() {
                if item.get("type").and_then(Value::as_str) != Some("file") {
                    continue;
                }
                let Some(path) = item.get("path").and_then(Value::as_str) else { continue };
                let lfs = item.get("lfs");
                out.push(HubFile {
                    path: path.to_string(),
                    size: lfs.and_then(|l| l.get("size")).and_then(Value::as_u64).or_else(|| item.get("size").and_then(Value::as_u64)).unwrap_or(0),
                    sha256: lfs.and_then(|l| l.get("oid")).and_then(Value::as_str).map(str::to_string),
                });
            }
            match next {
                Some(n) => {
                    url = n;
                    query.clear();
                }
                None => break,
            }
        }
        Ok(out)
    }

    pub async fn details(&self, repo: &str) -> AppResult<HubDetails> {
        let (info, _) = self.get_json(&format!("{}/api/models/{}", self.endpoint, repo), &[]).await?;
        let model = parse_model(&info).ok_or_else(|| AppError::msg("Unexpected response from Hugging Face"))?;
        let files = self.list_files(repo).await?;
        let gguf = info.get("gguf").map(|g| HubGgufInfo {
            architecture: g.get("architecture").and_then(Value::as_str).map(str::to_string),
            context_length: g.get("context_length").and_then(Value::as_u64),
            total_params: g.get("total").and_then(Value::as_u64),
        });
        let card = info.get("cardData");
        let license = card
            .and_then(|c| c.get("license"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| model.tags.iter().find_map(|t| t.strip_prefix("license:").map(str::to_string)));
        let (variants, mmproj) = group_variants(&files);
        let suggested_kind = suggest_kind(&model, &files, gguf.as_ref().and_then(|g| g.architecture.as_deref()));
        Ok(HubDetails {
            license,
            description: card.and_then(|c| c.get("base_model")).and_then(|b| b.as_str().map(str::to_string)),
            gguf,
            variants,
            mmproj,
            suggested_kind,
            files,
            model,
        })
    }

    /// Read GGUF metadata of a remote file by fetching only its first bytes.
    pub async fn remote_gguf_meta(&self, repo: &str, path: &str) -> AppResult<GgufMeta> {
        let mut headers = self.auth_headers();
        headers.insert(RANGE, HeaderValue::from_static("bytes=0-2097151"));
        let resp = self.http.get(self.file_url(repo, path)).headers(headers).send().await?.error_for_status()?;
        let bytes = resp.bytes().await?;
        let (meta, _) = gguf::parse(&bytes[..]).map_err(|e| AppError::msg(format!("Cannot read GGUF header: {e}")))?;
        Ok(meta)
    }

    /// Check that a token is valid; returns the account name.
    pub async fn whoami(&self) -> AppResult<String> {
        let (v, _) = self.get_json(&format!("{}/api/whoami-v2", self.endpoint), &[]).await?;
        Ok(v.get("name").and_then(Value::as_str).unwrap_or("?").to_string())
    }
}

fn parse_next_link(h: &str) -> Option<String> {
    h.split(',').find_map(|part| {
        let part = part.trim();
        if part.contains("rel=\"next\"") {
            let start = part.find('<')? + 1;
            let end = part.find('>')?;
            Some(part[start..end].to_string())
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(path: &str, gb: f64) -> HubFile {
        HubFile { path: path.into(), size: (gb * 1e9) as u64, sha256: None }
    }

    #[test]
    fn groups_split_and_aux_files() {
        let files = vec![
            f("README.md", 0.0),
            f("Qwen4-35B-A3B-Q4_K_M-00001-of-00003.gguf", 0.01),
            f("Qwen4-35B-A3B-Q4_K_M-00002-of-00003.gguf", 27.99),
            f("Qwen4-35B-A3B-Q4_K_M-00003-of-00003.gguf", 4.9),
            f("Qwen4-35B-A3B-Q8_0.gguf", 40.0),
            f("mmproj-Qwen4-35B-A3B-Q8_0.gguf", 0.6),
            f("mtp-Qwen4-35B-A3B-Q4_0.gguf", 1.0),
        ];
        let (v, mm) = group_variants(&files);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].quant.as_deref(), Some("Q4_K_M"));
        assert_eq!(v[0].files.len(), 3);
        assert!((v[0].size as f64 / 1e9 - 32.9).abs() < 0.01);
        assert_eq!(mm.len(), 1);
    }

    #[test]
    fn link_header() {
        let h = r#"<https://huggingface.co/api/models/x/tree/main?cursor=abc>; rel="next""#;
        assert_eq!(parse_next_link(h).as_deref(), Some("https://huggingface.co/api/models/x/tree/main?cursor=abc"));
    }

    #[test]
    fn encodes_paths() {
        assert_eq!(encode_path("split_files/vae/a b.safetensors"), "split_files/vae/a%20b.safetensors");
    }
}

/// Live tests against huggingface.co: `cargo test -- --ignored hub_live`.
#[cfg(test)]
mod live_tests {
    use super::*;

    fn hub() -> Hub {
        Hub::new(http_client(), "https://huggingface.co".into(), None)
    }

    #[tokio::test]
    #[ignore]
    async fn hub_live_search_and_details() {
        let h = hub();
        let found = h.search("qwen", SearchTask::Llm, "downloads", 10).await.unwrap();
        assert!(!found.is_empty());
        let d = h.details("ggml-org/Qwen3.5-0.8B-GGUF").await.unwrap();
        assert_eq!(d.suggested_kind, ModelKind::Llm);
        assert!(!d.variants.is_empty());
        assert!(!d.mmproj.is_empty());
        assert!(d.variants.iter().all(|v| v.files.iter().all(|f| f.sha256.is_some())));
        let meta = h.remote_gguf_meta("ggml-org/Qwen3.5-0.8B-GGUF", &d.variants[0].files[0].path).await.unwrap();
        println!("{meta:?}");
        assert!(meta.block_count.is_some());
        assert!(meta.kv_cache_bytes(4096).is_some() || meta.head_count.is_some());
        let w = h.search("", SearchTask::Speech, "downloads", 20).await.unwrap();
        assert!(w.iter().all(|m| m.id.to_lowercase().contains("whisper")));
        let img = h.details("leejet/Z-Image-Turbo-GGUF").await.unwrap();
        println!("z-image kind={:?} variants={}", img.suggested_kind, img.variants.len());
    }

    /// Every curated language model resolves to downloadable GGUF variants with readable metadata.
    #[tokio::test]
    #[ignore]
    async fn hub_live_catalog_llms() {
        let h = hub();
        for m in &crate::catalog::CATALOG.llm {
            let d = h.details(&m.repo).await.unwrap_or_else(|e| panic!("{}: {e}", m.repo));
            assert!(!d.variants.is_empty(), "{}: no GGUF variants", m.repo);
            let small = d.variants.iter().find(|v| v.bits <= 5.0).unwrap_or(&d.variants[0]);
            let meta = h.remote_gguf_meta(&m.repo, &small.files[0].path).await.unwrap_or_else(|e| panic!("{}: {e}", m.repo));
            assert!(meta.block_count.is_some(), "{}: no block count", m.repo);
            let quants: Vec<_> = d.variants.iter().map(|v| v.quant.clone().unwrap_or_else(|| "?".into())).collect();
            println!("{:40} {} | {} | ctx {:?} | mmproj {}", m.repo, meta.architecture.unwrap_or_default(), quants.join(" "), meta.context_length, d.mmproj.len());
        }
    }
}
