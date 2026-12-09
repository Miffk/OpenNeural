//! Linux: read VRAM totals / usage of AMD (amdgpu) and Intel (xe/i915 dGPU) cards from sysfs.

use super::{GpuInfo, GpuKind, GpuVendor, LiveGpu};
use std::fs;
use std::path::Path;

fn read_u64(p: &Path) -> Option<u64> {
    fs::read_to_string(p).ok()?.trim().parse().ok()
}

fn read_hex(p: &Path) -> Option<u32> {
    let s = fs::read_to_string(p).ok()?;
    u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
}

struct Card {
    vendor: GpuVendor,
    total: u64,
    used: Option<u64>,
    busy: Option<u32>,
    name: String,
}

fn cards() -> Vec<Card> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/drm") else { return out };
    for e in entries.flatten() {
        let fname = e.file_name().to_string_lossy().into_owned();
        if !fname.starts_with("card") || fname.contains('-') {
            continue;
        }
        let dev = e.path().join("device");
        let Some(vendor_id) = read_hex(&dev.join("vendor")) else { continue };
        let vendor = GpuVendor::from_pci_id(vendor_id);
        if vendor == GpuVendor::Nvidia {
            continue; // handled by NVML
        }
        let Some(total) = read_u64(&dev.join("mem_info_vram_total")) else { continue };
        let name = fs::read_to_string(dev.join("product_name"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{:?} GPU ({fname})", vendor));
        out.push(Card {
            vendor,
            total,
            used: read_u64(&dev.join("mem_info_vram_used")),
            busy: read_u64(&dev.join("gpu_busy_percent")).map(|v| v as u32),
            name,
        });
    }
    out
}

pub fn detect() -> Vec<GpuInfo> {
    cards()
        .into_iter()
        // A few hundred MB of "VRAM" means an APU carve-out, not a discrete card.
        .filter(|c| c.total >= 1 << 30)
        .map(|c| GpuInfo {
            name: c.name,
            vendor: c.vendor,
            kind: GpuKind::Discrete,
            vram_total: c.total,
            vram_free: c.used.map(|u| c.total.saturating_sub(u)),
            driver_version: None,
            cuda_version: None,
            supports_cuda: false,
            supports_vulkan: false,
            bandwidth_gbps: None,
            source: "sysfs".into(),
        })
        .collect()
}

pub fn live() -> Vec<LiveGpu> {
    cards()
        .into_iter()
        .filter(|c| c.total >= 1 << 30)
        .map(|c| LiveGpu { name: c.name, vram_total: c.total, vram_used: c.used, utilization: c.busy, temperature: None })
        .collect()
}
