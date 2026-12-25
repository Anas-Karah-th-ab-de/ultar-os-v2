//! What the contexts of an engine start with (OFFEN-PLAN 4.13). The image an engine saves of its first context (the
//! "golden context") is the one every later context begins from, and the one the GuC puts back after an engine reset.
//! Linux writes a list of recommended settings into that first context before it keeps the image. Without them the image
//! is the hardware's plain state: it computes and copies well, but it is not what programs that draw expect.
//!
//! The list follows the MIT-licensed Linux `i915` driver 6.12 (`intel_workarounds.c`: `dg2_ctx_gt_tuning_init`,
//! `xelpg_ctx_gt_tuning_init`, `xelpg_ctx_workarounds_init`, `gen12_ctx_gt_mocs_init`; `intel_mocs.c`) for graphics
//! 12.70–12.74 from stepping B0 on. Two things of it are left out: the switch for nested batches (`RING_MI_MODE` bit
//! 12), because it changes what a program's batch means, and `3DSTATE_MESH_CONTROL` (14019789679, mesh shaders), whose
//! length in the source does not fit the words written there.

use crate::ads::Class;
use crate::{mi, Hw};
use alloc::vec::Vec;

/// One register a context starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// Linux' name for it.
    pub name: &'static str,
    /// The register (offset in the device's memory).
    pub reg: u32,
    /// The bits that are replaced (all others stay as they are).
    pub clear: u32,
    /// The bits that are set.
    pub set: u32,
    /// Masked register: the upper 16 bits select which lower bits a write changes.
    pub masked: bool,
}

const fn field(name: &'static str, reg: u32, clear: u32, set: u32) -> Start {
    Start { name, reg, clear, set, masked: false }
}

const fn bit(name: &'static str, reg: u32, bit: u32) -> Start {
    Start { name, reg, clear: 1 << bit, set: 1 << bit, masked: true }
}

/// The render engine's.
pub const RENDER: [Start; 6] = [
    bit("CHICKEN_RASTER_2 fast clip", 0x6208, 5),
    field("XEHP_L3SQCREG5 timer", 0xb158, 0x3ff, 0x7f),
    field("XEHP_FF_MODE2 TDS timer", 0x6604, 0xff << 16, 4 << 16),
    field("DRAW_WATERMARK", 0x26c0, 0x3ff, 0x3ff),
    bit("CACHE_MODE_1 18019271663", 0x7004, 11),
    bit("XEHP_PSS_CHICKEN 14019877138", 0x7044, 5),
];

/// Index of the uncached setting in [`crate::engines::XE_LPG_MOCS`].
const UNCACHED: u32 = 9;

/// The settings of `class`, whose engine has its registers at `base`.
pub fn list(class: Class, base: u32) -> Vec<Start> {
    match class {
        Class::Render => RENDER.to_vec(),
        // commands of the copy engine without a cache setting of their own take this one: uncached
        Class::Blitter => {
            let both = UNCACHED << 1 << 8 | UNCACHED << 1;
            alloc::vec![field("BLIT_CCTL uncached", base + 0x204, 0x7f7f, both)]
        }
        _ => Vec::new(),
    }
}

/// The registers with the values to load: a field goes into what the register holds now. One that reads all ones (nothing
/// answers) is left out. The render forcewake domain must be awake.
pub fn values(hw: &mut impl Hw, starts: &[Start]) -> Vec<(u32, u32)> {
    let one = |s: &Start| {
        if s.masked {
            return Some((s.reg, s.clear << 16 | s.set));
        }
        let now = hw.read(s.reg);
        (now != u32::MAX).then_some((s.reg, now & !s.clear | s.set))
    };
    starts.iter().filter_map(one).collect()
}

/// Ring commands that load `values`; a multiple of 8 bytes, nothing for none.
pub fn commands(values: &[(u32, u32)]) -> Vec<u32> {
    if values.is_empty() {
        return Vec::new();
    }
    let words = 2 * values.len() as u32 - 1;
    let mut out = alloc::vec![mi::LOAD_REGISTER_IMM | mi::LRI_FORCE_POSTED | words];
    out.extend(values.iter().flat_map(|v| [v.0, v.1]));
    out.push(mi::NOOP);
    out
}

/// Ring commands that store what the context found in the registers of `starts`, one word each from the GGTT address
/// `addr` on.
pub fn stores(starts: &[Start], addr: u32) -> Vec<u32> {
    let one = |(i, s): (usize, &Start)| mi::store_register_ggtt(s.reg, addr + 4 * i as u32);
    starts.iter().enumerate().flat_map(one).collect()
}

/// How many of `starts` were found as set (`found`: what [`stores`] left, in the same order).
pub fn kept(starts: &[Start], found: &[u32]) -> usize {
    starts.iter().zip(found).filter(|(s, f)| **f & s.clear == s.set).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Sim;

    #[test]
    fn a_field_goes_into_what_the_register_holds_and_a_masked_one_names_its_bit() {
        let mut hw = Sim::new();
        hw.set(0xb158, 0xabcd_e3ff);
        hw.set(0x6604, 0x12ff_5678);
        let v = values(&mut hw, &list(Class::Render, 0x2000));
        assert_eq!(v.len(), 6);
        assert_eq!(v[0], (0x6208, 1 << 21 | 1 << 5));
        assert_eq!(v[1], (0xb158, 0xabcd_e07f));
        assert_eq!(v[2], (0x6604, 0x1204_5678));
        assert_eq!(v[3], (0x26c0, 0x3ff));
        assert_eq!((v[4].1, v[5].1), (1 << 27 | 1 << 11, 1 << 21 | 1 << 5));
        assert_eq!(values(&mut hw, &list(Class::Blitter, 0x22000)), [(0x22204, 0x1212)]);
        assert!(list(Class::Compute, 0x1a000).is_empty());
    }

    #[test]
    fn a_register_nobody_answers_for_is_not_written_with_ones() {
        let mut hw = Sim::new();
        hw.set(0xb158, u32::MAX);
        let v = values(&mut hw, &RENDER);
        assert_eq!(v.len(), 5);
        assert!(v.iter().all(|r| r.0 != 0xb158 && r.1 != u32::MAX));
    }

    #[test]
    fn the_commands_are_whole_and_an_even_number_of_words() {
        assert!(commands(&[]).is_empty());
        let c = commands(&[(0x7004, 5), (0x26c0, 6)]);
        assert_eq!(c, [mi::LOAD_REGISTER_IMM | mi::LRI_FORCE_POSTED | 3, 0x7004, 5, 0x26c0, 6, mi::NOOP]);
        assert_eq!(c[0] & mi::LRI_CS_MMIO, 0, "the offsets are not relative to the engine");
        let s = stores(&RENDER, 0x9000);
        assert_eq!((s.len(), s[0] >> 23, s[0] & 0xff), (24, 0x24, 2));
        assert_eq!(&s[4..8], [s[0], 0xb158, 0x9004, 0]);
    }

    #[test]
    fn what_the_next_context_found_is_judged_by_the_bits_of_the_list() {
        let found = [1 << 5 | 7, 0x7f | 1 << 12, 4 << 16, 0x3ff, 1 << 11, 1 << 5];
        assert_eq!(kept(&RENDER, &found), 6);
        assert_eq!(kept(&RENDER, &[0; 6]), 0);
        assert_eq!(kept(&RENDER, &[1 << 5, 0x7e, 5 << 16, 0x3ff, 0, 0]), 2);
    }
}
