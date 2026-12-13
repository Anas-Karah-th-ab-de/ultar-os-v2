//! Which pack fits a device. The setup shows every pack with its [`Fit`] and preselects the
//! best one that fits; the person may choose another that fits, never one that does not.
//!
//! Rules (decided 13.12.2026 for safety first, then speed):
//! * memory: the device must have the pack's `needs.ram_mb`;
//! * graphics: a pack that needs Vulkan only fits with a Vulkan graphics unit;
//! * space: the pack plus the staging of one part plus a reserve of 4 GiB must fit the free
//!   space of the data partition (the system keeps working when the disk is nearly full);
//! * the best fitting pack is the largest tier, then the largest download (more of the model
//!   kept), never an `extra` pack on its own.

use crate::manifest::{Manifest, Tier};

/// Reserve kept free on the data partition after installing (bytes).
pub const RESERVE: u64 = 4 << 30;

/// The graphics unit of the device, as the setup detected it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gpu {
    /// None usable for the models.
    None,
    /// A graphics unit the Vulkan build of `ultar-llm` computes on (Intel Arc, AMD, …).
    Vulkan,
}

/// What the setup knows about the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Device {
    /// Memory in megabytes.
    pub ram_mb: u64,
    /// Graphics unit.
    pub gpu: Gpu,
    /// Free bytes on the data partition.
    pub free: u64,
}

/// How a pack fits the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// It fits; `best` marks the preselected one.
    Fits { best: bool },
    /// Too little memory (megabytes the pack needs).
    Memory(u64),
    /// It needs a graphics unit with Vulkan.
    Graphics,
    /// Too little free space (bytes needed in total).
    Space(u64),
    /// An addition, offered only after a main pack.
    Addition,
}

impl Fit {
    /// Catalogue key of the reason (`setup.models.fit.<id>`).
    pub fn key(self) -> &'static str {
        match self {
            Fit::Fits { best: true } => "best",
            Fit::Fits { best: false } => "fits",
            Fit::Memory(_) => "memory",
            Fit::Graphics => "graphics",
            Fit::Space(_) => "space",
            Fit::Addition => "addition",
        }
    }
}

/// Bytes a pack needs free to be installed.
pub fn space_needed(m: &Manifest) -> u64 {
    m.total_size()
        .saturating_add(m.part_size)
        .saturating_add(RESERVE)
}

fn fit_one(d: &Device, m: &Manifest) -> Fit {
    if m.tier == Tier::Extra {
        return Fit::Addition;
    }
    if d.ram_mb < m.needs.ram_mb {
        return Fit::Memory(m.needs.ram_mb);
    }
    if m.needs_vulkan() && d.gpu != Gpu::Vulkan {
        return Fit::Graphics;
    }
    let need = space_needed(m);
    if d.free < need {
        return Fit::Space(need);
    }
    Fit::Fits { best: false }
}

/// The fit of every pack, in the order given; the best fitting one is marked.
pub fn choose(d: &Device, packs: &[Manifest]) -> Vec<Fit> {
    let mut fits: Vec<Fit> = packs.iter().map(|m| fit_one(d, m)).collect();
    let best = packs
        .iter()
        .enumerate()
        .filter(|(i, _)| matches!(fits[*i], Fit::Fits { .. }))
        .max_by_key(|(_, m)| (m.tier, m.total_size()))
        .map(|(i, _)| i);
    if let Some(i) = best {
        fits[i] = Fit::Fits { best: true };
    }
    fits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{FileEntry, Needs, Role, FORMAT};

    fn pack(tier: Tier, ram_mb: u64, gpu: Option<&str>, size: u64) -> Manifest {
        let part = 1 << 30;
        Manifest {
            format: FORMAT.into(),
            id: format!("{}-x", tier.id()),
            tier,
            version: "1".into(),
            part_size: part,
            needs: Needs {
                ram_mb,
                gpu: gpu.map(Into::into),
            },
            name: [("ar".to_owned(), "a".to_owned()), ("en".into(), "e".into())].into(),
            files: vec![FileEntry {
                role: Role::Chat,
                name: "m.gguf".into(),
                size,
                sha256: "0".repeat(64),
                licence: "Apache-2.0".into(),
                parts: vec!["0".repeat(64); size.div_ceil(part) as usize],
            }],
        }
    }

    fn packs() -> Vec<Manifest> {
        vec![
            pack(Tier::Klein, 3_000, None, 2 << 30),
            pack(Tier::Standard, 12_000, None, 6 << 30),
            pack(Tier::Gross, 30_000, Some("vulkan"), 23 << 30),
            pack(Tier::Extra, 6_000, None, 3 << 30),
        ]
    }

    #[test]
    fn the_beelink_gets_the_large_pack() {
        let d = Device {
            ram_mb: 32_000,
            gpu: Gpu::Vulkan,
            free: 400 << 30,
        };
        let f = choose(&d, &packs());
        assert_eq!(f[2], Fit::Fits { best: true });
        assert_eq!(f[0], Fit::Fits { best: false });
        assert_eq!(f[3], Fit::Addition);
    }

    #[test]
    fn without_graphics_or_space_the_next_smaller_one() {
        let d = Device {
            ram_mb: 32_000,
            gpu: Gpu::None,
            free: 400 << 30,
        };
        let f = choose(&d, &packs());
        assert_eq!(f[2], Fit::Graphics);
        assert_eq!(f[1], Fit::Fits { best: true });
        let d = Device {
            ram_mb: 32_000,
            gpu: Gpu::Vulkan,
            free: 20 << 30,
        };
        let f = choose(&d, &packs());
        assert!(matches!(f[2], Fit::Space(n) if n > 23 << 30));
        assert_eq!(f[1], Fit::Fits { best: true });
    }

    #[test]
    fn a_small_phone_gets_the_small_pack_or_nothing() {
        let d = Device {
            ram_mb: 4_000,
            gpu: Gpu::None,
            free: 64 << 30,
        };
        let f = choose(&d, &packs());
        assert_eq!(f[0], Fit::Fits { best: true });
        assert_eq!(f[1], Fit::Memory(12_000));
        let d = Device {
            ram_mb: 2_000,
            gpu: Gpu::None,
            free: 64 << 30,
        };
        assert!(choose(&d, &packs())
            .iter()
            .all(|f| !matches!(f, Fit::Fits { .. })));
    }
}
