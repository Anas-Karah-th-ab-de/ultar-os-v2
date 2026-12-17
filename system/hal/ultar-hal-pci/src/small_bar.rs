//! A memory BAR smaller than a page (the 256 bytes of an RTL8139): the kernel maps its page only
//! where no other device's registers share it (`svcdev/pci/bar.rs`).

use crate::{Device, Registers, PAGE};
use std::io;

impl Device {
    /// Maps a memory BAR smaller than a page (the kernel maps its page only where no other device's
    /// registers share it): its `size` bytes from where it starts in that page.
    pub fn map_small_bar(&self, index: usize) -> io::Result<Registers> {
        let bar = *self
            .info()?
            .bars
            .get(index)
            .ok_or_else(|| io::Error::from_raw_os_error(libc::EINVAL))?;
        if bar.io || !bar.mappable || bar.size == 0 || bar.page_offset + bar.size > PAGE as u64 {
            return Err(io::Error::from_raw_os_error(libc::EACCES));
        }
        let base = self.map((index as u64) << 40, PAGE)?;
        Ok(Registers {
            base,
            span: PAGE,
            skip: bar.page_offset as usize,
            len: bar.size as usize,
        })
    }
}
