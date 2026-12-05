//! Geraetepuffer mit Geraeteadresse. Auf der integrierten Grafik ist aller Speicher auch vom
//! Prozessor sichtbar; Puffer werden dauerhaft eingeblendet (`write`/`read`).

use std::sync::Arc;

use ash::vk;
use bytemuck::{NoUninit, Pod};

use crate::ctx::{verr, Ctx, Dev, VkError, VkResult};

/// Art des Speichers
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemKind {
    /// Arbeitsspeicher der Grafik (ungecacht fuer den Prozessor, schnellster Grafikzugriff)
    Device,
    /// Fuer Rueckgaben an den Prozessor (Prozessor-Cache an)
    Readback,
}

/// Vulkan-Puffer + Speicher; wird freigegeben, wenn der letzte Besitzer (Puffer oder Recorder) weg ist
pub(crate) struct RawBuffer {
    pub(crate) dev: Arc<Dev>,
    pub(crate) buf: vk::Buffer,
    mem: vk::DeviceMemory,
}

impl Drop for RawBuffer {
    fn drop(&mut self) {
        // SAFETY: letzter Besitzer; ein Recorder, der den Puffer in Fuellen/Kopieren benutzt hat, haelt
        // selbst einen Verweis und gibt ihn erst nach dem Warten auf seine Fence frei. Freigeben des
        // Speichers hebt auch die Einblendung auf.
        unsafe {
            self.dev.device.destroy_buffer(self.buf, None);
            self.dev.device.free_memory(self.mem, None);
        }
    }
}

/// Geraetepuffer, dauerhaft eingeblendet
pub struct Buffer {
    pub(crate) raw: Arc<RawBuffer>,
    /// Groesse in Bytes (mindestens 16)
    pub size: u64,
    /// Geraeteadresse des ersten Bytes
    pub addr: u64,
    /// Einblendung des ganzen Speichers (`size` Bytes ab hier gueltig, solange `raw` lebt)
    ptr: *mut u8,
    /// Speicher ohne HOST_COHERENT: nach `write` flush, vor `read` invalidate
    coherent: bool,
}

/// Verwendung aller Puffer (auch importierter Fenster)
pub(crate) const BUF_USAGE: vk::BufferUsageFlags = vk::BufferUsageFlags::from_raw(
    vk::BufferUsageFlags::STORAGE_BUFFER.as_raw()
        | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS.as_raw()
        | vk::BufferUsageFlags::TRANSFER_SRC.as_raw()
        | vk::BufferUsageFlags::TRANSFER_DST.as_raw(),
);

impl Ctx {
    /// Neuer Puffer (`size` Bytes, hoechstens `info().max_buffer`)
    pub fn buffer(&self, size: u64, kind: MemKind) -> VkResult<Buffer> {
        Buffer::new(&self.dev, size, kind)
    }
}

/// Speichertyp fuer einen Puffer der Art `kind`
fn pick_type(dev: &Dev, bits: u32, kind: MemKind) -> Option<u32> {
    use vk::MemoryPropertyFlags as F;
    let (want, avoid) = match kind {
        MemKind::Device => (F::DEVICE_LOCAL | F::HOST_VISIBLE, F::HOST_CACHED),
        MemKind::Readback => (
            F::HOST_VISIBLE | F::HOST_CACHED | F::HOST_COHERENT,
            F::empty(),
        ),
    };
    dev.mem_type(bits, want, avoid)
        .or_else(|| dev.mem_type(bits, want & !F::HOST_COHERENT, avoid))
        .or_else(|| dev.mem_type(bits, F::HOST_VISIBLE, F::empty()))
}

/// Speicher mit Geraeteadresse (`size` Bytes, Typ `ti`)
fn allocate(d: &ash::Device, size: u64, ti: u32) -> Result<vk::DeviceMemory, vk::Result> {
    let mut fl =
        vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
    let ai = vk::MemoryAllocateInfo::default()
        .allocation_size(size)
        .memory_type_index(ti)
        .push_next(&mut fl);
    // SAFETY: gueltiges Geraet; die pNext-Kette zeigt auf `fl`, das den Aufruf ueberlebt.
    unsafe { d.allocate_memory(&ai, None) }
}

impl Buffer {
    /// Neuer Puffer auf `dev` (`size` Bytes, hoechstens `info.max_buffer`)
    pub fn new(dev: &Arc<Dev>, size: u64, kind: MemKind) -> VkResult<Buffer> {
        if size > dev.info.max_buffer {
            return verr(format!(
                "Puffer {size} B > maxBufferSize {}",
                dev.info.max_buffer
            ));
        }
        let d = &dev.device;
        let size = size.max(16);
        // SAFETY: gueltiges Geraet; die Erzeugungsstruktur enthaelt keine Zeiger.
        let buf = unsafe {
            d.create_buffer(
                &vk::BufferCreateInfo::default().size(size).usage(BUF_USAGE),
                None,
            )?
        };
        // SAFETY: `buf` ist eben auf diesem Geraet angelegt.
        let req = unsafe { d.get_buffer_memory_requirements(buf) };
        let Some(ti) = pick_type(dev, req.memory_type_bits, kind) else {
            // SAFETY: `buf` hat noch keinen Speicher und wird nirgends benutzt.
            unsafe { d.destroy_buffer(buf, None) };
            return verr("kein passender Speichertyp");
        };
        let mem = match allocate(d, req.size, ti) {
            Ok(m) => m,
            Err(e) => {
                // SAFETY: `buf` hat keinen Speicher und wird nirgends benutzt.
                unsafe { d.destroy_buffer(buf, None) };
                return Err(e.into());
            }
        };
        // ab hier gibt `RawBuffer::drop` Puffer und Speicher frei, auch auf dem Fehlerweg
        let raw = Arc::new(RawBuffer {
            dev: dev.clone(),
            buf,
            mem,
        });
        // SAFETY: Speicher mit passendem Typ und Groesse `req.size`, Versatz 0, noch nicht gebunden.
        unsafe { d.bind_buffer_memory(buf, mem, 0)? };
        // SAFETY: der Speichertyp ist HOST_VISIBLE (alle drei Wahlen in `pick_type` verlangen es), der
        // Speicher ist noch nicht eingeblendet; die Einblendung lebt bis `free_memory` in `RawBuffer::drop`.
        let ptr = unsafe { d.map_memory(mem, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())? }
            as *mut u8;
        // SAFETY: der Puffer hat SHADER_DEVICE_ADDRESS, der Speicher DEVICE_ADDRESS und ist gebunden.
        let addr = unsafe {
            d.get_buffer_device_address(&vk::BufferDeviceAddressInfo::default().buffer(buf))
        };
        let coherent =
            dev.info.mem_types[ti as usize].contains(vk::MemoryPropertyFlags::HOST_COHERENT);
        Ok(Buffer {
            raw,
            size,
            addr,
            ptr,
            coherent,
        })
    }

    /// Geraeteadresse bei Byte-Offset `off`
    pub fn at(&self, off: u64) -> u64 {
        self.addr + off
    }

    /// Bereich `off..off+n` muss im Puffer liegen
    fn check(&self, off: usize, n: usize) -> VkResult<()> {
        match off.checked_add(n) {
            Some(end) if end as u64 <= self.size => Ok(()),
            _ => verr(format!("Puffer zu klein: {n} B ab {off} > {} B", self.size)),
        }
    }

    fn range(&self) -> vk::MappedMemoryRange<'static> {
        vk::MappedMemoryRange::default()
            .memory(self.raw.mem)
            .offset(0)
            .size(vk::WHOLE_SIZE)
    }

    /// Schreibt `data` ab Byte `off` (Prozessorseite; vor dem Abschicken aufrufen)
    pub fn write<T: NoUninit>(&self, off: usize, data: &[T]) -> VkResult<()> {
        let src: &[u8] = bytemuck::cast_slice(data);
        self.check(off, src.len())?;
        // SAFETY: `ptr` ist die Einblendung des ganzen Speichers (mindestens `size` Bytes), `off..off+len`
        // liegt nach `check` darin; Quelle ist ein eigener Rust-Bereich, also keine Ueberlappung.
        unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), self.ptr.add(off), src.len()) };
        if !self.coherent {
            let r = [self.range()];
            // SAFETY: der Bereich beschreibt den eingeblendeten Speicher dieses Puffers (WHOLE_SIZE).
            unsafe { self.raw.dev.device.flush_mapped_memory_ranges(&r) }
                .map_err(|e| VkError(format!("flush: {e:?}")))?;
        }
        Ok(())
    }

    /// Liest `n` Werte ab Byte `off` (nach dem Warten auf die Grafik)
    pub fn read<T: Pod>(&self, off: usize, n: usize) -> VkResult<Vec<T>> {
        let bytes = n
            .checked_mul(std::mem::size_of::<T>())
            .ok_or_else(|| VkError("Puffer zu klein".into()))?;
        self.check(off, bytes)?;
        if !self.coherent {
            let r = [self.range()];
            // SAFETY: der Bereich beschreibt den eingeblendeten Speicher dieses Puffers (WHOLE_SIZE).
            unsafe { self.raw.dev.device.invalidate_mapped_memory_ranges(&r) }
                .map_err(|e| VkError(format!("invalidate: {e:?}")))?;
        }
        let mut v = vec![T::zeroed(); n];
        let dst: &mut [u8] = bytemuck::cast_slice_mut(&mut v);
        // SAFETY: `off..off+bytes` liegt nach `check` in der Einblendung; Ziel ist ein eigener Vec mit
        // genau `bytes` Bytes. Jedes Bitmuster ist fuer `T: Pod` ein gueltiger Wert.
        unsafe { std::ptr::copy_nonoverlapping(self.ptr.add(off), dst.as_mut_ptr(), bytes) };
        Ok(v)
    }
}
