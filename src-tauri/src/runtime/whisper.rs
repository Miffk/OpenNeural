//! Speech recognition with `whisper-cli` (whisper.cpp).

use super::LogBuffer;
use crate::engines;
use crate::error::{AppError, AppResult};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeOptions {
    /// Language code or `auto`.
    pub language: String,
    pub translate: bool,
    pub threads: u32,
    #[serde(default)]
    pub use_gpu: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub text: String,
    pub language: Option<String>,
    pub segments: Vec<Segment>,
    pub elapsed_secs: f64,
}

/// Formats whisper.cpp decodes natively (miniaudio + stb_vorbis).
const NATIVE_EXTS: &[&str] = &["wav", "mp3", "flac", "ogg"];

static PROGRESS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"progress\s*=\s*(\d+)%").unwrap());

pub fn find_ffmpeg() -> Option<PathBuf> {
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

/// Convert unsupported audio/video files to 16 kHz mono WAV with ffmpeg.
async fn ensure_supported(input: &Path, tmp_dir: &Path) -> AppResult<(PathBuf, Option<PathBuf>)> {
    let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if NATIVE_EXTS.contains(&ext.as_str()) {
        return Ok((input.to_path_buf(), None));
    }
    let ffmpeg = find_ffmpeg().ok_or_else(|| {
        AppError::msg(format!("The .{ext} format needs FFmpeg for conversion. Install FFmpeg (and add it to PATH) or use WAV / MP3 / FLAC / OGG files."))
    })?;
    std::fs::create_dir_all(tmp_dir)?;
    let out = tmp_dir.join(format!("whisper-{}.wav", uuid::Uuid::new_v4()));
    let mut cmd = engines::command(&ffmpeg);
    cmd.args(["-y", "-i"]).arg(input).args(["-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le"]).arg(&out);
    cmd.stdout(Stdio::null()).stderr(Stdio::piped());
    let o = cmd.output().await?;
    if !o.status.success() {
        return Err(AppError::msg(format!("FFmpeg failed: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or(""))));
    }
    Ok((out.clone(), Some(out)))
}

pub fn parse_json_output(v: &Value) -> (Vec<Segment>, Option<String>) {
    let segments = v
        .get("transcription")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    Some(Segment {
                        start_ms: s.get("offsets")?.get("from")?.as_u64()?,
                        end_ms: s.get("offsets")?.get("to")?.as_u64()?,
                        text: s.get("text")?.as_str()?.trim().to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let lang = v.get("result").and_then(|r| r.get("language")).and_then(Value::as_str).map(str::to_string);
    (segments, lang)
}

pub async fn transcribe<F: FnMut(u32) + Send>(
    exe: &Path,
    model: &Path,
    audio: &Path,
    opts: &TranscribeOptions,
    tmp_dir: &Path,
    cancel: CancellationToken,
    mut progress: F,
) -> AppResult<Transcript> {
    let started = std::time::Instant::now();
    let (input, converted) = ensure_supported(audio, tmp_dir).await?;
    std::fs::create_dir_all(tmp_dir)?;
    let out_base = tmp_dir.join(format!("transcript-{}", uuid::Uuid::new_v4()));
    let mut cmd = engines::command(exe);
    cmd.arg("-m").arg(model).arg("-f").arg(&input);
    cmd.args(["-l", if opts.language.is_empty() { "auto" } else { &opts.language }]);
    cmd.args(["-t", &opts.threads.to_string(), "-oj", "-pp"]).arg("-of").arg(&out_base);
    if opts.translate {
        cmd.arg("-tr");
    }
    if !opts.use_gpu {
        cmd.arg("-ng");
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| AppError::msg(format!("Cannot start whisper-cli: {e}")))?;
    let log = LogBuffer::default();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<u32>();
    if let Some(err) = child.stderr.take() {
        let log = log.clone();
        let tx = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                if let Some(c) = PROGRESS_RE.captures(&l) {
                    let _ = tx.send(c[1].parse().unwrap_or(0));
                }
                log.push(l);
            }
        });
    }
    if let Some(out) = child.stdout.take() {
        let log = log.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                log.push(l);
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
                if let Some(c) = &converted { let _ = std::fs::remove_file(c); }
                return Err(AppError::Cancelled);
            }
        }
    };
    if let Some(c) = &converted {
        let _ = std::fs::remove_file(c);
    }
    if !status.success() {
        return Err(AppError::msg(format!("whisper-cli failed ({status}):\n{}", log.tail(15))));
    }
    let json_path = PathBuf::from(format!("{}.json", out_base.display()));
    let text = std::fs::read_to_string(&json_path).map_err(|_| AppError::msg(format!("whisper-cli produced no output:\n{}", log.tail(15))))?;
    let _ = std::fs::remove_file(&json_path);
    let v: Value = serde_json::from_str(&text)?;
    let (segments, language) = parse_json_output(&v);
    progress(100);
    Ok(Transcript {
        text: segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" "),
        language,
        segments,
        elapsed_secs: started.elapsed().as_secs_f64(),
    })
}

fn ts(ms: u64, sep: char) -> String {
    format!("{:02}:{:02}:{:02}{}{:03}", ms / 3_600_000, (ms / 60_000) % 60, (ms / 1000) % 60, sep, ms % 1000)
}

/// Render a transcript as `txt`, `srt` or `vtt`.
pub fn render(t: &Transcript, format: &str) -> String {
    match format {
        "srt" => t
            .segments
            .iter()
            .enumerate()
            .map(|(i, s)| format!("{}\n{} --> {}\n{}\n", i + 1, ts(s.start_ms, ','), ts(s.end_ms, ','), s.text))
            .collect::<Vec<_>>()
            .join("\n"),
        "vtt" => {
            let mut out = String::from("WEBVTT\n\n");
            for s in &t.segments {
                out.push_str(&format!("{} --> {}\n{}\n\n", ts(s.start_ms, '.'), ts(s.end_ms, '.'), s.text));
            }
            out
        }
        _ => t.segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_whisper_json() {
        let v: Value = serde_json::from_str(
            r#"{"result":{"language":"ru"},"transcription":[{"offsets":{"from":0,"to":2500},"text":" Привет"},{"offsets":{"from":2500,"to":61000},"text":" мир"}]}"#,
        )
        .unwrap();
        let (s, l) = parse_json_output(&v);
        assert_eq!(l.as_deref(), Some("ru"));
        assert_eq!(s.len(), 2);
        let t = Transcript { text: String::new(), language: l, segments: s, elapsed_secs: 0.0 };
        let srt = render(&t, "srt");
        assert!(srt.contains("00:00:02,500 --> 00:01:01,000"), "{srt}");
        assert!(render(&t, "vtt").starts_with("WEBVTT"));
    }
}
