//! A volume says how much memory it takes to keep it: its table in one piece of many MiB, a bitmap
//! as long as its entry names. Where the memory has no such piece the mount is an error; `vec!`
//! would be the end of the kernel, and with it of whatever else runs there.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use ultar_fatw::{Dev, Error, ExFat, Fat};

thread_local!(static LARGEST: Cell<usize> = const { Cell::new(usize::MAX) });

/// Memory in pieces: in this thread no request above [`LARGEST`] bytes is met.
struct Pieces;

// SAFETY: a request is passed on to the system's allocator as it is, or refused with null.
unsafe impl GlobalAlloc for Pieces {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.size() > LARGEST.try_with(Cell::get).unwrap_or(usize::MAX) {
            return std::ptr::null_mut();
        }
        System.alloc(l)
    }
    // SAFETY: what is given back came from the system's allocator with this layout (`alloc` above).
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l)
    }
}

#[global_allocator]
static MEMORY: Pieces = Pieces;

/// What `mount` says when no piece of the memory is larger than `largest` bytes.
fn within<T>(largest: usize, mount: impl FnOnce() -> Result<T, Error>) -> Result<(), Error> {
    LARGEST.set(largest);
    let said = mount().map(|_| ());
    LARGEST.set(usize::MAX);
    said
}

/// A volume of which only some places say something: everything else is zero.
struct Sparse(Vec<(u64, Vec<u8>)>);

impl Dev for Sparse {
    fn read(&mut self, at: u64, buf: &mut [u8]) -> bool {
        buf.fill(0);
        for (place, data) in &self.0 {
            let end = (place + data.len() as u64).min(at + buf.len() as u64);
            for i in at.max(*place)..end {
                buf[(i - at) as usize] = data[(i - place) as usize];
            }
        }
        true
    }
    fn write(&mut self, _: u64, _: &[u8]) -> bool {
        false
    }
    fn flush(&mut self) -> bool {
        true
    }
}

fn boot(fields: &[(usize, &[u8])]) -> (u64, Vec<u8>) {
    let mut b = vec![0u8; 512];
    for (at, v) in fields.iter().chain(&[(510, &[0x55, 0xAA][..])]) {
        b[*at..at + v.len()].copy_from_slice(v);
    }
    (0, b)
}

/// An empty, clean FAT32 volume of `clusters` clusters of 32 KiB.
fn fat32(clusters: u32) -> Sparse {
    let table = (clusters + 2).div_ceil(128);
    let first = [0x0FFF_FFF8u32, 0x0FFF_FFFF, 0x0FFF_FFFF].map(u32::to_le_bytes);
    Sparse(vec![
        boot(&[
            (11, &[0, 2, 64, 32, 0, 1]),
            (32, &(32 + table + clusters * 64).to_le_bytes()),
            (36, &table.to_le_bytes()),
            (44, &2u32.to_le_bytes()),
        ]),
        (32 * 512, first.concat()),
    ])
}

/// An empty, clean exFAT volume of `clusters` clusters of 32 KiB whose allocation bitmap names
/// `bitmap` bytes. The root folder is the last cluster, the up-case table the one before.
fn exfat(clusters: u32, bitmap: u64) -> Sparse {
    let table = (clusters + 2).div_ceil(128);
    let (heap, root) = (128 + table, clusters + 1);
    let entry = |kind: u8, first: u32, bytes: u64| {
        let mut e = [0u8; 32];
        e[0] = kind;
        e[20..24].copy_from_slice(&first.to_le_bytes());
        e[24..].copy_from_slice(&bytes.to_le_bytes());
        e
    };
    let sectors = u64::from(heap) + u64::from(clusters) * 64;
    Sparse(vec![
        boot(&[
            (3, b"EXFAT   "),
            (72, &sectors.to_le_bytes()),
            (80, &128u32.to_le_bytes()),
            (84, &table.to_le_bytes()),
            (88, &heap.to_le_bytes()),
            (92, &clusters.to_le_bytes()),
            (96, &root.to_le_bytes()),
            (108, &[9, 6, 1]),
        ]),
        (128 * 512 + u64::from(root) * 4, vec![0xFF; 4]),
        (
            u64::from(heap) * 512 + u64::from(root - 2) * 32_768,
            [entry(0x81, 2, bitmap), entry(0x82, clusters, 2)].concat(),
        ),
    ])
}

#[test]
fn a_table_the_memory_has_no_piece_for_is_an_error() {
    // 4 million clusters: 16 MiB
    let mut d = fat32(4 << 20);
    assert_eq!(within(17 << 20, || Fat::mount(&mut d)), Ok(()));
    assert_eq!(
        within(8 << 20, || Fat::mount(&mut d)),
        Err(Error::NoMemory)
    );
    let mut d = exfat(4 << 20, 1 << 19);
    assert_eq!(within(17 << 20, || ExFat::mount(&mut d)), Ok(()));
    assert_eq!(
        within(8 << 20, || ExFat::mount(&mut d)),
        Err(Error::NoMemory)
    );
}

/// 32 GiB of clusters named as the bitmap were a list of 512 MiB in the kernel's memory.
#[test]
fn a_bitmap_that_names_the_whole_volume_is_refused() {
    let mut d = exfat(1 << 20, 1 << 35);
    assert_eq!(
        within(64 << 20, || ExFat::mount(&mut d)),
        Err(Error::Damaged)
    );
}
