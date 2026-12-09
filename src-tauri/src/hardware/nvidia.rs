//! NVIDIA GPUs via NVML (loaded dynamically; absent driver = empty list).

use super::{GpuInfo, GpuKind, GpuVendor, LiveGpu};
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::Nvml;
use once_cell::sync::Lazy;

static NVML: Lazy<Option<Nvml>> = Lazy::new(|| match Nvml::init() {
    Ok(n) => Some(n),
    Err(e) => {
        log::info!("NVML not available: {e}");
        None
    }
});

pub fn detect() -> Vec<GpuInfo> {
    let Some(nvml) = NVML.as_ref() else { return Vec::new() };
    let driver = nvml.sys_driver_version().ok();
    let cuda = nvml.sys_cuda_driver_version().ok().map(|v| ((v / 1000) as u32, ((v % 1000) / 10) as u32));
    let count = nvml.device_count().unwrap_or(0);
    let mut out = Vec::new();
    for i in 0..count {
        let Ok(dev) = nvml.device_by_index(i) else { continue };
        let name = dev.name().unwrap_or_else(|_| format!("NVIDIA GPU #{i}"));
        let mem = dev.memory_info().ok();
        let bandwidth = match (dev.max_clock_info(Clock::Memory), dev.memory_bus_width()) {
            (Ok(clock_mhz), Ok(bus_bits)) if clock_mhz > 0 && bus_bits > 0 => {
                Some(clock_mhz as f64 * 2.0 * bus_bits as f64 / 8.0 / 1000.0)
            }
            _ => None,
        };
        out.push(GpuInfo {
            name,
            vendor: GpuVendor::Nvidia,
            kind: GpuKind::Discrete,
            vram_total: mem.as_ref().map(|m| m.total).unwrap_or(0),
            vram_free: mem.as_ref().map(|m| m.free),
            driver_version: driver.clone(),
            cuda_version: cuda,
            supports_cuda: true,
            supports_vulkan: false,
            bandwidth_gbps: bandwidth,
            source: "nvml".into(),
        });
    }
    out
}

pub fn live() -> Vec<LiveGpu> {
    let Some(nvml) = NVML.as_ref() else { return Vec::new() };
    let count = nvml.device_count().unwrap_or(0);
    (0..count)
        .filter_map(|i| nvml.device_by_index(i).ok())
        .map(|dev| {
            let mem = dev.memory_info().ok();
            LiveGpu {
                name: dev.name().unwrap_or_default(),
                vram_total: mem.as_ref().map(|m| m.total).unwrap_or(0),
                vram_used: mem.as_ref().map(|m| m.used),
                utilization: dev.utilization_rates().ok().map(|u| u.gpu),
                temperature: dev.temperature(TemperatureSensor::Gpu).ok(),
            }
        })
        .collect()
}
