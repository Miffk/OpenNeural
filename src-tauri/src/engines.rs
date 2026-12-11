//! Inference engines (llama.cpp, whisper.cpp, stable-diffusion.cpp): picking the
//! right prebuilt release for this hardware, downloading, unpacking, locating.

use crate::downloader::DownloadFile;
use crate::error::{AppError, AppResult};
use crate::hardware::HardwareInfo;
use crate::settings::{EngineInstall, EngineKind, Settings};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    Cuda,
    Vulkan,
    Rocm,
    Cpu,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantSpec {
    pub id: &'static str,
    pub backend: Backend,
    /// Minimum CUDA driver version (major, minor) for CUDA builds.
    #[serde(skip)]
    pub min_cuda: Option<(u32, u32)>,
    #[serde(skip)]
    pub asset: &'static str,
    #[serde(skip)]
    pub extra: Option<&'static str>,
}

const fn v(id: &'static str, backend: Backend, min_cuda: Option<(u32, u32)>, asset: &'static str, extra: Option<&'static str>) -> VariantSpec {
    VariantSpec { id, backend, min_cuda, asset, extra }
}

pub fn repo(kind: EngineKind) -> &'static str {
    match kind {
        EngineKind::Llama => "ggml-org/llama.cpp",
        EngineKind::Whisper => "ggml-org/whisper.cpp",
        EngineKind::Diffusion => "leejet/stable-diffusion.cpp",
    }
}

pub fn exe_names(kind: EngineKind) -> &'static [&'static str] {
    match kind {
        EngineKind::Llama => &["llama-server"],
        EngineKind::Whisper => &["whisper-cli", "main"],
        EngineKind::Diffusion => &["sd-cli", "sd"],
    }
}

/// Release asset patterns for the current OS / CPU architecture, best first.
pub fn variants(kind: EngineKind) -> Vec<VariantSpec> {
    use Backend::*;
    let arm = cfg!(target_arch = "aarch64");
    if cfg!(windows) {
        match (kind, arm) {
            (EngineKind::Llama, false) => vec![
                v("cuda-13", Cuda, Some((13, 0)), r"^llama-.*-bin-win-cuda-13\.\d+-x64\.zip$", Some(r"^cudart-llama-bin-win-cuda-13\.\d+-x64\.zip$")),
                v("cuda-12", Cuda, Some((12, 4)), r"^llama-.*-bin-win-cuda-12\.\d+-x64\.zip$", Some(r"^cudart-llama-bin-win-cuda-12\.\d+-x64\.zip$")),
                v("vulkan", Vulkan, None, r"^llama-.*-bin-win-vulkan-x64\.zip$", None),
                v("rocm", Rocm, None, r"^llama-.*-bin-win-(rocm|hip)-.*x64\.zip$", None),
                v("cpu", Cpu, None, r"^llama-.*-bin-win-cpu-x64\.zip$", None),
            ],
            (EngineKind::Llama, true) => vec![
                v("vulkan", Vulkan, None, r"^llama-.*-bin-win-vulkan-arm64\.zip$", None),
                v("cpu", Cpu, None, r"^llama-.*-bin-win-cpu-arm64\.zip$", None),
            ],
            (EngineKind::Whisper, false) => vec![
                v("cuda-12", Cuda, Some((12, 4)), r"^whisper-.*(cuda|cublas)-?12[.\d]*-(bin-)?x64\.zip$", None),
                v("cuda-11", Cuda, Some((11, 8)), r"^whisper-.*(cuda|cublas)-?11[.\d]*-(bin-)?x64\.zip$", None),
                v("cpu-blas", Cpu, None, r"^whisper-blas-bin-x64\.zip$", None),
                v("cpu", Cpu, None, r"^whisper-bin-x64\.zip$", None),
            ],
            (EngineKind::Whisper, true) => vec![v("cpu", Cpu, None, r"^whisper-bin-win-cpu-arm64\.zip$", None)],
            (EngineKind::Diffusion, _) => vec![
                v("cuda-12", Cuda, Some((12, 4)), r"^sd-.*-bin-win-cuda12-x64\.zip$", Some(r"^cudart-sd-bin-win-cu12-x64\.zip$")),
                v("vulkan", Vulkan, None, r"^sd-.*-bin-win-vulkan-x64\.zip$", None),
                v("rocm", Rocm, None, r"^sd-.*-bin-win-rocm-.*-x64\.zip$", None),
                v("cpu", Cpu, None, r"^sd-.*-bin-win-(cpu|avx2)-x64\.zip$", None),
            ],
        }
    } else if cfg!(target_os = "linux") {
        let a = if arm { "arm64" } else { "x64" };
        match kind {
            EngineKind::Llama if !arm => vec![
                v("cuda-13", Cuda, Some((13, 0)), r"^llama-.*-bin-ubuntu-cuda-13\.\d+-x64\.tar\.gz$", None),
                v("cuda-12", Cuda, Some((12, 8)), r"^llama-.*-bin-ubuntu-cuda-12\.\d+-x64\.tar\.gz$", None),
                v("vulkan", Vulkan, None, r"^llama-.*-bin-ubuntu-vulkan-x64\.tar\.gz$", None),
                v("rocm", Rocm, None, r"^llama-.*-bin-ubuntu-rocm-.*-x64\.tar\.gz$", None),
                v("cpu", Cpu, None, r"^llama-.*-bin-ubuntu-x64\.tar\.gz$", None),
            ],
            EngineKind::Llama => vec![
                v("vulkan", Vulkan, None, r"^llama-.*-bin-ubuntu-vulkan-arm64\.tar\.gz$", None),
                v("cpu", Cpu, None, r"^llama-.*-bin-ubuntu-arm64\.tar\.gz$", None),
            ],
            EngineKind::Whisper => {
                if a == "x64" {
                    vec![v("cpu", Cpu, None, r"^whisper-bin-ubuntu-x64\.tar\.gz$", None)]
                } else {
                    vec![v("cpu", Cpu, None, r"^whisper-bin-ubuntu-arm64\.tar\.gz$", None)]
                }
            }
            EngineKind::Diffusion => vec![
                v("vulkan", Vulkan, None, r"^sd-.*-bin-Linux-Ubuntu-[\d.]+-x86_64-vulkan\.zip$", None),
                v("rocm", Rocm, None, r"^sd-.*-bin-Linux-Ubuntu-[\d.]+-x86_64-rocm-.*\.zip$", None),
                v("cpu", Cpu, None, r"^sd-.*-bin-Linux-Ubuntu-[\d.]+-x86_64\.zip$", None),
            ],
        }
    } else {
        // macOS builds exist upstream, but this app targets Windows and Linux.
        Vec::new()
    }
}

/// Order variants by suitability for this machine (unusable ones removed).
pub fn ranked_variants(kind: EngineKind, hw: &HardwareInfo) -> Vec<VariantSpec> {
    let cuda = hw.cuda_version();
    variants(kind)
        .into_iter()
        .filter(|v| match v.backend {
            Backend::Cuda => hw.has_nvidia() && v.min_cuda.is_some_and(|min| cuda.is_some_and(|c| c >= min)),
            Backend::Vulkan => hw.has_vulkan_gpu(),
            // ROCm builds need the ROCm runtime; offered but never auto-selected.
            Backend::Rocm => false,
            Backend::Cpu => true,
        })
        .collect()
}

pub fn all_variants_for_ui(kind: EngineKind) -> Vec<VariantSpec> {
    variants(kind)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub tag: String,
    pub published_at: Option<String>,
    pub assets: Vec<ReleaseAsset>,
}

async fn github_json(http: &reqwest::Client, url: &str) -> AppResult<Value> {
    let resp = http.get(url).header("Accept", "application/vnd.github+json").send().await?;
    if resp.status() == reqwest::StatusCode::FORBIDDEN || resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err(AppError::msg("GitHub API rate limit reached, try again in a few minutes"));
    }
    Ok(resp.error_for_status()?.json().await?)
}

fn parse_release(v: &Value) -> Release {
    Release {
        tag: v.get("tag_name").and_then(Value::as_str).unwrap_or("unknown").to_string(),
        published_at: v.get("published_at").and_then(Value::as_str).map(str::to_string),
        assets: v
            .get("assets")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| {
                        Some(ReleaseAsset {
                            name: x.get("name")?.as_str()?.to_string(),
                            url: x.get("browser_download_url")?.as_str()?.to_string(),
                            size: x.get("size").and_then(Value::as_u64).unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// The release GitHub marks as latest (pre-releases excluded).
pub async fn latest_release(http: &reqwest::Client, kind: EngineKind) -> AppResult<Release> {
    let v = github_json(http, &format!("https://api.github.com/repos/{}/releases/latest", repo(kind))).await?;
    Ok(parse_release(&v))
}

/// Recent releases, pre-releases included, newest first.
pub async fn recent_releases(http: &reqwest::Client, kind: EngineKind) -> AppResult<Vec<Release>> {
    let v = github_json(http, &format!("https://api.github.com/repos/{}/releases?per_page=30", repo(kind))).await?;
    let mut out: Vec<Release> = v
        .as_array()
        .map(|a| a.iter().filter(|r| !r.get("draft").and_then(Value::as_bool).unwrap_or(false)).map(parse_release).collect())
        .unwrap_or_default();
    // ISO-8601 timestamps sort chronologically as strings.
    out.sort_by(|a, b| b.published_at.cmp(&a.published_at));
    Ok(out)
}

/// A downloadable build: the release, the variant and its assets.
pub type Build = (Release, VariantSpec, Vec<ReleaseAsset>);

/// Best candidate (in the given order) found in any release, newest release first.
pub fn pick_build(releases: &[Release], candidates: &[VariantSpec]) -> Option<Build> {
    candidates.iter().find_map(|spec| releases.iter().find_map(|r| select_assets(r, spec).map(|a| (r.clone(), spec.clone(), a))))
}

/// Find a prebuilt build for one of `candidates`. The latest stable release is
/// tried first; when it has none (whisper.cpp stable releases ship without
/// binaries, which live in its nightly pre-releases), recent releases are searched.
/// Errors name the latest release when nothing is found.
pub async fn find_build(http: &reqwest::Client, kind: EngineKind, candidates: &[VariantSpec]) -> AppResult<Result<Build, String>> {
    let latest = match latest_release(http, kind).await {
        Ok(r) => Some(r),
        // A repository with only pre-releases has no "latest" release.
        Err(AppError::Http(e)) if e.status() == Some(reqwest::StatusCode::NOT_FOUND) => None,
        Err(e) => return Err(e),
    };
    if let Some(b) = latest.as_ref().and_then(|r| pick_build(std::slice::from_ref(r), candidates)) {
        return Ok(Ok(b));
    }
    let recent = recent_releases(http, kind).await?;
    let tag = latest.map(|r| r.tag).or_else(|| recent.first().map(|r| r.tag.clone())).unwrap_or_else(|| "unknown".into());
    Ok(pick_build(&recent, candidates).ok_or(tag))
}

/// Assets (main archive + optional runtime) that make up a variant in a release.
pub fn select_assets(release: &Release, spec: &VariantSpec) -> Option<Vec<ReleaseAsset>> {
    let main_re = Regex::new(spec.asset).ok()?;
    let main = release.assets.iter().filter(|a| main_re.is_match(&a.name)).max_by(|a, b| a.name.cmp(&b.name))?.clone();
    let mut out = vec![main];
    if let Some(extra) = spec.extra {
        let re = Regex::new(extra).ok()?;
        if let Some(e) = release.assets.iter().filter(|a| re.is_match(&a.name)).max_by(|a, b| a.name.cmp(&b.name)) {
            out.push(e.clone());
        }
    }
    Some(out)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineJob {
    pub kind: EngineKind,
    pub variant: String,
    pub version: String,
    pub target_dir: PathBuf,
}

/// Build download files for installing `variant` (or the best one) of an engine.
pub async fn plan_install(
    http: &reqwest::Client,
    kind: EngineKind,
    variant: Option<&str>,
    hw: &HardwareInfo,
    engines_dir: &Path,
) -> AppResult<(EngineJob, Vec<DownloadFile>)> {
    let candidates: Vec<VariantSpec> = match variant {
        Some(id) => variants(kind).into_iter().filter(|v| v.id == id).collect(),
        None => ranked_variants(kind, hw),
    };
    match find_build(http, kind, &candidates).await? {
        Ok((release, spec, assets)) => {
            let target_dir = engines_dir.join(format!("{:?}", kind).to_lowercase()).join(format!("{}-{}", spec.id, sanitize(&release.tag)));
            let tmp = engines_dir.join("downloads");
            let files = assets
                .iter()
                .map(|a| DownloadFile { url: a.url.clone(), name: a.name.clone(), dest: tmp.join(&a.name), size: a.size, sha256: None, auth: false })
                .collect();
            Ok((EngineJob { kind, variant: spec.id.to_string(), version: release.tag.clone(), target_dir }, files))
        }
        Err(tag) => Err(AppError::msg(format!(
            "No prebuilt {:?} build for this system in release {} or recent releases. You can build it yourself and set the executable path in Settings → Engines.",
            kind, tag
        ))),
    }
}

fn sanitize(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect()
}

/// Unpack downloaded archives and locate the engine executable.
pub fn install(job: &EngineJob, archives: &[DownloadFile]) -> AppResult<EngineInstall> {
    if job.target_dir.exists() {
        std::fs::remove_dir_all(&job.target_dir)?;
    }
    std::fs::create_dir_all(&job.target_dir)?;
    for a in archives {
        extract(&a.dest, &job.target_dir)?;
        let _ = std::fs::remove_file(&a.dest);
    }
    let exe = find_executable(&job.target_dir, job.kind).ok_or_else(|| AppError::msg("Engine executable not found in the downloaded archive"))?;
    // CUDA runtime DLLs ship in a separate archive: put them next to the executable.
    #[cfg(windows)]
    if let Some(exe_dir) = exe.parent() {
        for e in walkdir::WalkDir::new(&job.target_dir).into_iter().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dll")) && p.parent() != Some(exe_dir) {
                let _ = std::fs::copy(p, exe_dir.join(e.file_name()));
            }
        }
    }
    // Remove older versions of the same engine.
    if let Some(parent) = job.target_dir.parent() {
        for e in std::fs::read_dir(parent)?.flatten() {
            if e.path() != job.target_dir && e.path().is_dir() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    Ok(EngineInstall {
        variant: job.variant.clone(),
        version: job.version.clone(),
        dir: job.target_dir.clone(),
        executable: exe,
        installed_at: crate::library::now(),
    })
}

fn extract(archive: &Path, dest: &Path) -> AppResult<()> {
    let name = archive.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
    let f = std::fs::File::open(archive)?;
    if name.ends_with(".zip") {
        let mut z = zip::ZipArchive::new(f)?;
        for i in 0..z.len() {
            let mut entry = z.by_index(i)?;
            let Some(rel) = entry.enclosed_name() else { continue };
            let out = dest.join(&rel);
            if entry.is_dir() {
                std::fs::create_dir_all(&out)?;
                continue;
            }
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p)?;
            }
            let mut w = std::fs::File::create(&out)?;
            std::io::copy(&mut entry, &mut w)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = entry.unix_mode().unwrap_or(0o644) | 0o644;
                let is_bin = !rel.to_string_lossy().contains('.') || rel.to_string_lossy().contains(".so");
                let mode = if is_bin { mode | 0o755 } else { mode };
                std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode))?;
            }
        }
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        let gz = flate2::read::GzDecoder::new(f);
        let mut t = tar::Archive::new(gz);
        t.set_preserve_permissions(true);
        t.unpack(dest)?;
    } else {
        return Err(AppError::msg(format!("Unknown archive format: {name}")));
    }
    Ok(())
}

fn exe_file_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

pub fn find_executable(dir: &Path, kind: EngineKind) -> Option<PathBuf> {
    for base in exe_names(kind) {
        let want = exe_file_name(base);
        let found = walkdir::WalkDir::new(dir)
            .max_depth(5)
            .into_iter()
            .flatten()
            .find(|e| e.file_type().is_file() && e.file_name().to_string_lossy().eq_ignore_ascii_case(&want));
        if let Some(f) = found {
            return Some(f.into_path());
        }
    }
    None
}

fn find_in_path(kind: EngineKind) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        // Skip ambiguous names like `main` / `sd` in PATH.
        for base in exe_names(kind).iter().take(1) {
            let p = dir.join(exe_file_name(base));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub kind: EngineKind,
    pub executable: Option<PathBuf>,
    /// custom | installed | path
    pub source: Option<String>,
    pub install: Option<EngineInstall>,
    pub recommended_variant: Option<String>,
    pub variants: Vec<VariantSpec>,
}

/// Where the engine executable is: user override > installed build > PATH.
pub fn resolve(settings: &Settings, kind: EngineKind) -> Option<(PathBuf, &'static str)> {
    if let Some(p) = settings.custom_engine_paths.get(&kind).filter(|p| p.is_file()) {
        return Some((p.clone(), "custom"));
    }
    if let Some(i) = settings.engines.get(&kind).filter(|i| i.executable.is_file()) {
        return Some((i.executable.clone(), "installed"));
    }
    find_in_path(kind).map(|p| (p, "path"))
}

pub fn status(settings: &Settings, hw: &HardwareInfo, kind: EngineKind) -> EngineStatus {
    let r = resolve(settings, kind);
    EngineStatus {
        kind,
        executable: r.as_ref().map(|x| x.0.clone()),
        source: r.map(|x| x.1.to_string()),
        install: settings.engines.get(&kind).cloned(),
        recommended_variant: ranked_variants(kind, hw).first().map(|v| v.id.to_string()),
        variants: all_variants_for_ui(kind),
    }
}

/// Create a `Command` for an engine binary: hides the console window on
/// Windows and lets bundled shared libraries be found on Linux.
pub fn command(exe: &Path) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(exe);
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
        #[cfg(target_os = "linux")]
        {
            let mut ld = std::ffi::OsString::from(dir.as_os_str());
            if let Some(old) = std::env::var_os("LD_LIBRARY_PATH") {
                ld.push(":");
                ld.push(old);
            }
            cmd.env("LD_LIBRARY_PATH", ld);
        }
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.kill_on_drop(true);
    cmd.stdin(std::process::Stdio::null());
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(names: &[&str]) -> Release {
        Release {
            tag: "b9999".into(),
            published_at: None,
            assets: names.iter().map(|n| ReleaseAsset { name: n.to_string(), url: format!("https://x/{n}"), size: 1 }).collect(),
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_asset_selection() {
        let r = release(&[
            "llama-b9999-bin-ubuntu-x64.tar.gz",
            "llama-b9999-bin-ubuntu-vulkan-x64.tar.gz",
            "llama-b9999-bin-ubuntu-cuda-12.8-x64.tar.gz",
            "llama-b9999-bin-ubuntu-cuda-13.5-x64.tar.gz",
            "llama-b9999-bin-win-cuda-12.4-x64.zip",
        ]);
        let specs = variants(EngineKind::Llama);
        let get = |id: &str| select_assets(&r, specs.iter().find(|s| s.id == id).unwrap()).map(|a| a[0].name.clone());
        assert_eq!(get("cpu").as_deref(), Some("llama-b9999-bin-ubuntu-x64.tar.gz"));
        assert_eq!(get("vulkan").as_deref(), Some("llama-b9999-bin-ubuntu-vulkan-x64.tar.gz"));
        assert_eq!(get("cuda-12").as_deref(), Some("llama-b9999-bin-ubuntu-cuda-12.8-x64.tar.gz"));
        assert_eq!(get("cuda-13").as_deref(), Some("llama-b9999-bin-ubuntu-cuda-13.5-x64.tar.gz"));

        let sd = release(&["sd-master-abc1234-bin-Linux-Ubuntu-24.04-x86_64.zip", "sd-master-abc1234-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip", "sd-master-abc1234-bin-win-cuda12-x64.zip"]);
        let specs = variants(EngineKind::Diffusion);
        let get = |id: &str| select_assets(&sd, specs.iter().find(|s| s.id == id).unwrap()).map(|a| a[0].name.clone());
        assert_eq!(get("cpu").as_deref(), Some("sd-master-abc1234-bin-Linux-Ubuntu-24.04-x86_64.zip"));
        assert_eq!(get("vulkan").as_deref(), Some("sd-master-abc1234-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip"));

        let w = release(&["whisper-bin-ubuntu-x64.tar.gz", "whisper-bin-x64.zip"]);
        let specs = variants(EngineKind::Whisper);
        assert_eq!(select_assets(&w, &specs[0]).unwrap()[0].name, "whisper-bin-ubuntu-x64.tar.gz");
    }

    #[test]
    fn build_found_in_prerelease_when_stable_has_no_assets() {
        // whisper.cpp: stable v* releases carry no binaries, nightly b* pre-releases do.
        let mut stable = release(&[]);
        stable.tag = "v1.9.6".into();
        let all: Vec<&str> = [
            "whisper-bin-ubuntu-x64.tar.gz",
            "whisper-bin-ubuntu-arm64.tar.gz",
            "whisper-bin-x64.zip",
            "whisper-blas-bin-x64.zip",
            "whisper-bin-win-cuda-12.4.0-x64.zip",
            "whisper-bin-win-cuda-11.8.0-x64.zip",
            "whisper-bin-win-cpu-arm64.zip",
        ]
        .to_vec();
        let mut older = release(&all);
        older.tag = "b3000".into();
        let mut nightly = release(&all);
        nightly.tag = "b3100".into();
        let specs = variants(EngineKind::Whisper);
        assert!(pick_build(std::slice::from_ref(&stable), &specs).is_none());
        let (r, spec, assets) = pick_build(&[stable, nightly, older], &specs).unwrap();
        assert_eq!(r.tag, "b3100");
        assert_eq!(spec.id, specs[0].id);
        assert_eq!(assets.len(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn windows_asset_selection() {
        let r = release(&["llama-b1-bin-win-cuda-12.4-x64.zip", "cudart-llama-bin-win-cuda-12.4-x64.zip", "llama-b1-bin-win-cpu-x64.zip"]);
        let specs = variants(EngineKind::Llama);
        let a = select_assets(&r, specs.iter().find(|s| s.id == "cuda-12").unwrap()).unwrap();
        assert_eq!(a.len(), 2);
    }

    #[test]
    fn extract_tar_and_find_exe() {
        let dir = std::env::temp_dir().join(format!("on-eng-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("llama-test-bin-ubuntu-x64.tar.gz");
        {
            let f = std::fs::File::create(&archive).unwrap();
            let gz = flate2::write::GzEncoder::new(f, flate2::Compression::fast());
            let mut t = tar::Builder::new(gz);
            let data = b"#!/bin/sh\necho hi\n";
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            t.append_data(&mut h, format!("build/bin/{}", exe_file_name("llama-server")), &data[..]).unwrap();
            t.into_inner().unwrap().finish().unwrap();
        }
        let job = EngineJob { kind: EngineKind::Llama, variant: "cpu".into(), version: "b1".into(), target_dir: dir.join("out") };
        let inst = install(&job, &[DownloadFile { url: String::new(), name: "a".into(), dest: archive.clone(), size: 0, sha256: None, auth: false }]).unwrap();
        assert!(inst.executable.ends_with(exe_file_name("llama-server")));
        assert!(!archive.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
