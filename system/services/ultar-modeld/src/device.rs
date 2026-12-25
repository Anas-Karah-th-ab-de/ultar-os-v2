//! What the device offers a model: memory, a graphics unit with Vulkan, free space (memory and
//! render node through the system HAL).

use std::path::Path;
use ultar_modelpack::{Device, Gpu};

/// The Vulkan loader of the package `grafik-laufzeit` (the graphics build of `ultar-llm`
/// starts only where it lies, `ultar-llm/src/gpubuild.rs`).
pub const VULKAN_LOADER: &str = "/pkg/grafik-laufzeit/lib/libvulkan.so.1";

/// Free bytes for an unprivileged writer below `dir`, which may not be there yet: the closest
/// folder above it that is there says how much the drive has left (0 when it cannot be read).
pub fn free_bytes(dir: &Path) -> u64 {
    let there = dir.ancestors().find(|d| d.is_dir());
    let stat = there.and_then(|d| rustix::fs::statvfs(d).ok());
    stat.map_or(0, |s| s.f_bavail.saturating_mul(s.f_frsize))
}

/// The device as it is now; `data` is the folder the packs go to.
pub fn now(data: &Path) -> Device {
    let vulkan = ultar_hal_system::render_node_present() && Path::new(VULKAN_LOADER).exists();
    Device {
        ram_mb: ultar_hal_system::memory_total_mb(),
        gpu: if vulkan { Gpu::Vulkan } else { Gpu::None },
        free: free_bytes(data),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_reports_memory() {
        assert!(now(Path::new("/")).ram_mb > 0);
    }

    #[test]
    fn free_space_of_a_real_folder_is_known() {
        let dir = tempfile::tempdir().unwrap();
        assert!(free_bytes(dir.path()) > 0);
        assert_eq!(free_bytes(Path::new("")), 0);
    }

    /// Without the folder of the packs every pack was said not to fit (found in wave 3).
    #[test]
    fn a_folder_that_is_not_there_yet_has_the_space_of_its_drive() {
        let dir = tempfile::tempdir().unwrap();
        assert!(free_bytes(&dir.path().join("data/ultar/models")) > 0);
    }
}
