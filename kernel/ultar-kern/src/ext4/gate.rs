//! What this writer knows of a file system before it writes to it (OFFEN-PLAN 3.9). A feature that gives
//! blocks or inodes another meaning, or that keeps books this writer does not, leaves the file system read-only –
//! as Linux does with one it does not know. Before 24.12.2026 everything was written, whatever the superblock said.

use super::le32;

/// `s_feature_incompat`: types in directory entries, a journal to replay, `meta_bg`, extents, 64 bit, `flex_bg`,
/// a checksum seed, `largedir`, data in the inode, encryption and folded names (both by folder: `Ext4::can_add`, `dx.rs`).
const INCOMPAT: u64 = 0x2 | 0x4 | 0x10 | 0x40 | 0x80 | 0x200 | 0x2000 | 0x4000 | 0x8000 | 0x1_0000 | 0x2_0000;
/// `s_feature_ro_compat`: `sparse_super`, `large_file`, `btree_dir`, `huge_file`, checksums of the groups,
/// `dir_nlink`, `extra_isize`, `metadata_csum`, `project`, `verity`, an orphan file in use.
const RO_COMPAT: u64 = 0x1 | 0x2 | 0x4 | 0x8 | 0x10 | 0x20 | 0x40 | 0x400 | 0x2000 | 0x8000 | 0x1_0000;
/// Those that are known by name and not written: offset of the field, bit, name (as `mke2fs -O` calls it).
const NAMES: [(usize, u64, &str); 9] = [
    (96, 0x1, "compression"),
    (96, 0x100, "mmp"),
    (96, 0x400, "ea_inode"),
    (96, 0x1000, "dirdata"),
    (100, 0x80, "snapshot"),
    (100, 0x100, "quota"),
    (100, 0x200, "bigalloc"),
    (100, 0x1000, "read-only"),
    (100, 0x4000, "shared_blocks"),
];

/// How files and directory entries of a file system look, and whether a link among them leads on.
#[derive(Clone, Copy)]
pub(super) struct Form {
    /// Files are made of extents (feature `extent`), else of block numbers (ext2, ext3).
    pub extents: bool,
    /// An entry says what it names (feature `filetype`), else that byte stays 0.
    pub kinds: bool,
    /// The data disk ([`super::Ext4::plain`]): a name with a link in it is not found here.
    pub plain: bool,
}

impl Form {
    /// From the superblock's `s_feature_incompat`.
    pub(super) fn of(incompat: u64) -> Form {
        Form { extents: incompat & 0x40 != 0, kinds: incompat & 0x2 != 0, plain: false }
    }
}

/// The type byte of a directory entry for an inode with `mode`.
pub(super) fn kind_of(mode: u16) -> u8 {
    match mode & 0xF000 {
        0x8000 => 1,
        0x4000 => 2,
        0x2000 => 3,
        0x6000 => 4,
        0x1000 => 5,
        0xC000 => 6,
        0xA000 => 7,
        _ => 0,
    }
}

/// What keeps the file system with the superblock `sb` from being written; `None`: nothing.
pub(super) fn unknown(sb: &[u8]) -> Option<&'static str> {
    let bits = [(96, le32(sb, 96) & !INCOMPAT), (100, le32(sb, 100) & !RO_COMPAT)];
    if le32(sb, 76) > 1 {
        return Some("revision");
    }
    let (at, bit) = bits.into_iter().find(|b| b.1 != 0)?;
    Some(NAMES.iter().find(|n| n.0 == at && n.1 & bit != 0).map_or("?", |n| n.2))
}
