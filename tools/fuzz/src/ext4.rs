//! Target `ext4`: the kernel's own ext4 code (`kernel/ultar-kern/src/ext4.rs`, built on the host by
//! `ultar-fuzz-kern`) on a volume – probe, every path looked up and read (extents, extent index
//! nodes, block maps, inline data, fast and slow links), where large files lie; with flag
//! [`WRITE`] also what the kernel writes on `ultar-compat`: files, folders, links, renames,
//! attributes, files written piece by piece. With [`OLD`] the volume is one without extents (ext2, ext3),
//! with a folder and a file in their inodes, a device and a block of attributes (OFFEN-PLAN 3.9).

use crate::image;
use std::sync::OnceLock;
use ultar_fuzz_kern::{set_disk, Ext4};

/// Largest volume.
pub const MAX: usize = 4 << 20;
/// Flag: write after reading.
pub const WRITE: u8 = 2;
/// Flag: start from the volume without extents.
pub const OLD: u8 = 4;

const BS: usize = 1024;
const BLOCKS: usize = 1024;
const INODES: usize = 64;
const ISIZE: usize = 256;
const TABLE: usize = 5;

fn put16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}
fn put32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

/// The volume being built.
struct Vol(Vec<u8>);

impl Vol {
    fn block(&mut self, b: usize) -> &mut [u8] {
        &mut self.0[b * BS..(b + 1) * BS]
    }
    fn inode(&mut self, ino: usize) -> &mut [u8] {
        let at = TABLE * BS + (ino - 1) * ISIZE;
        &mut self.0[at..at + ISIZE]
    }
    /// An inode with `mode`, `size`, `flags`, `links`.
    fn set_inode(&mut self, ino: usize, mode: u16, size: u32, flags: u32) -> &mut [u8] {
        let i = self.inode(ino);
        put16(i, 0, mode);
        put32(i, 4, size);
        put16(i, 0x1A, if mode & 0xF000 == 0x4000 { 2 } else { 1 });
        put32(i, 0x1C, size.div_ceil(512).next_multiple_of(2));
        put32(i, 0x20, flags);
        put16(i, 0x80, 32);
        i
    }
    /// An extent tree of depth 0 in the inode: `(logical, length, start)` runs.
    fn extents(&mut self, ino: usize, runs: &[(u32, u16, u32)]) {
        let i = &mut self.inode(ino)[0x28..0x28 + 60];
        put16(i, 0, 0xF30A);
        put16(i, 2, runs.len() as u16);
        put16(i, 4, 4);
        for (k, (logical, len, start)) in runs.iter().enumerate() {
            let e = 12 + k * 12;
            put32(i, e, *logical);
            put16(i, e + 4, *len);
            put32(i, e + 8, *start);
        }
    }
    /// A directory block of `(inode, type, name)` entries.
    fn dir(&mut self, b: usize, entries: &[(u32, u8, &str)]) {
        let d = self.block(b);
        let mut at = 0;
        for (k, (ino, kind, name)) in entries.iter().enumerate() {
            let len = if k + 1 == entries.len() {
                BS - at
            } else {
                (8 + name.len()).next_multiple_of(4)
            };
            put32(d, at, *ino);
            put16(d, at + 4, len as u16);
            d[at + 6] = name.len() as u8;
            d[at + 7] = *kind;
            d[at + 8..at + 8 + name.len()].copy_from_slice(name.as_bytes());
            at += len;
        }
    }
}

fn superblock(v: &mut Vol, used_blocks: usize, used_inodes: usize) {
    let sb = &mut v.0[1024..2048];
    for (o, x) in [
        (0x00, INODES),
        (0x04, BLOCKS),
        (0x0C, BLOCKS - 1 - used_blocks),
        (0x10, INODES - used_inodes),
    ] {
        put32(sb, o, x as u32);
    }
    for (o, x) in [
        (0x14, 1u32),
        (0x20, 8192),
        (0x24, 8192),
        (0x28, INODES as u32),
        (0x4C, 1),
        (0x54, 11),
        (0x60, 0xC2),
    ] {
        put32(sb, o, x);
    }
    put16(sb, 0x38, 0xEF53);
    put16(sb, 0x3A, 1);
    put16(sb, 0x58, ISIZE as u16);
    put16(sb, 0xFE, 64);
    let gd = v.block(2);
    for (o, x) in [(0x00, 3u32), (0x04, 4), (0x08, TABLE as u32)] {
        put32(gd, o, x);
    }
    put16(gd, 0x0C, (BLOCKS - 1 - used_blocks) as u16);
    put16(gd, 0x0E, (INODES - used_inodes) as u16);
    put16(gd, 0x10, 2);
    // bit k of the block bitmap is block k + 1; bits past the volume are set, as mke2fs does
    let bitmap = v.block(3);
    for k in (0..used_blocks).chain(BLOCKS - 1..8192) {
        bitmap[k / 8] |= 1 << (k % 8);
    }
    let bitmap = v.block(4);
    for k in (0..used_inodes).chain(INODES..BS * 8) {
        bitmap[k / 8] |= 1 << (k % 8);
    }
}

/// big.bin (extent tree of depth 1) and old.txt (block map with an indirect block).
fn big_and_old(v: &mut Vol) {
    // big.bin: an index node in the inode, its leaf in block 24, four data blocks in two runs
    v.set_inode(14, 0o100644, 4 * BS as u32, 0x80000);
    let i = &mut v.inode(14)[0x28..0x28 + 60];
    for (o, x) in [(0, 0xF30Au16), (2, 1), (4, 4), (6, 1)] {
        put16(i, o, x);
    }
    put32(i, 16, 24);
    let leaf = v.block(24);
    for (o, x) in [(0, 0xF30Au16), (2, 2), (4, 84), (6, 0)] {
        put16(leaf, o, x);
    }
    for (k, (logical, start)) in [(0u32, 25u32), (2, 27)].into_iter().enumerate() {
        put32(leaf, 12 + k * 12, logical);
        put16(leaf, 16 + k * 12, 2);
        put32(leaf, 20 + k * 12, start);
    }
    for (k, b) in v.0[25 * BS..29 * BS].iter_mut().enumerate() {
        *b = (k % 253) as u8;
    }
    // old.txt: block map, 12 direct blocks (29..=40) and one through the indirect block 41
    v.set_inode(15, 0o100644, 12 * BS as u32 + 100, 0);
    for k in 0..12 {
        put32(v.inode(15), 0x28 + k * 4, 29 + k as u32);
    }
    put32(v.inode(15), 0x28 + 12 * 4, 41);
    v.0[29 * BS..41 * BS].fill(b'o');
    v.block(42).fill(b'p');
    put32(v.block(41), 0, 42);
}

/// A 1 MiB volume as mke2fs makes it for ext4 (1 KiB blocks, 64-bit descriptors, extents),
/// filled with one of each kind of file the reader tells apart.
fn build() -> Vec<u8> {
    let mut v = Vol(vec![0u8; BLOCKS * BS]);
    superblock(&mut v, 44, 19);
    v.set_inode(2, 0o40755, BS as u32, 0x80000);
    v.extents(2, &[(0, 1, 21)]);
    v.dir(
        21,
        &[
            (2, 2, "."),
            (2, 2, ".."),
            (12, 2, "docs"),
            (13, 1, "hello.txt"),
            (14, 1, "big.bin"),
            (15, 1, "old.txt"),
            (16, 7, "link"),
            (17, 7, "slow"),
            (18, 1, "inline"),
        ],
    );
    v.set_inode(12, 0o40755, BS as u32, 0x80000);
    v.extents(12, &[(0, 1, 22)]);
    v.dir(22, &[(12, 2, "."), (2, 2, ".."), (19, 1, "note.txt")]);
    v.set_inode(13, 0o100644, 6, 0x80000);
    v.extents(13, &[(0, 1, 23)]);
    v.block(23)[..6].copy_from_slice(b"hello\n");
    big_and_old(&mut v);
    let target = b"docs/note.txt";
    v.set_inode(16, 0o120777, target.len() as u32, 0)[0x28..0x28 + target.len()]
        .copy_from_slice(target);
    // no block: this is how such a link is told from one with its target in a block
    put32(v.inode(16), 0x1C, 0);
    v.set_inode(17, 0o120777, 9, 0x80000);
    v.extents(17, &[(0, 1, 43)]);
    v.block(43)[..9].copy_from_slice(b"hello.txt");
    let inline = b"inline data, inside the inode";
    v.set_inode(18, 0o100644, inline.len() as u32, 0x1000_0000)[0x28..0x28 + inline.len()]
        .copy_from_slice(inline);
    v.set_inode(19, 0o100644, 5, 0x80000);
    v.extents(19, &[(0, 1, 44)]);
    v.block(44)[..5].copy_from_slice(b"note\n");
    v.0
}

/// The base volume.
pub fn base() -> &'static [u8] {
    static BASE: OnceLock<Vec<u8>> = OnceLock::new();
    BASE.get_or_init(build)
}

/// The attribute `system.data` with `value` behind the fields of the inode `raw`.
fn put_rest(raw: &mut [u8], value: &[u8]) {
    let (first, at) = (164, ISIZE - value.len().next_multiple_of(4));
    put32(raw, first - 4, 0xEA02_0000);
    raw[first..first + 2].copy_from_slice(&[4, 7]);
    put16(raw, first + 2, (at - first) as u16);
    put32(raw, first + 8, value.len() as u32);
    raw[first + 16..first + 20].copy_from_slice(b"data");
    raw[at..at + value.len()].copy_from_slice(value);
}

/// hello.txt gets block 46 with one attribute, `user.x`.
fn attribute_block(v: &mut Vol) {
    put32(v.inode(13), 0x68, 46);
    put32(v.inode(13), 0x1C, 4);
    let ea = v.block(46);
    for (o, x) in [(0, 0xEA02_0000u32), (4, 1), (8, 1), (32, 0x0101), (40, 4), (48, 0x78)] {
        put32(ea, o, x);
    }
    put16(ea, 34, 1020);
    ea[1020..].copy_from_slice(b"mine");
}

/// The base volume as an old one: no extents. big.bin is a file two levels of numbers deep with a hole in
/// front, `inline` goes on behind the fields of its inode, `nest` is a folder in its inode (a name in each
/// part), `device` a device, and hello.txt has a block of attributes.
fn build_old() -> Vec<u8> {
    let mut v = Vol(base().to_vec());
    // one block and three inodes more
    superblock(&mut v, 46, 22);
    put32(&mut v.0[1024..2048], 0x60, 0x8082);
    for (ino, block) in [(2, 21), (12, 22), (13, 23), (17, 43), (19, 44)] {
        let i = v.inode(ino);
        i[0x28..0x28 + 60].fill(0);
        put32(i, 0x20, 0);
        put32(i, 0x28, block);
    }
    v.set_inode(14, 0o100644, (12 + 256 + 5) * BS as u32, 0)[0x28..0x28 + 60].fill(0);
    put32(v.inode(14), 0x1C, 6 * 2);
    put32(v.inode(14), 0x28 + 13 * 4, 24);
    v.block(24).fill(0);
    put32(v.block(24), 0, 45);
    for k in 0..4 {
        put32(v.block(45), 4 + k * 4, 25 + k as u32);
    }
    put32(v.inode(18), 4, 60 + 40);
    v.inode(18)[0x28..0x28 + 60].fill(b'i');
    put_rest(v.inode(18), &[b'j'; 40]);
    let nest = v.set_inode(20, 0o40755, 60 + 20, 0x1000_0000);
    let entry = |ino: u32, len: u16, name: &[u8]| {
        let mut e = vec![0u8; usize::from(len)];
        put32(&mut e, 0, ino);
        put16(&mut e, 4, len);
        e[6..8].copy_from_slice(&[name.len() as u8, 1]);
        e[8..8 + name.len()].copy_from_slice(name);
        e
    };
    put32(nest, 0x28, 2);
    nest[0x2C..0x28 + 60].copy_from_slice(&entry(19, 56, b"one"));
    put_rest(nest, &entry(19, 20, b"another"));
    put16(v.inode(19), 0x1A, 3);
    put32(v.set_inode(21, 0o60600, 0, 0), 0x28, 0x0801);
    attribute_block(&mut v);
    let names = [
        (2, 2, "."),
        (2, 2, ".."),
        (12, 2, "docs"),
        (13, 1, "hello.txt"),
        (14, 1, "big.bin"),
        (15, 1, "old.txt"),
        (16, 7, "link"),
        (17, 7, "slow"),
        (18, 1, "inline"),
        (20, 2, "nest"),
        (21, 4, "device"),
    ];
    v.dir(21, &names);
    v.0
}

/// The volume without extents.
pub fn old() -> &'static [u8] {
    static OLD: OnceLock<Vec<u8>> = OnceLock::new();
    OLD.get_or_init(build_old)
}

/// The seeds: the volume unchanged (read, and read and written) and from zeros.
pub fn seeds() -> Vec<Vec<u8>> {
    vec![
        image::unchanged(0),
        image::unchanged(WRITE),
        image::encode(0, base()),
        image::encode(WRITE, base()),
        image::unchanged(OLD),
        image::unchanged(OLD | WRITE),
        image::encode(WRITE, old()),
    ]
}

/// Every path below the root (bounded), looked up, read, its layout and link target asked for.
fn walk(fs: &Ext4) {
    let mut folders = vec![(String::new(), 0)];
    let mut budget = 24;
    while let Some((path, depth)) = folders.pop() {
        budget -= 1;
        if budget == 0 {
            break;
        }
        let Some((_, dir)) = fs.lookup(&path) else {
            continue;
        };
        if !dir.is_dir() {
            continue;
        }
        for (name, ino, _) in fs.list(&dir).into_iter().take(24) {
            let p = if path.is_empty() {
                name
            } else {
                format!("{path}/{name}")
            };
            if let Some(node) = fs.inode(ino) {
                let data = fs.read(&node, 1 << 20);
                assert!(
                    data.len() as u64 <= node.size,
                    "read more than the file holds"
                );
                let _ = fs.read_res(&node, 4096);
                if node.is_dir() && depth < 6 {
                    folders.push((p.clone(), depth + 1));
                }
            }
            let _ = (
                fs.layout(&p, 0),
                fs.link_at(&p),
                fs.lookup(&p),
                fs.ino_links(&p),
            );
        }
    }
}

/// What the kernel writes (each step may fail on a damaged volume), then everything read again.
fn write(fs: &Ext4) {
    let _ = fs.unlink("nest/one");
    let _ = fs.write_file("nest/third-of-them", b"3");
    let _ = fs.write_file("inline", &[b'k'; 90]);
    let _ = fs.write_file("device", b"no");
    let _ = fs.unlink("device");
    if let Ok(mut grown) = fs.spool_open("old.txt") {
        let _ = fs.spool_overwrite(&mut grown.spool, 5000, &[b'q'; 2000]);
        let _ = fs.spool_finish(grown.spool, grown.size);
    }
    let _ = fs.truncate("old.txt", 5000);
    let _ = fs.truncate("big.bin", 3000);
    let _ = fs.write_file("new.txt", &[b'n'; 3000]);
    let _ = fs.write_file("hello.txt", b"replaced");
    let _ = fs.mkdir("made");
    let _ = fs.symlink("made/to-hello", "../hello.txt", (20_001, 20_001));
    let _ = fs.link("docs/note.txt", "made/note");
    let _ = fs.rename_dir("made", "docs/moved");
    let _ = fs.set_attr("new.txt", 0o600, 1000, 1000);
    let _ = fs.unlink("old.txt");
    let _ = fs.unlink("big.bin");
    if let Ok(mut sp) = fs.spool_begin("spooled.bin") {
        let ok = fs.spool_append(&mut sp, &[7u8; 2500]).is_ok();
        let mut back = [0u8; 100];
        let _ = fs.spool_read(&sp, 10, &mut back);
        if ok {
            let _ = fs.spool_finish(sp, 2500);
        } else {
            fs.spool_abort(sp);
        }
    }
    if let Ok(mut grown) = fs.spool_open("new.txt") {
        let size = grown.size;
        if fs.spool_append(&mut grown.spool, &[9u8; 1500]).is_ok() {
            let _ = fs.spool_finish(grown.spool, size + 1500);
        } else {
            fs.spool_abort(grown.spool);
        }
    }
    let _ = (fs.space(), fs.block_size());
    walk(fs);
}

/// The kernel code keeps its disk in a global: one run at a time (tests run in threads).
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one() -> std::sync::MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// See the module documentation.
pub fn run(data: &[u8]) {
    let _one = one();
    let start = if data.first().is_some_and(|f| f & OLD != 0) { old() } else { base() };
    let img = image::decode(data, start, MAX);
    set_disk(img.bytes);
    let Some(fs) = Ext4::probe(0, 0) else { return };
    walk(&fs);
    if img.flags & WRITE != 0 {
        write(&fs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_volume_reads_and_takes_writes() {
        let one = one();
        set_disk(old().to_vec());
        let fs = Ext4::probe(0, 0).unwrap();
        let read = |p: &str| fs.read_res(&fs.lookup(p).unwrap().1, 1 << 20).unwrap();
        assert_eq!(read("hello.txt"), b"hello\n");
        assert_eq!(read("link"), b"note\n");
        assert_eq!(read("slow"), b"hello\n");
        assert_eq!(read("nest/one"), b"note\n");
        assert_eq!(read("nest/another"), b"note\n");
        assert_eq!(read("inline"), [[b'i'; 60].as_slice(), &[b'j'; 40]].concat());
        let (big, from) = (read("big.bin"), (12 + 256 + 1) * BS);
        assert!(big[..from].iter().all(|b| *b == 0) && big[from..] == base()[25 * BS..29 * BS]);
        let free = fs.space().unwrap().2;
        fs.unlink("device").unwrap();
        fs.unlink("hello.txt").unwrap();
        assert_eq!(fs.space().unwrap().2, free + 2, "its block and its attributes', no device's");
        fs.unlink("big.bin").unwrap();
        assert_eq!(fs.space().unwrap().2, free + 2 + 6);
        fs.write_file("nest/new", b"written").unwrap();
        assert_eq!(read("nest/new"), b"written");
        assert_eq!(read("nest/another"), b"note\n");
        drop((fs, one));
    }

    #[test]
    fn the_base_volume_reads_and_takes_writes() {
        let one = one();
        set_disk(base().to_vec());
        let fs = Ext4::probe(0, 0).unwrap();
        let read = |p: &str| fs.read(&fs.lookup(p).unwrap().1, 1 << 20);
        assert_eq!(read("hello.txt"), b"hello\n");
        assert_eq!(read("link"), b"note\n");
        assert_eq!(read("slow"), b"hello\n");
        assert_eq!(read("big.bin").len(), 4096);
        assert_eq!(read("big.bin")[1000], (1000 % 253) as u8);
        assert_eq!(read("old.txt").len(), 12 * BS + 100);
        assert_eq!(read("inline"), b"inline data, inside the inode");
        let l = fs.layout("big.bin", 0).expect("1 KiB blocks have a layout too");
        assert_eq!((l.size, l.block), (4096, BS as u64));
        assert_eq!(l.runs.iter().map(|r| r.2).sum::<u64>(), 4);
        let at = |b: usize| {
            let r = l.runs.iter().find(|r| (r.0..r.0 + r.2).contains(&(b as u64)));
            r.map(|r| (r.1 as usize + b - r.0 as usize) * BS).unwrap()
        };
        let whole = (0..4).flat_map(|b| base()[at(b)..at(b) + BS].to_vec());
        assert_eq!(whole.collect::<Vec<u8>>(), read("big.bin"));
        fs.write_file("new.txt", b"written").unwrap();
        fs.mkdir("made").unwrap();
        assert_eq!(read("new.txt"), b"written");
        assert!(fs.lookup("made").unwrap().1.is_dir());
        drop((fs, one));
        for s in seeds() {
            run(&s);
        }
    }
}
