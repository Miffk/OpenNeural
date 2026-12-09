//! Vendor-neutral GPU enumeration through the Vulkan loader (loaded at runtime).
//! Tells us which GPUs llama.cpp / stable-diffusion.cpp Vulkan builds can use.

use super::{GpuInfo, GpuKind, GpuVendor};
use ash::vk;
use std::ffi::CStr;

pub fn detect() -> (Vec<GpuInfo>, bool) {
    // SAFETY: loading the system Vulkan loader; failure simply means "no Vulkan".
    let entry = match unsafe { ash::Entry::load() } {
        Ok(e) => e,
        Err(e) => {
            log::info!("Vulkan loader not available: {e}");
            return (Vec::new(), false);
        }
    };
    let app_info = vk::ApplicationInfo::default()
        .application_name(c"OpenNeural")
        .api_version(vk::make_api_version(0, 1, 1, 0));
    let create_info = vk::InstanceCreateInfo::default().application_info(&app_info);
    // SAFETY: valid create info, instance destroyed below.
    let instance = match unsafe { entry.create_instance(&create_info, None) } {
        Ok(i) => i,
        Err(e) => {
            log::info!("Vulkan instance creation failed: {e}");
            return (Vec::new(), false);
        }
    };
    let mut out = Vec::new();
    // SAFETY: instance is valid for the duration of this block.
    unsafe {
        if let Ok(devices) = instance.enumerate_physical_devices() {
            for pd in devices {
                let props = instance.get_physical_device_properties(pd);
                let mem = instance.get_physical_device_memory_properties(pd);
                let name = CStr::from_ptr(props.device_name.as_ptr()).to_string_lossy().into_owned();
                let kind = match props.device_type {
                    vk::PhysicalDeviceType::DISCRETE_GPU => GpuKind::Discrete,
                    vk::PhysicalDeviceType::INTEGRATED_GPU => GpuKind::Integrated,
                    vk::PhysicalDeviceType::VIRTUAL_GPU => GpuKind::Virtual,
                    vk::PhysicalDeviceType::CPU => continue, // llvmpipe / lavapipe
                    _ => GpuKind::Unknown,
                };
                let heaps = &mem.memory_heaps[..mem.memory_heap_count as usize];
                let vram = heaps
                    .iter()
                    .filter(|h| h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL))
                    .map(|h| h.size)
                    .max()
                    .unwrap_or(0);
                out.push(GpuInfo {
                    name,
                    vendor: GpuVendor::from_pci_id(props.vendor_id),
                    kind,
                    // Integrated GPUs report a slice of system RAM: not real VRAM.
                    vram_total: if kind == GpuKind::Integrated { 0 } else { vram },
                    vram_free: None,
                    driver_version: None,
                    cuda_version: None,
                    supports_cuda: false,
                    supports_vulkan: true,
                    bandwidth_gbps: None,
                    source: "vulkan".into(),
                });
            }
        }
        instance.destroy_instance(None);
    }
    let available = !out.is_empty();
    (out, available)
}
