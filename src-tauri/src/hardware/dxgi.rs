//! Windows: dedicated VRAM of every adapter via DXGI (works for AMD / Intel without Vulkan).

use super::{GpuInfo, GpuKind, GpuVendor};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE};

pub fn detect() -> Vec<GpuInfo> {
    let mut out = Vec::new();
    // SAFETY: plain COM calls; every interface is released on drop.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return out };
        let mut i = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let Ok(desc): Result<DXGI_ADAPTER_DESC1, _> = adapter.GetDesc1() else { continue };
            if (desc.Flags as i32 & DXGI_ADAPTER_FLAG_SOFTWARE.0) != 0 {
                continue;
            }
            let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..len]);
            let vendor = GpuVendor::from_pci_id(desc.VendorId);
            let dedicated = desc.DedicatedVideoMemory as u64;
            if vendor == GpuVendor::Other && dedicated == 0 {
                continue;
            }
            let kind = if dedicated >= 1 << 30 { GpuKind::Discrete } else { GpuKind::Integrated };
            out.push(GpuInfo {
                name,
                vendor,
                kind,
                vram_total: if kind == GpuKind::Discrete { dedicated } else { 0 },
                vram_free: None,
                driver_version: None,
                cuda_version: None,
                supports_cuda: false,
                supports_vulkan: false,
                bandwidth_gbps: None,
                source: "dxgi".into(),
            });
        }
    }
    out
}
