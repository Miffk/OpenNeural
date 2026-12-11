//! LLM runtime: manages a local `llama-server` process and streams chat
//! completions from its OpenAI-compatible endpoint.

use super::{split_args, LogBuffer};
use crate::engines;
use crate::error::{AppError, AppResult};
use crate::library::LibraryModel;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Child;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LoadOptions {
    pub context: u32,
    /// Layers to offload to the GPU; `-1` = all.
    pub gpu_layers: i32,
    pub threads: u32,
    pub extra_args: Option<String>,
    pub use_mmproj: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmStatus {
    pub model_id: String,
    pub model_name: String,
    pub options: LoadOptions,
    pub port: u16,
    pub load_secs: f64,
    pub vision: bool,
}

struct Loaded {
    status: LlmStatus,
    child: Child,
    log: LogBuffer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTurn {
    pub role: String,
    pub content: String,
    /// Data URIs of attached images (vision models).
    #[serde(default)]
    pub images: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SamplingParams {
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenStats {
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: u64,
    pub tokens_per_sec: Option<f64>,
    pub prompt_tokens_per_sec: Option<f64>,
    pub ttft_ms: Option<u64>,
    pub total_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ChatEvent {
    Token { text: String },
    Reasoning { text: String },
    Done { content: String, reasoning: String, stats: GenStats },
    Error { message: String },
}

pub struct LlmRuntime {
    current: Mutex<Option<Loaded>>,
    http: reqwest::Client,
    generation: std::sync::Mutex<Option<CancellationToken>>,
}

fn free_port() -> AppResult<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(l.local_addr()?.port())
}

fn spawn_log_reader<R: tokio::io::AsyncRead + Unpin + Send + 'static>(r: R, log: LogBuffer) {
    tokio::spawn(async move {
        let mut lines = BufReader::new(r).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            log.push(line);
        }
    });
}

pub fn build_args(model: &LibraryModel, opts: &LoadOptions, port: u16) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "-m".into(),
        path_str(&model.path),
        "--host".into(),
        "127.0.0.1".into(),
        "--port".into(),
        port.to_string(),
        "-c".into(),
        opts.context.to_string(),
        "-ngl".into(),
        if opts.gpu_layers < 0 { "999".into() } else { opts.gpu_layers.to_string() },
        "-t".into(),
        opts.threads.to_string(),
        "--jinja".into(),
        "--no-webui".into(),
    ];
    if opts.use_mmproj {
        if let Some(mm) = &model.mmproj {
            a.push("--mmproj".into());
            a.push(path_str(mm));
        }
    }
    if let Some(extra) = &opts.extra_args {
        a.extend(split_args(extra));
    }
    a
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl LlmRuntime {
    pub fn new(http: reqwest::Client) -> LlmRuntime {
        LlmRuntime { current: Mutex::new(None), http, generation: std::sync::Mutex::new(None) }
    }

    pub async fn status(&self) -> Option<LlmStatus> {
        let mut cur = self.current.lock().await;
        if let Some(l) = cur.as_mut() {
            if let Ok(Some(_)) = l.child.try_wait() {
                *cur = None;
                return None;
            }
            return Some(l.status.clone());
        }
        None
    }

    pub async fn logs(&self) -> Vec<String> {
        self.current.lock().await.as_ref().map(|l| l.log.all()).unwrap_or_default()
    }

    pub async fn unload(&self) {
        if let Some(mut l) = self.current.lock().await.take() {
            let _ = l.child.kill().await;
        }
    }

    /// Start llama-server for `model` (no-op if already loaded with the same options).
    pub async fn load(&self, exe: &Path, model: &LibraryModel, opts: LoadOptions) -> AppResult<LlmStatus> {
        let mut cur = self.current.lock().await;
        if let Some(l) = cur.as_mut() {
            let alive = matches!(l.child.try_wait(), Ok(None));
            if alive && l.status.model_id == model.id && l.status.options == opts {
                return Ok(l.status.clone());
            }
            let _ = l.child.kill().await;
            *cur = None;
        }
        if !model.path.exists() {
            return Err(AppError::msg(format!("Model file not found: {}", model.path.display())));
        }
        let port = free_port()?;
        let args = build_args(model, &opts, port);
        log::info!("starting llama-server {}", args.join(" "));
        let mut cmd = engines::command(exe);
        cmd.args(&args).stdout(Stdio::piped()).stderr(Stdio::piped());
        let started = Instant::now();
        let mut child = cmd.spawn().map_err(|e| AppError::msg(format!("Cannot start llama-server ({}): {e}", exe.display())))?;
        let log = LogBuffer::default();
        if let Some(o) = child.stdout.take() {
            spawn_log_reader(o, log.clone());
        }
        if let Some(e) = child.stderr.take() {
            spawn_log_reader(e, log.clone());
        }
        let health = format!("http://127.0.0.1:{port}/health");
        let deadline = Instant::now() + Duration::from_secs(600);
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                return Err(AppError::msg(format!("llama-server exited ({status}) while loading the model:\n{}", log.tail(25))));
            }
            if let Ok(r) = self.http.get(&health).timeout(Duration::from_secs(2)).send().await {
                if r.status().is_success() {
                    break;
                }
            }
            if Instant::now() > deadline {
                let _ = child.kill().await;
                return Err(AppError::msg(format!("Timed out waiting for the model to load:\n{}", log.tail(25))));
            }
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
        let status = LlmStatus {
            model_id: model.id.clone(),
            model_name: model.name.clone(),
            vision: opts.use_mmproj && model.mmproj.is_some(),
            options: opts,
            port,
            load_secs: started.elapsed().as_secs_f64(),
        };
        *cur = Some(Loaded { status: status.clone(), child, log });
        Ok(status)
    }

    pub fn stop_generation(&self) {
        if let Some(t) = self.generation.lock().unwrap().take() {
            t.cancel();
        }
    }

    /// One non-streamed chat completion with raw OpenAI-style `messages`; returns the content.
    /// With `json`, the server constrains the output to a JSON object.
    pub async fn complete(&self, messages: Vec<Value>, temperature: f32, max_tokens: u32, json: bool) -> AppResult<String> {
        let port = self.status().await.map(|s| s.port).ok_or_else(|| AppError::msg("No model is loaded"))?;
        let mut body = json!({"messages": messages, "temperature": temperature, "max_tokens": max_tokens});
        if json {
            body["response_format"] = json!({"type": "json_object"});
        }
        let resp = self.http.post(format!("http://127.0.0.1:{port}/v1/chat/completions")).json(&body).send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::msg(format!("llama-server error {status}: {text}")));
        }
        let v: Value = resp.json().await?;
        let choice = &v["choices"][0];
        if choice["finish_reason"] == "length" {
            return Err(AppError::msg("The language model's answer was cut off (max tokens)"));
        }
        choice["message"]["content"].as_str().map(str::to_string).ok_or_else(|| AppError::msg("The language model returned no text"))
    }

    /// Stream a chat completion. `on_event` receives tokens as they arrive.
    pub async fn chat<F: FnMut(ChatEvent) + Send>(&self, turns: &[ChatTurn], params: &SamplingParams, mut on_event: F) -> AppResult<(String, String, GenStats)> {
        let port = self.status().await.map(|s| s.port).ok_or_else(|| AppError::msg("No model is loaded"))?;
        let cancel = CancellationToken::new();
        *self.generation.lock().unwrap() = Some(cancel.clone());

        let messages: Vec<Value> = turns
            .iter()
            .map(|t| {
                if t.images.is_empty() {
                    json!({"role": t.role, "content": t.content})
                } else {
                    let mut parts = vec![json!({"type": "text", "text": t.content})];
                    parts.extend(t.images.iter().map(|u| json!({"type": "image_url", "image_url": {"url": u}})));
                    json!({"role": t.role, "content": parts})
                }
            })
            .collect();
        let mut body = json!({"messages": messages, "stream": true, "cache_prompt": true});
        if let Some(t) = params.temperature {
            body["temperature"] = json!(t);
        }
        if let Some(p) = params.top_p {
            body["top_p"] = json!(p);
        }
        if let Some(m) = params.max_tokens {
            body["max_tokens"] = json!(m);
        }

        let start = Instant::now();
        let resp = self.http.post(format!("http://127.0.0.1:{port}/v1/chat/completions")).json(&body).send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::msg(format!("llama-server error {status}: {text}")));
        }
        let mut stream = resp.bytes_stream();
        let mut buf = String::new();
        let mut content = String::new();
        let mut reasoning = String::new();
        let mut stats = GenStats::default();
        let mut ttft: Option<u64> = None;
        let mut tokens: u64 = 0;
        'outer: loop {
            let chunk = tokio::select! {
                c = stream.next() => c,
                _ = cancel.cancelled() => break 'outer,
            };
            let Some(chunk) = chunk else { break };
            buf.push_str(&String::from_utf8_lossy(&chunk?));
            while let Some(pos) = buf.find('\n') {
                let line = buf[..pos].trim().to_string();
                buf.drain(..=pos);
                let Some(data) = line.strip_prefix("data:") else { continue };
                let data = data.trim();
                if data == "[DONE]" {
                    break 'outer;
                }
                let Ok(v) = serde_json::from_str::<Value>(data) else { continue };
                if let Some(err) = v.get("error") {
                    return Err(AppError::msg(err.get("message").and_then(Value::as_str).unwrap_or("generation error").to_string()));
                }
                let delta = &v["choices"][0]["delta"];
                if let Some(r) = delta.get("reasoning_content").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    ttft.get_or_insert(start.elapsed().as_millis() as u64);
                    tokens += 1;
                    reasoning.push_str(r);
                    on_event(ChatEvent::Reasoning { text: r.to_string() });
                }
                if let Some(c) = delta.get("content").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    ttft.get_or_insert(start.elapsed().as_millis() as u64);
                    tokens += 1;
                    content.push_str(c);
                    on_event(ChatEvent::Token { text: c.to_string() });
                }
                if let Some(t) = v.get("timings") {
                    stats.prompt_tokens = t.get("prompt_n").and_then(Value::as_u64);
                    stats.tokens_per_sec = t.get("predicted_per_second").and_then(Value::as_f64);
                    stats.prompt_tokens_per_sec = t.get("prompt_per_second").and_then(Value::as_f64);
                    if let Some(n) = t.get("predicted_n").and_then(Value::as_u64) {
                        tokens = tokens.max(n);
                    }
                }
            }
        }
        *self.generation.lock().unwrap() = None;
        stats.completion_tokens = tokens;
        stats.ttft_ms = ttft;
        stats.total_ms = start.elapsed().as_millis() as u64;
        if stats.tokens_per_sec.is_none() {
            let gen_ms = stats.total_ms.saturating_sub(ttft.unwrap_or(0)).max(1);
            stats.tokens_per_sec = Some(tokens as f64 * 1000.0 / gen_ms as f64);
        }
        on_event(ChatEvent::Done { content: content.clone(), reasoning: reasoning.clone(), stats: stats.clone() });
        Ok((content, reasoning, stats))
    }
}

/// Shared handle.
pub type SharedLlm = Arc<LlmRuntime>;

