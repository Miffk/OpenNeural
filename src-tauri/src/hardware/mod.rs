//! Hardware detection: CPU, RAM, disks and GPUs (NVIDIA via NVML, any vendor via
//! Vulkan, plus DXGI on Windows and sysfs on Linux for extra VRAM information).

mod nvidia;
mod vulkan;
#[cfg(windows)]
mod dxgi;
#[cfg(target_os = "linux")]
mod sysfs;

use serde::{Deserialize, Serialize};
use std::path::Path;
use sysinfo::{Disks, System};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Apple,
    Other,
}

impl GpuVendor {
    pub fn from_pci_id(id: u32) -> GpuVendor {
        match id {
            0x10de => GpuVendor::Nvidia,
            0x1002 | 0x1022 => GpuVendor::Amd,
            0x8086 => GpuVendor::Intel,
            0x106b => GpuVendor::Apple,
            _ => GpuVendor::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GpuKind {
    Discrete,
    Integrated,
    Virtual,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub vendor: GpuVendor,
    pub kind: GpuKind,
    /// Dedicated video memory in bytes (0 if unknown).
    pub vram_total: u64,
    /// Currently free video memory in bytes, if the driver reports it.
    pub vram_free: Option<u64>,
    pub driver_version: Option<String>,
    /// CUDA driver API version, e.g. 12.4 → (12, 4). NVIDIA only.
    pub cuda_version: Option<(u32, u32)>,
    pub supports_cuda: bool,
    pub supports_vulkan: bool,
    /// Estimated memory bandwidth in GB/s (used for speed estimates).
    pub bandwidth_gbps: Option<f64>,
    /// Which API produced this record.
    pub source: String,
}

impl GpuInfo {
    /// VRAM usable for model weights (free if known, otherwise total).
    pub fn usable_vram(&self) -> u64 {
        match self.vram_free {
            Some(free) if free > 0 => free.min(self.vram_total.max(free)),
            _ => self.vram_total,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuInfo {
    pub brand: String,
    pub vendor: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub frequency_mhz: u64,
    /// Relevant SIMD extensions (avx, avx2, avx512f, fma, f16c, neon …).
    pub features: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryInfo {
    pub total: u64,
    pub available: u64,
    pub swap_total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskInfo {
    pub mount_point: String,
    pub total: u64,
    pub available: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareInfo {
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub hostname: String,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub gpus: Vec<GpuInfo>,
    /// Disk that holds the models folder.
    pub models_disk: Option<DiskInfo>,
    pub vulkan_available: bool,
    /// Estimated system RAM bandwidth in GB/s.
    pub ram_bandwidth_gbps: f64,
}

impl HardwareInfo {
    /// The GPU best suited for inference: discrete GPUs first, then by VRAM.
    pub fn best_gpu(&self) -> Option<(usize, &GpuInfo)> {
        self.gpus
            .iter()
            .enumerate()
            .filter(|(_, g)| g.kind == GpuKind::Discrete && (g.supports_cuda || g.supports_vulkan) && g.vram_total > 0)
            .max_by_key(|(_, g)| g.vram_total)
    }

    pub fn has_nvidia(&self) -> bool {
        self.gpus.iter().any(|g| g.vendor == GpuVendor::Nvidia && g.supports_cuda)
    }

    pub fn has_vulkan_gpu(&self) -> bool {
        self.gpus.iter().any(|g| g.supports_vulkan && g.kind != GpuKind::Virtual)
    }

    pub fn has_amd_discrete(&self) -> bool {
        self.gpus.iter().any(|g| g.vendor == GpuVendor::Amd && g.kind == GpuKind::Discrete)
    }

    /// Highest CUDA version supported by the NVIDIA driver, if any.
    pub fn cuda_version(&self) -> Option<(u32, u32)> {
        self.gpus.iter().filter_map(|g| g.cuda_version).max()
    }
}

/// Live memory usage, polled by the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveUsage {
    pub ram_total: u64,
    pub ram_used: u64,
    pub cpu_percent: f32,
    pub gpus: Vec<LiveGpu>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveGpu {
    pub name: String,
    pub vram_total: u64,
    pub vram_used: Option<u64>,
    pub utilization: Option<u32>,
    pub temperature: Option<u32>,
}

fn cpu_features() -> Vec<String> {
    #[allow(unused_mut)]
    let mut f: Vec<String> = Vec::new();
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        macro_rules! check {
            ($($name:tt),*) => {$(
                if std::arch::is_x86_feature_detected!($name) { f.push($name.to_string()); }
            )*};
        }
        check!("sse4.2", "avx", "avx2", "fma", "f16c", "avx512f", "avx512bw", "avx512vnni");
    }
    #[cfg(target_arch = "aarch64")]
    {
        f.push("neon".into());
        if std::arch::is_aarch64_feature_detected!("dotprod") {
            f.push("dotprod".into());
        }
    }
    f
}

fn detect_cpu(sys: &System) -> CpuInfo {
    let cpus = sys.cpus();
    let first = cpus.first();
    CpuInfo {
        brand: first.map(|c| c.brand().trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Unknown CPU".into()),
        vendor: first.map(|c| c.vendor_id().to_string()).unwrap_or_default(),
        physical_cores: System::physical_core_count().unwrap_or(cpus.len().max(1)),
        logical_cores: cpus.len().max(1),
        frequency_mhz: first.map(|c| c.frequency()).unwrap_or(0),
        features: cpu_features(),
    }
}

fn disk_for(path: &Path) -> Option<DiskInfo> {
    let disks = Disks::new_with_refreshed_list();
    let target = dunce_canonical(path);
    disks
        .iter()
        .filter(|d| target.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| DiskInfo {
            mount_point: d.mount_point().to_string_lossy().into_owned(),
            total: d.total_space(),
            available: d.available_space(),
        })
}

/// Canonicalize the nearest existing ancestor (the models dir may not exist yet).
fn dunce_canonical(path: &Path) -> std::path::PathBuf {
    let mut p = path.to_path_buf();
    loop {
        if let Ok(c) = p.canonicalize() {
            #[cfg(windows)]
            {
                let s = c.to_string_lossy();
                if let Some(stripped) = s.strip_prefix(r"\\?\") {
                    return std::path::PathBuf::from(stripped);
                }
            }
            return c;
        }
        if !p.pop() {
            return path.to_path_buf();
        }
    }
}

pub fn free_space(path: &Path) -> Option<u64> {
    disk_for(path).map(|d| d.available)
}

/// Rough RAM bandwidth estimate (GB/s): dual-channel DDR4 ≈ 40, DDR5 ≈ 70.
fn ram_bandwidth_estimate(cpu: &CpuInfo) -> f64 {
    let b = cpu.brand.to_lowercase();
    // Apple silicon and recent mobile chips with LPDDR5(X) are much faster.
    if b.contains("apple") {
        return 100.0;
    }
    let ddr5_hint = ["ultra", "ryzen 7 7", "ryzen 9 7", "ryzen 5 7", "ryzen 7 8", "ryzen 9 9", "ryzen 7 9", "ryzen 5 9", "ryzen ai", "13th gen", "14th gen", "core(tm) i9-13", "core(tm) i7-13", "core(tm) i9-14", "core(tm) i7-14"];
    if ddr5_hint.iter().any(|h| b.contains(h)) {
        70.0
    } else {
        40.0
    }
}

/// Bandwidth heuristic when the driver does not report memory clock / bus width.
fn gpu_bandwidth_estimate(g: &GpuInfo) -> f64 {
    let gb = g.vram_total as f64 / 1e9;
    match g.kind {
        GpuKind::Integrated => 60.0,
        _ if gb >= 20.0 => 900.0,
        _ if gb >= 14.0 => 600.0,
        _ if gb >= 10.0 => 450.0,
        _ if gb >= 7.0 => 300.0,
        _ if gb >= 3.5 => 180.0,
        _ => 100.0,
    }
}

fn same_gpu(a: &GpuInfo, b: &GpuInfo) -> bool {
    if a.vendor != b.vendor {
        return false;
    }
    let na = a.name.to_lowercase();
    let nb = b.name.to_lowercase();
    na == nb || na.contains(&nb) || nb.contains(&na) || {
        // Same vendor and VRAM within 5% → most likely the same device.
        let (x, y) = (a.vram_total as f64, b.vram_total as f64);
        x > 0.0 && y > 0.0 && ((x - y).abs() / x.max(y)) < 0.05
    }
}

/// Merge GPU lists from several sources, keeping the most precise data.
fn merge_gpus(nvml: Vec<GpuInfo>, vk: Vec<GpuInfo>, extra: Vec<GpuInfo>) -> Vec<GpuInfo> {
    let mut out = nvml;
    for v in vk {
        if let Some(existing) = out.iter_mut().find(|g| same_gpu(g, &v)) {
            existing.supports_vulkan = true;
            if existing.vram_total == 0 {
                existing.vram_total = v.vram_total;
            }
        } else {
            out.push(v);
        }
    }
    for e in extra {
        if let Some(existing) = out.iter_mut().find(|g| same_gpu(g, &e)) {
            // DXGI / sysfs are more accurate for dedicated VRAM than Vulkan heaps.
            if e.vram_total > 0 && existing.source != "nvml" {
                existing.vram_total = e.vram_total;
            }
            if existing.vram_free.is_none() {
                existing.vram_free = e.vram_free;
            }
            if existing.kind == GpuKind::Unknown {
                existing.kind = e.kind;
            }
        } else if e.vram_total > 0 {
            out.push(e);
        }
    }
    for g in out.iter_mut() {
        if g.bandwidth_gbps.is_none() {
            g.bandwidth_gbps = Some(gpu_bandwidth_estimate(g));
        }
    }
    out
}

/// Full hardware scan. Takes ~100-500 ms (Vulkan / NVML initialisation), run it off the UI thread.
pub fn detect(models_dir: &Path) -> HardwareInfo {
    let mut sys = System::new();
    sys.refresh_cpu_all();
    sys.refresh_memory();
    let cpu = detect_cpu(&sys);

    let nvml = nvidia::detect();
    let (vk, vulkan_available) = vulkan::detect();
    #[allow(unused_mut)]
    let mut extra: Vec<GpuInfo> = Vec::new();
    #[cfg(windows)]
    extra.extend(dxgi::detect());
    #[cfg(target_os = "linux")]
    extra.extend(sysfs::detect());

    let gpus = merge_gpus(nvml, vk, extra);
    let ram_bandwidth_gbps = ram_bandwidth_estimate(&cpu);

    HardwareInfo {
        os: std::env::consts::OS.to_string(),
        os_version: System::long_os_version().unwrap_or_else(|| System::os_version().unwrap_or_default()),
        arch: std::env::consts::ARCH.to_string(),
        hostname: System::host_name().unwrap_or_default(),
        memory: MemoryInfo {
            total: sys.total_memory(),
            available: sys.available_memory(),
            swap_total: sys.total_swap(),
        },
        cpu,
        gpus,
        models_disk: disk_for(models_dir),
        vulkan_available,
        ram_bandwidth_gbps,
    }
}

/// Cheap usage snapshot for the live monitor.
pub fn live_usage(sys: &mut System, known: &[GpuInfo]) -> LiveUsage {
    sys.refresh_memory();
    sys.refresh_cpu_usage();
    let mut gpus = nvidia::live();
    #[cfg(target_os = "linux")]
    gpus.extend(sysfs::live());
    // Show remaining GPUs (no live data available) with static info.
    for g in known {
        if !gpus.iter().any(|l| l.name == g.name) {
            gpus.push(LiveGpu { name: g.name.clone(), vram_total: g.vram_total, vram_used: None, utilization: None, temperature: None });
        }
    }
    LiveUsage {
        ram_total: sys.total_memory(),
        ram_used: sys.used_memory(),
        cpu_percent: sys.global_cpu_usage(),
        gpus,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(name: &str, vendor: GpuVendor, vram: u64, source: &str) -> GpuInfo {
        GpuInfo {
            name: name.into(),
            vendor,
            kind: GpuKind::Discrete,
            vram_total: vram,
            vram_free: None,
            driver_version: None,
            cuda_version: None,
            supports_cuda: source == "nvml",
            supports_vulkan: source == "vulkan",
            bandwidth_gbps: None,
            source: source.into(),
        }
    }

    #[test]
    fn merge_dedupes_nvidia_seen_by_vulkan() {
        let n = vec![gpu("NVIDIA GeForce RTX 3060", GpuVendor::Nvidia, 12 << 30, "nvml")];
        let v = vec![
            gpu("NVIDIA GeForce RTX 3060", GpuVendor::Nvidia, 12 << 30, "vulkan"),
            gpu("AMD Radeon RX 7800 XT", GpuVendor::Amd, 16 << 30, "vulkan"),
        ];
        let merged = merge_gpus(n, v, vec![]);
        assert_eq!(merged.len(), 2);
        assert!(merged[0].supports_cuda && merged[0].supports_vulkan);
        assert!(merged.iter().all(|g| g.bandwidth_gbps.is_some()));
    }

    #[test]
    fn detect_runs() {
        let hw = detect(Path::new("."));
        assert!(hw.cpu.logical_cores >= 1);
        assert!(hw.memory.total > 0);
    }
}
