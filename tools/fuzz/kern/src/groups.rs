//! What the kernel's `groups/share.rs` takes from the rest of the group tree: a small fixed tree.
//! `share.rs` itself is compiled unchanged (`share_tests.rs`).

use core::sync::atomic::{AtomicU16, Ordering::Relaxed};

pub const MAX_GROUPS: usize = 1024;
pub const MAX_DEPTH: usize = 6;
pub const NO_LIMIT: u64 = u64::MAX;
pub const ROOT: u16 = 0;
const FIXED: u16 = 5;

/// Errors as in `groups/mod.rs`.
#[derive(Debug, PartialEq, Eq)]
pub enum GroupError {
    Invalid,
}

static PARENT: [AtomicU16; MAX_GROUPS] = [const { AtomicU16::new(ROOT) }; MAX_GROUPS];

fn parent(g: u16) -> u16 {
    PARENT[g as usize].load(Relaxed)
}

fn is_live(_g: u16) -> bool {
    true
}

/// `g` and the groups above it up to the root.
fn chain(g: u16) -> impl Iterator<Item = u16> {
    core::iter::successors(Some(g), |&x| (x != ROOT).then(|| parent(x)))
}

/// Groups put to sleep: none here.
mod freeze {
    pub fn held(_g: u16) -> bool {
        false
    }
}

/// Makes `g` a new group below `above`.
pub fn create(g: u16, above: u16) {
    PARENT[g as usize].store(above, Relaxed);
    share::reset(g);
}

#[path = "../../../../kernel/ultar-kern/src/groups/share.rs"]
#[allow(dead_code)]
#[rustfmt::skip]
pub mod share;
