//! Fenster einer Dateieinblendung als Vulkan-Speicher ohne Kopie (`VK_EXT_external_memory_host`).
//!
//! Host-Zeiger muessen seitenausgerichtet sein (`Info::host_ptr_align`, mindestens 4 KiB). Ein Fenster
//! haelt seine Einblendung fest ([`Mapping`] im `Arc`), damit die Grafik nie freigegebenen Speicher liest.

use std::sync::Arc;

use ash::vk;

use crate::buffer::BUF_USAGE;
use crate::ctx::{verr, Ctx, Dev, VkError, VkResult};
use crate::map::Mapping;

/// Seitengroesse (Mindestausrichtung der Fenster)
pub const PAGE: usize = 4096;

/// Ein importiertes Fenster `start..end` der Einblendung mit eigener Geraeteadresse
pub struct HostWindow {
    dev: Arc<Dev>,
    buf: vk::Buffer,
    mem: vk::DeviceMemory,
    /// Geraeteadresse des ersten Bytes (= Byte `start` der Datei)
    pub addr: u64,
    /// Groesse in Bytes
    pub size: u64,
    _map: Arc<Mapping>,
}

impl Ctx {
    /// Ausrichtung der Fenster fuer [`Ctx::import_host`]; `None`, wenn die Erweiterung fehlt
    pub fn host_import_align(&self) -> Option<usize> {
        self.dev
            .host_mem
            .as_ref()
            .map(|_| (self.dev.info.host_ptr_align as usize).max(PAGE))
    }

    /// Importiert die Bytes `start..end` von `map` als Geraetespeicher. `start` muss ausgerichtet sein
    /// ([`Ctx::host_import_align`]); `end` darf bis zum Ende der letzten (eingeblendeten) Seite reichen.
    pub fn import_host(
        &self,
        map: &Arc<Mapping>,
        start: usize,
        end: usize,
    ) -> VkResult<HostWindow> {
        let dev = &self.dev;
        let Some(ext) = dev.host_mem.as_ref() else {
            return verr("VK_EXT_external_memory_host fehlt");
        };
        let align = (dev.info.host_ptr_align as usize).max(PAGE);
        if !(map.as_ptr() as usize).is_multiple_of(align) {
            return verr("Einblendung nicht ausgerichtet");
        }
        let mapped = map.len().div_ceil(PAGE) * PAGE;
        if !start.is_multiple_of(align) || start >= end || start >= map.len() || end > mapped {
            return verr(format!(
                "Fenster {start:#x}..{end:#x} passt nicht zur Einblendung"
            ));
        }
        let ptr = map[start..].as_ptr() as *mut std::ffi::c_void;
        let size = (end - start) as u64;
        let d = &dev.device;
        let ht = vk::ExternalMemoryHandleTypeFlags::HOST_ALLOCATION_EXT;
        let mut hp = vk::MemoryHostPointerPropertiesEXT::default();
        // SAFETY: `ptr` zeigt in die lebende Einblendung `map` (ausgerichtet, geprueft); die Funktion liest
        // nur die Eigenschaften des Zeigers und schreibt in `hp`.
        unsafe { (ext.fp().get_memory_host_pointer_properties_ext)(d.handle(), ht, ptr, &mut hp) }
            .result()?;
        use vk::MemoryPropertyFlags as F;
        let ti = dev
            .mem_type(hp.memory_type_bits, F::DEVICE_LOCAL, F::empty())
            .or_else(|| dev.mem_type(hp.memory_type_bits, F::empty(), F::empty()))
            .ok_or_else(|| VkError("kein Speichertyp fuer Import".into()))?;
        let buf = Self::import_buffer(dev, size, ht, ti)?;
        let mem = match Self::import_memory(dev, ptr, size, ht, ti) {
            Ok(m) => m,
            Err(e) => {
                // SAFETY: `buf` hat keinen Speicher und wird nirgends benutzt.
                unsafe { d.destroy_buffer(buf, None) };
                return verr(format!("Import {size} B bei {start:#x}: {e}"));
            }
        };
        let mut w = HostWindow {
            dev: dev.clone(),
            buf,
            mem,
            addr: 0,
            size,
            _map: map.clone(),
        };
        // SAFETY: Speicher passenden Typs, mindestens so gross wie verlangt (in `import_buffer` geprueft),
        // Versatz 0, noch nicht gebunden.
        unsafe { d.bind_buffer_memory(buf, mem, 0)? };
        // SAFETY: Puffer mit SHADER_DEVICE_ADDRESS, Speicher mit DEVICE_ADDRESS, gebunden.
        w.addr = unsafe {
            d.get_buffer_device_address(&vk::BufferDeviceAddressInfo::default().buffer(buf))
        };
        Ok(w)
    }

    fn import_buffer(
        dev: &Dev,
        size: u64,
        ht: vk::ExternalMemoryHandleTypeFlags,
        ti: u32,
    ) -> VkResult<vk::Buffer> {
        let d = &dev.device;
        let mut ebi = vk::ExternalMemoryBufferCreateInfo::default().handle_types(ht);
        // SAFETY: die pNext-Kette zeigt auf `ebi`, das den Aufruf ueberlebt.
        let buf = unsafe {
            d.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(size)
                    .usage(BUF_USAGE)
                    .push_next(&mut ebi),
                None,
            )?
        };
        // SAFETY: `buf` ist eben auf diesem Geraet angelegt.
        let req = unsafe { d.get_buffer_memory_requirements(buf) };
        if req.size > size || req.memory_type_bits & (1 << ti) == 0 {
            // SAFETY: `buf` hat keinen Speicher und wird nirgends benutzt.
            unsafe { d.destroy_buffer(buf, None) };
            return verr(format!(
                "Puffer verlangt {} B / Typen {:#x}",
                req.size, req.memory_type_bits
            ));
        }
        Ok(buf)
    }

    fn import_memory(
        dev: &Dev,
        ptr: *mut std::ffi::c_void,
        size: u64,
        ht: vk::ExternalMemoryHandleTypeFlags,
        ti: u32,
    ) -> Result<vk::DeviceMemory, String> {
        let mut imp = vk::ImportMemoryHostPointerInfoEXT::default()
            .handle_type(ht)
            .host_pointer(ptr);
        let mut fl =
            vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
        let ai = vk::MemoryAllocateInfo::default()
            .allocation_size(size)
            .memory_type_index(ti)
            .push_next(&mut imp)
            .push_next(&mut fl);
        // SAFETY: `ptr..ptr+size` liegt in der eingeblendeten Datei (Aufrufer prueft Ausrichtung und Ende),
        // die das Fenster ueber `_map` festhaelt, bis der Speicher in `Drop` freigegeben ist; der Typ stammt
        // aus den Eigenschaften genau dieses Zeigers. Die pNext-Kette zeigt auf lokale Werte.
        unsafe { dev.device.allocate_memory(&ai, None) }.map_err(|e| format!("{e:?}"))
    }
}

impl Drop for HostWindow {
    fn drop(&mut self) {
        // Befehlspuffer halten importierte Fenster nicht fest (sie werden nur ueber Adressen gelesen):
        // erst warten, bis das Geraet nichts mehr rechnet
        self.dev.wait_idle();
        // SAFETY: nach dem Warten benutzt das Geraet den Puffer nicht mehr; beide Griffe gehoeren nur
        // diesem Fenster. Die Einblendung (`_map`) wird erst danach freigegeben (Feldreihenfolge).
        unsafe {
            self.dev.device.destroy_buffer(self.buf, None);
            self.dev.device.free_memory(self.mem, None);
        }
    }
}
