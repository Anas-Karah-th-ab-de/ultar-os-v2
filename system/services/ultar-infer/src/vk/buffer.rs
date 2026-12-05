//! Gerätepuffer mit Geraeteadresse. Auf der integrierten Grafik ist aller Speicher auch vom
//! Prozessor sichtbar; Puffer werden dauerhaft eingeblendet (`write`/`read`).

use std::sync::Arc;

use ash::vk;

use super::ctx::{verr, Ctx, Dev, VkResult};

/// Art des Speichers
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemKind {
    /// Arbeitsspeicher der Grafik (ungecacht fuer den Prozessor, schnellster Grafikzugriff)
    Device,
    /// Fuer Rueckgaben an den Prozessor (Prozessor-Cache an)
    Readback,
}

pub struct Buffer {
    dev: Arc<Dev>,
    pub buf: vk::Buffer,
    mem: vk::DeviceMemory,
    pub size: u64,
    /// Geraeteadresse des ersten Bytes
    pub addr: u64,
    ptr: *mut u8,
    /// Speicher ohne HOST_COHERENT: nach `write` flush, vor `read` invalidate
    coherent: bool,
}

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

impl Buffer {
    pub(crate) fn new(dev: &Arc<Dev>, size: u64, kind: MemKind) -> VkResult<Buffer> {
        if size > dev.info.max_buffer {
            return verr(format!(
                "Puffer {size} B > maxBufferSize {}",
                dev.info.max_buffer
            ));
        }
        let d = &dev.device;
        let size = size.max(16);
        let buf = unsafe {
            d.create_buffer(
                &vk::BufferCreateInfo::default().size(size).usage(BUF_USAGE),
                None,
            )?
        };
        let req = unsafe { d.get_buffer_memory_requirements(buf) };
        use vk::MemoryPropertyFlags as F;
        let (want, avoid) = match kind {
            MemKind::Device => (F::DEVICE_LOCAL | F::HOST_VISIBLE, F::HOST_CACHED),
            MemKind::Readback => (
                F::HOST_VISIBLE | F::HOST_CACHED | F::HOST_COHERENT,
                F::empty(),
            ),
        };
        let ti = dev
            .mem_type(req.memory_type_bits, want, avoid)
            .or_else(|| dev.mem_type(req.memory_type_bits, want & !F::HOST_COHERENT, avoid))
            .or_else(|| dev.mem_type(req.memory_type_bits, F::HOST_VISIBLE, F::empty()));
        let Some(ti) = ti else {
            unsafe { d.destroy_buffer(buf, None) };
            return verr("kein passender Speichertyp");
        };
        let mut fl =
            vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
        let ai = vk::MemoryAllocateInfo::default()
            .allocation_size(req.size)
            .memory_type_index(ti)
            .push_next(&mut fl);
        let mem = match unsafe { d.allocate_memory(&ai, None) } {
            Ok(m) => m,
            Err(e) => {
                unsafe { d.destroy_buffer(buf, None) };
                return Err(e.into());
            }
        };
        unsafe { d.bind_buffer_memory(buf, mem, 0)? };
        let ptr = unsafe { d.map_memory(mem, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())? }
            as *mut u8;
        let addr = unsafe {
            d.get_buffer_device_address(&vk::BufferDeviceAddressInfo::default().buffer(buf))
        };
        let coherent = dev.info.mem_types[ti as usize].contains(F::HOST_COHERENT);
        Ok(Buffer {
            dev: dev.clone(),
            buf,
            mem,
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

    /// Schreibt `data` ab Byte `off` (Prozessorseite; vor dem Abschicken aufrufen)
    pub fn write<T: Copy>(&self, off: usize, data: &[T]) {
        let n = std::mem::size_of_val(data);
        assert!(off + n <= self.size as usize, "Puffer zu klein");
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr() as *const u8, self.ptr.add(off), n) };
        if !self.coherent {
            let r = [self.range()];
            unsafe { self.dev.device.flush_mapped_memory_ranges(&r) }.expect("flush");
        }
    }

    fn range(&self) -> vk::MappedMemoryRange<'static> {
        vk::MappedMemoryRange::default()
            .memory(self.mem)
            .offset(0)
            .size(vk::WHOLE_SIZE)
    }

    /// Liest `n` Werte ab Byte `off` (nach dem Warten auf die Grafik)
    pub fn read<T: Copy>(&self, off: usize, n: usize) -> Vec<T> {
        let bytes = n * std::mem::size_of::<T>();
        assert!(off + bytes <= self.size as usize, "Puffer zu klein");
        if !self.coherent {
            let r = [self.range()];
            unsafe { self.dev.device.invalidate_mapped_memory_ranges(&r) }.expect("invalidate");
        }
        let mut v = Vec::<T>::with_capacity(n);
        unsafe {
            std::ptr::copy_nonoverlapping(self.ptr.add(off), v.as_mut_ptr() as *mut u8, bytes);
            v.set_len(n);
        }
        v
    }

    /// Roher Zeiger auf den eingeblendeten Speicher
    pub fn host_ptr(&self) -> *mut u8 {
        self.ptr
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            self.dev.device.destroy_buffer(self.buf, None);
            self.dev.device.free_memory(self.mem, None);
        }
    }
}
