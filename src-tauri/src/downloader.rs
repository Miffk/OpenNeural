//! Download manager: queued, resumable (HTTP Range), verified (SHA-256) downloads
//! with pause / resume / cancel and throttled progress events for the UI.

use crate::error::{AppError, AppResult};
use crate::hardware;
use futures_util::StreamExt;
use reqwest::header::{AUTHORIZATION, RANGE};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

pub const PROGRESS_EVENT: &str = "download-progress";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadFile {
    pub url: String,
    pub name: String,
    pub dest: PathBuf,
    pub size: u64,
    pub sha256: Option<String>,
    /// Send the Hugging Face token with this request.
    #[serde(default)]
    pub auth: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Queued,
    Running,
    Paused,
    Verifying,
    Installing,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileProgress {
    pub name: String,
    pub size: u64,
    pub done: u64,
}

/// Public status of a job (sent to the UI).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadJob {
    pub id: String,
    pub title: String,
    /// model | engine
    pub category: String,
    pub state: JobState,
    pub total: u64,
    pub done: u64,
    pub speed: f64,
    pub eta_secs: Option<u64>,
    pub files: Vec<FileProgress>,
    pub error: Option<String>,
    pub created_at: String,
    /// Library model id created after completion.
    pub result_id: Option<String>,
}

/// What to do once all files are downloaded.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum JobPurpose {
    Model(Box<crate::catalog::ModelRegistration>),
    Engine(crate::engines::EngineJob),
}

struct Entry {
    status: DownloadJob,
    files: Vec<DownloadFile>,
    purpose: JobPurpose,
    cancel: CancellationToken,
}

pub struct DownloadManager {
    jobs: Mutex<Vec<Entry>>,
    http: reqwest::Client,
    app: AppHandle,
    sem: Mutex<Arc<Semaphore>>,
    auth: Mutex<Option<String>>,
}

impl DownloadManager {
    pub fn new(app: AppHandle, http: reqwest::Client, parallel: u32) -> Arc<DownloadManager> {
        Arc::new(DownloadManager {
            jobs: Mutex::new(Vec::new()),
            http,
            app,
            sem: Mutex::new(Arc::new(Semaphore::new(parallel.max(1) as usize))),
            auth: Mutex::new(None),
        })
    }

    pub fn set_parallel(&self, n: u32) {
        *self.sem.lock().unwrap() = Arc::new(Semaphore::new(n.max(1) as usize));
    }

    pub fn set_auth(&self, header: Option<String>) {
        *self.auth.lock().unwrap() = header;
    }

    pub fn list(&self) -> Vec<DownloadJob> {
        self.jobs.lock().unwrap().iter().map(|e| e.status.clone()).collect()
    }

    fn update<F: FnOnce(&mut DownloadJob)>(&self, id: &str, f: F) -> Option<DownloadJob> {
        let mut jobs = self.jobs.lock().unwrap();
        let e = jobs.iter_mut().find(|e| e.status.id == id)?;
        f(&mut e.status);
        Some(e.status.clone())
    }

    fn emit(&self, job: &DownloadJob) {
        let _ = self.app.emit(PROGRESS_EVENT, job);
    }

    /// Queue a new job and start it as soon as a slot is free.
    pub fn enqueue(self: &Arc<Self>, title: String, category: &str, files: Vec<DownloadFile>, purpose: JobPurpose) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let status = DownloadJob {
            id: id.clone(),
            title,
            category: category.to_string(),
            state: JobState::Queued,
            total: files.iter().map(|f| f.size).sum(),
            done: 0,
            speed: 0.0,
            eta_secs: None,
            files: files.iter().map(|f| FileProgress { name: f.name.clone(), size: f.size, done: 0 }).collect(),
            error: None,
            created_at: crate::library::now(),
            result_id: None,
        };
        self.emit(&status);
        self.jobs.lock().unwrap().push(Entry { status, files, purpose, cancel: CancellationToken::new() });
        self.spawn(id.clone());
        id
    }

    fn spawn(self: &Arc<Self>, id: String) {
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            me.run(id).await;
        });
    }

    pub fn pause(&self, id: &str) {
        let mut jobs = self.jobs.lock().unwrap();
        if let Some(e) = jobs.iter_mut().find(|e| e.status.id == id) {
            if matches!(e.status.state, JobState::Queued | JobState::Running) {
                e.cancel.cancel();
                e.status.state = JobState::Paused;
                e.status.speed = 0.0;
                let _ = self.app.emit(PROGRESS_EVENT, &e.status);
            }
        }
    }

    pub fn resume(self: &Arc<Self>, id: &str) {
        let restart = {
            let mut jobs = self.jobs.lock().unwrap();
            match jobs.iter_mut().find(|e| e.status.id == id) {
                Some(e) if matches!(e.status.state, JobState::Paused | JobState::Failed) => {
                    e.cancel = CancellationToken::new();
                    e.status.state = JobState::Queued;
                    e.status.error = None;
                    true
                }
                _ => false,
            }
        };
        if restart {
            self.spawn(id.to_string());
        }
    }

    /// Cancel and delete partial files.
    pub fn cancel(&self, id: &str) {
        let files = {
            let mut jobs = self.jobs.lock().unwrap();
            let Some(e) = jobs.iter_mut().find(|e| e.status.id == id) else { return };
            if matches!(e.status.state, JobState::Completed | JobState::Installing) {
                return;
            }
            e.cancel.cancel();
            e.status.state = JobState::Cancelled;
            e.status.speed = 0.0;
            let _ = self.app.emit(PROGRESS_EVENT, &e.status);
            e.files.clone()
        };
        for f in files {
            let _ = std::fs::remove_file(part_path(&f.dest));
        }
    }

    /// Remove finished / cancelled jobs from the list.
    pub fn clear_finished(&self) {
        self.jobs
            .lock()
            .unwrap()
            .retain(|e| !matches!(e.status.state, JobState::Completed | JobState::Cancelled | JobState::Failed));
    }

    async fn run(self: Arc<Self>, id: String) {
        let sem = self.sem.lock().unwrap().clone();
        let cancel = {
            let jobs = self.jobs.lock().unwrap();
            match jobs.iter().find(|e| e.status.id == id) {
                Some(e) => e.cancel.clone(),
                None => return,
            }
        };
        let _permit = tokio::select! {
            p = sem.acquire_owned() => match p { Ok(p) => p, Err(_) => return },
            _ = cancel.cancelled() => return,
        };
        match self.download_all(&id, &cancel).await {
            Ok(()) => self.finish(&id).await,
            Err(AppError::Cancelled) => {}
            Err(e) => {
                if let Some(j) = self.update(&id, |j| {
                    j.state = JobState::Failed;
                    j.error = Some(e.to_string());
                    j.speed = 0.0;
                }) {
                    self.emit(&j);
                }
            }
        }
    }

    async fn download_all(&self, id: &str, cancel: &CancellationToken) -> AppResult<()> {
        let files = {
            let jobs = self.jobs.lock().unwrap();
            jobs.iter().find(|e| e.status.id == id).map(|e| e.files.clone()).ok_or(AppError::Cancelled)?
        };
        // Disk space check for what is still missing.
        let missing: u64 = files
            .iter()
            .filter(|f| !(f.dest.exists() && (f.size == 0 || file_len(&f.dest) == f.size)))
            .map(|f| f.size.saturating_sub(file_len(&part_path(&f.dest))))
            .sum();
        if let Some(first) = files.first() {
            let dir = first.dest.parent().unwrap_or(Path::new("."));
            std::fs::create_dir_all(dir)?;
            if let Some(free) = hardware::free_space(dir) {
                if free < missing + 200 * 1024 * 1024 {
                    return Err(AppError::msg(format!(
                        "Not enough disk space: {:.1} GB needed, {:.1} GB free",
                        missing as f64 / 1e9,
                        free as f64 / 1e9
                    )));
                }
            }
        }
        if let Some(j) = self.update(id, |j| j.state = JobState::Running) {
            self.emit(&j);
        }
        let auth = self.auth.lock().unwrap().clone();
        let mut done_before: u64 = 0;
        for (idx, f) in files.iter().enumerate() {
            if f.dest.exists() && (f.size == 0 || file_len(&f.dest) == f.size) {
                done_before += file_len(&f.dest);
                self.update(id, |j| {
                    j.files[idx].done = j.files[idx].size.max(file_len(&f.dest));
                    j.done = done_before;
                });
                continue;
            }
            let mut attempt = 0;
            loop {
                match self.download_file(id, idx, f, done_before, auth.as_deref(), cancel).await {
                    Ok(()) => break,
                    Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                    Err(e @ AppError::Msg(_)) => return Err(e),
                    Err(e) if attempt < 5 => {
                        attempt += 1;
                        log::warn!("download error ({e}), retry {attempt}/5");
                        tokio::select! {
                            _ = tokio::time::sleep(Duration::from_secs(2u64.pow(attempt))) => {}
                            _ = cancel.cancelled() => return Err(AppError::Cancelled),
                        }
                    }
                    Err(e) => return Err(e),
                }
            }
            done_before += f.size.max(file_len(&f.dest));
        }
        Ok(())
    }

    async fn download_file(&self, id: &str, idx: usize, f: &DownloadFile, done_before: u64, auth: Option<&str>, cancel: &CancellationToken) -> AppResult<()> {
        let part = part_path(&f.dest);
        if let Some(dir) = part.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        let mut existing = file_len(&part);
        if f.size > 0 && existing > f.size {
            existing = 0;
        }
        let mut req = self.http.get(&f.url);
        if f.auth {
            if let Some(a) = auth {
                req = req.header(AUTHORIZATION, a);
            }
        }
        if existing > 0 {
            req = req.header(RANGE, format!("bytes={existing}-"));
        }
        let resp = tokio::select! {
            r = req.send() => r?,
            _ = cancel.cancelled() => return Err(AppError::Cancelled),
        };
        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(AppError::msg("Access denied (401/403). The model is gated: open its page on Hugging Face, accept the license and add your access token in Settings."));
        }
        if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && f.size > 0 && existing == f.size {
            // Already complete.
        } else if !status.is_success() {
            return Err(AppError::msg(format!("HTTP {status} for {}", f.name)));
        }
        let resumed = status == reqwest::StatusCode::PARTIAL_CONTENT;
        if !resumed {
            existing = 0;
        }
        let mut hasher = f.sha256.as_ref().map(|_| Sha256::new());
        if let (Some(h), true) = (hasher.as_mut(), existing > 0) {
            hash_existing(&part, existing, h).await?;
        }
        let mut file = tokio::fs::OpenOptions::new().create(true).write(true).truncate(!resumed).append(resumed).open(&part).await?;
        let mut stream = resp.bytes_stream();
        let mut done = existing;
        let mut last_emit = Instant::now();
        let mut window_start = Instant::now();
        let mut window_bytes: u64 = 0;
        let mut speed = 0.0f64;
        loop {
            let chunk = tokio::select! {
                c = stream.next() => c,
                _ = cancel.cancelled() => {
                    file.flush().await?;
                    return Err(AppError::Cancelled);
                }
            };
            let Some(chunk) = chunk else { break };
            let chunk = chunk?;
            file.write_all(&chunk).await?;
            if let Some(h) = hasher.as_mut() {
                h.update(&chunk);
            }
            done += chunk.len() as u64;
            window_bytes += chunk.len() as u64;
            let el = window_start.elapsed().as_secs_f64();
            if el >= 1.0 {
                let inst = window_bytes as f64 / el;
                speed = if speed == 0.0 { inst } else { speed * 0.6 + inst * 0.4 };
                window_bytes = 0;
                window_start = Instant::now();
            }
            if last_emit.elapsed() >= Duration::from_millis(300) {
                last_emit = Instant::now();
                if let Some(j) = self.update(id, |j| {
                    j.files[idx].done = done;
                    j.done = done_before + done;
                    j.speed = speed;
                    j.eta_secs = (speed > 0.0).then(|| (j.total.saturating_sub(j.done) as f64 / speed) as u64);
                }) {
                    self.emit(&j);
                }
            }
        }
        file.flush().await?;
        drop(file);
        if f.size > 0 && done < f.size {
            return Err(AppError::Io(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "connection closed early")));
        }
        if let (Some(h), Some(expected)) = (hasher, f.sha256.as_ref()) {
            if let Some(j) = self.update(id, |j| j.state = JobState::Verifying) {
                self.emit(&j);
            }
            let got = hex::encode(h.finalize());
            if !got.eq_ignore_ascii_case(expected) {
                let _ = tokio::fs::remove_file(&part).await;
                return Err(AppError::msg(format!("Checksum mismatch for {} — the file was removed, please retry", f.name)));
            }
            if let Some(j) = self.update(id, |j| j.state = JobState::Running) {
                self.emit(&j);
            }
        }
        tokio::fs::rename(&part, &f.dest).await?;
        self.update(id, |j| {
            j.files[idx].done = done;
            j.done = done_before + done;
        });
        Ok(())
    }

    async fn finish(&self, id: &str) {
        let (purpose, files) = {
            let jobs = self.jobs.lock().unwrap();
            match jobs.iter().find(|e| e.status.id == id) {
                Some(e) => (e.purpose.clone(), e.files.clone()),
                None => return,
            }
        };
        if let Some(j) = self.update(id, |j| {
            j.state = JobState::Installing;
            j.speed = 0.0;
            j.done = j.total;
        }) {
            self.emit(&j);
        }
        let result = crate::app::on_download_complete(&self.app, purpose, files).await;
        let job = self.update(id, |j| match result {
            Ok(rid) => {
                j.state = JobState::Completed;
                j.result_id = rid;
            }
            Err(e) => {
                j.state = JobState::Failed;
                j.error = Some(e.to_string());
            }
        });
        if let Some(j) = job {
            self.emit(&j);
        }
    }

    /// Paths currently being downloaded (to avoid duplicate jobs).
    pub fn active_destinations(&self) -> HashMap<PathBuf, String> {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e.status.state, JobState::Queued | JobState::Running | JobState::Paused | JobState::Verifying))
            .flat_map(|e| e.files.iter().map(|f| (f.dest.clone(), e.status.id.clone())).collect::<Vec<_>>())
            .collect()
    }
}

pub fn part_path(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

fn file_len(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

async fn hash_existing(path: &Path, len: u64, h: &mut Sha256) -> AppResult<()> {
    let mut f = tokio::fs::File::open(path).await?;
    let mut buf = vec![0u8; 1 << 20];
    let mut left = len;
    while left > 0 {
        let want = left.min(buf.len() as u64) as usize;
        let n = f.read(&mut buf[..want]).await?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_paths() {
        assert_eq!(part_path(Path::new("/a/b.gguf")), PathBuf::from("/a/b.gguf.part"));
    }
}
