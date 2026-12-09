//! Little-endian numbers out of byte records the kernel did not write itself: user memory, files
//! (ELF programs), disks (GPT, ext4, FAT) and packets. A read past the end of the record gives
//! `None`, never a panic (K-07): the caller turns it into its own error (`EFAULT`, a dropped
//! packet, a refused program or volume).

/// `N` bytes at offset `o`, if the record holds them.
pub fn arr<const N: usize>(b: &[u8], o: usize) -> Option<[u8; N]> {
    b.get(o..o.checked_add(N)?)?.try_into().ok()
}

pub fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    arr(b, o).map(u16::from_le_bytes)
}

pub fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    arr(b, o).map(u32::from_le_bytes)
}

pub fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    arr(b, o).map(u64::from_le_bytes)
}
