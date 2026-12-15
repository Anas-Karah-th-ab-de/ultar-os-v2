//! Shared pixel memory that another process handed to an app. The browser reads the pictures of
//! its engine host this way (`apps/ultar-web`, `engine::remote`); what kind of memory such a
//! descriptor is, only the graphics HAL can tell.

use std::fs::File;
use std::io;

/// How many bytes of shared memory `file` holds: the length of a memory file, or – on a kernel
/// without memory files (Linux before 3.17, the TV box) – the size of an ashmem region, whose
/// device node has no length of its own. 0 when the region does not say.
pub fn len(file: &File) -> io::Result<u64> {
    if ultar_hal_gfx::ashmem::accepted(file) {
        return Ok(ultar_hal_gfx::ashmem::size(file).map_or(0, |n| n as u64));
    }
    Ok(file.metadata()?.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_hal_gfx::shm::SharedBuffer;

    #[test]
    fn shared_memory_says_how_much_it_holds() {
        let buffer = SharedBuffer::create(3 * 4096).unwrap();
        let file = File::from(buffer.fd().try_clone_to_owned().unwrap());
        assert_eq!(len(&file).unwrap(), 3 * 4096);
    }
}
