//! Image and video generation with `sd-cli` (stable-diffusion.cpp).

use super::{random_seed, split_args, LogBuffer};
use crate::engines;
use crate::error::{AppError, AppResult};
use crate::library::Pipeline;
use crate::models::ComponentRole;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::AsyncReadExt;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GenMode {
    Image,
    Video,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenRequest {
    pub mode: GenMode,
    pub prompt: String,
    #[serde(default)]
    pub negative_prompt: String,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub cfg_scale: f32,
    /// `-1` = random.
    pub seed: i64,
    #[serde(default)]
    pub sampler: Option<String>,
    #[serde(default = "one")]
    pub batch: u32,
    /// Image-to-image / image-to-video start image.
    #[serde(default)]
    pub init_image: Option<PathBuf>,
    #[serde(default)]
    pub strength: Option<f32>,
    #[serde(default)]
    pub frames: Option<u32>,
    #[serde(default)]
    pub fps: Option<u32>,
    #[serde(default)]
    pub flow_shift: Option<f32>,
    /// Extra `sd-cli` flags (`--offload-to-cpu`, `--vae-tiling`, …).
    #[serde(default)]
    pub flags: Vec<String>,
    #[serde(default)]
    pub extra_args: Option<String>,
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenProgress {
    /// loading | sampling | decoding | saving
    pub stage: String,
    pub step: u32,
    pub total: u32,
    pub speed: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenResult {
    pub outputs: Vec<PathBuf>,
    pub seed: i64,
    pub elapsed_secs: f64,
    pub command: String,
}

static STEP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\d+)/(\d+)\s*-\s*([\d.]+\s*(?:it/s|s/it|MB/s|GB/s))").unwrap());

/// Parse one console fragment of sd-cli into a progress update.
pub fn parse_progress(line: &str) -> Option<GenProgress> {
    if let Some(c) = STEP_RE.captures(line) {
        let speed = c[3].replace(' ', "");
        let stage = if speed.ends_with("MB/s") || speed.ends_with("GB/s") { "loading" } else { "sampling" };
        return Some(GenProgress { stage: stage.into(), step: c[1].parse().ok()?, total: c[2].parse().ok()?, speed: Some(speed) });
    }
    let l = line.to_lowercase();
    if l.contains("decoding") || l.contains("decode_first_stage") || l.contains("vae decode") {
        return Some(GenProgress { stage: "decoding".into(), step: 0, total: 0, speed: None });
    }
    if l.contains("save result") || l.contains("saving") {
        return Some(GenProgress { stage: "saving".into(), step: 0, total: 0, speed: None });
    }
    if l.contains("loading") && l.contains("model") {
        return Some(GenProgress { stage: "loading".into(), step: 0, total: 0, speed: None });
    }
    None
}

pub fn build_args(pipeline: &Pipeline, req: &GenRequest, out: &Path, seed: i64, threads: u32) -> AppResult<Vec<String>> {
    let mut a: Vec<String> = vec!["-M".into(), if req.mode == GenMode::Video { "vid_gen".into() } else { "img_gen".into() }];
    if !pipeline.components.contains_key(&ComponentRole::Model) && !pipeline.components.contains_key(&ComponentRole::DiffusionModel) {
        return Err(AppError::msg("The pipeline has no main model file"));
    }
    for (role, path) in &pipeline.components {
        if let Some(flag) = role.sd_flag() {
            if !path.exists() {
                return Err(AppError::msg(format!("Missing pipeline file: {}", path.display())));
            }
            a.push(flag.into());
            a.push(path.to_string_lossy().into_owned());
        }
    }
    a.extend(["-p".into(), req.prompt.clone()]);
    if !req.negative_prompt.trim().is_empty() {
        a.extend(["-n".into(), req.negative_prompt.clone()]);
    }
    a.extend([
        "-W".into(),
        req.width.to_string(),
        "-H".into(),
        req.height.to_string(),
        "--steps".into(),
        req.steps.to_string(),
        "--cfg-scale".into(),
        format!("{}", req.cfg_scale),
        "-s".into(),
        seed.to_string(),
        "-t".into(),
        threads.to_string(),
        "-o".into(),
        out.to_string_lossy().into_owned(),
    ]);
    if let Some(s) = req.sampler.as_ref().filter(|s| !s.is_empty()) {
        a.extend(["--sampling-method".into(), s.clone()]);
    }
    if req.mode == GenMode::Image && req.batch > 1 {
        a.extend(["-b".into(), req.batch.to_string()]);
    }
    if let Some(img) = &req.init_image {
        a.extend(["-i".into(), img.to_string_lossy().into_owned()]);
        if let (Some(s), GenMode::Image) = (req.strength, req.mode) {
            a.extend(["--strength".into(), format!("{s}")]);
        }
    }
    if req.mode == GenMode::Video {
        a.extend(["--video-frames".into(), req.frames.unwrap_or(33).to_string(), "--fps".into(), req.fps.unwrap_or(16).to_string()]);
    }
    if let Some(fs) = req.flow_shift {
        a.extend(["--flow-shift".into(), format!("{fs}")]);
    }
    for f in &req.flags {
        if !a.contains(f) {
            a.push(f.clone());
        }
    }
    if let Some(extra) = &req.extra_args {
        a.extend(split_args(extra));
    }
    Ok(a)
}

/// Output files written by sd-cli for a given `-o` path (batches add suffixes).
fn collect_outputs(out: &Path, batch: u32) -> Vec<PathBuf> {
    if out.exists() && batch <= 1 {
        return vec![out.to_path_buf()];
    }
    let (Some(dir), Some(stem), ext) = (out.parent(), out.file_stem().and_then(|s| s.to_str()), out.extension().and_then(|e| e.to_str()).unwrap_or("png")) else {
        return vec![];
    };
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(stem) && n.ends_with(&format!(".{ext}"))))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

pub async fn generate<F: FnMut(GenProgress) + Send>(
    exe: &Path,
    pipeline: &Pipeline,
    req: &GenRequest,
    out_dir: &Path,
    threads: u32,
    cancel: CancellationToken,
    mut progress: F,
) -> AppResult<GenResult> {
    std::fs::create_dir_all(out_dir)?;
    let started = std::time::Instant::now();
    let seed = if req.seed < 0 { random_seed() } else { req.seed };
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let ext = if req.mode == GenMode::Video { "webm" } else { "png" };
    let out = out_dir.join(format!("{}-{stamp}-{seed}.{ext}", if req.mode == GenMode::Video { "video" } else { "image" }));
    let args = build_args(pipeline, req, &out, seed, threads)?;
    let command = format!("{} {}", exe.display(), args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() }).collect::<Vec<_>>().join(" "));
    log::info!("{command}");
    let mut cmd = engines::command(exe);
    cmd.args(&args).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| AppError::msg(format!("Cannot start sd-cli: {e}")))?;
    let log = LogBuffer::default();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<GenProgress>();
    // sd-cli redraws its progress bar with '\r', so read raw bytes.
    for stream in [child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>), child.stderr.take().map(|s| Box::new(s) as _)]
        .into_iter()
        .flatten()
    {
        let tx = tx.clone();
        let log = log.clone();
        tokio::spawn(async move {
            let mut s = stream;
            let mut buf = [0u8; 4096];
            let mut pending = String::new();
            while let Ok(n) = s.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                pending.push_str(&String::from_utf8_lossy(&buf[..n]));
                while let Some(pos) = pending.find(['\r', '\n']) {
                    let line: String = pending.drain(..=pos).collect();
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    if let Some(p) = parse_progress(line) {
                        let _ = tx.send(p);
                    }
                    if !line.contains('|') {
                        log.push(line.to_string());
                    }
                }
            }
        });
    }
    drop(tx);
    let status = loop {
        tokio::select! {
            p = rx.recv() => if let Some(p) = p { progress(p) },
            s = child.wait() => break s?,
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                let _ = std::fs::remove_file(&out);
                return Err(AppError::Cancelled);
            }
        }
    };
    if !status.success() {
        return Err(AppError::msg(format!("sd-cli failed ({status}):\n{}", log.tail(20))));
    }
    let mut outputs = collect_outputs(&out, req.batch);
    if outputs.is_empty() && req.mode == GenMode::Video {
        // Older builds ignore the extension and write .avi
        let avi = out.with_extension("avi");
        if avi.exists() {
            outputs.push(avi);
        }
    }
    if outputs.is_empty() {
        return Err(AppError::msg(format!("sd-cli finished but produced no file:\n{}", log.tail(20))));
    }
    Ok(GenResult { outputs, seed, elapsed_secs: started.elapsed().as_secs_f64(), command })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_parsing() {
        let p = parse_progress("  |==========>         | 5/20 - 1.25it/s").unwrap();
        assert_eq!((p.stage.as_str(), p.step, p.total), ("sampling", 5, 20));
        let p = parse_progress("|#####     | 120/400 - 512.00MB/s").unwrap();
        assert_eq!(p.stage, "loading");
        let p = parse_progress("|===| 3/4 - 2.50s/it 00:02").unwrap();
        assert_eq!(p.speed.as_deref(), Some("2.50s/it"));
        assert!(parse_progress("random log line").is_none());
    }

    #[test]
    fn args_for_video() {
        let dir = std::env::temp_dir().join(format!("on-sd-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let dm = dir.join("wan.safetensors");
        let vae = dir.join("vae.safetensors");
        std::fs::write(&dm, b"x").unwrap();
        std::fs::write(&vae, b"x").unwrap();
        let mut p = Pipeline::default();
        p.components.insert(ComponentRole::DiffusionModel, dm);
        p.components.insert(ComponentRole::Vae, vae);
        let req = GenRequest {
            mode: GenMode::Video,
            prompt: "a cat".into(),
            negative_prompt: String::new(),
            width: 832,
            height: 480,
            steps: 20,
            cfg_scale: 6.0,
            seed: 1,
            sampler: Some("euler".into()),
            batch: 1,
            init_image: None,
            strength: None,
            frames: Some(33),
            fps: Some(16),
            flow_shift: None,
            flags: vec!["--offload-to-cpu".into()],
            extra_args: None,
        };
        let a = build_args(&p, &req, &dir.join("o.webm"), 1, 8).unwrap();
        let s = a.join(" ");
        assert!(s.starts_with("-M vid_gen"));
        assert!(s.contains("--diffusion-model"));
        assert!(s.contains("--video-frames 33"));
        assert!(s.contains("--offload-to-cpu"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
