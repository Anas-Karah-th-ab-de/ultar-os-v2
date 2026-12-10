//! Target `lvm`: `drivers/kernel/lvm` as `kernel/ultar-kern/src/lvm.rs` uses it – the label, the
//! metadata area, the volume group's text, the runs of every logical volume. Flag bit 1: the input
//! after the flags is the group's text alone (the text parser gets every byte the fuzzer makes).

use crate::image;
use std::sync::OnceLock;
use ultar_lvm::{disk, Group};

/// Largest physical volume read.
pub const MAX: usize = 1 << 20;
/// Largest metadata area the kernel reads.
const MAX_AREA: u64 = 4 << 20;
/// Flag: the input is text.
pub const TEXT: u8 = 2;

const AREA_AT: usize = 4096;
const AREA_LEN: usize = 64 * 1024;

/// A group as `vgcfgbackup` writes it: a volume in two pieces that join, one in two runs, a mirror.
pub const GROUP: &str = r#"vg0 {
	id = "Rk3ZzP-0Xb1-2c3D-4e5F-6g7H-8i9J-KlMnOp"
	seqno = 4
	format = "lvm2"			# informational
	status = ["RESIZEABLE", "READ", "WRITE"]
	extent_size = 8
	physical_volumes {
		pv0 {
			id = "abcdef-0123-4567-89AB-CDEF-GHIJ-KLMNOP"
			device = "sda3"	# Hint only
			pe_start = 2048
			pe_count = 100
		}
	}
	logical_volumes {
		root {
			segment_count = 2
			segment1 {
				start_extent = 0
				extent_count = 4
				type = "striped"
				stripe_count = 1	# linear
				stripes = [
					"pv0", 0
				]
			}
			segment2 {
				start_extent = 4
				extent_count = 4
				type = "linear"
				stripes = ["pv0", 4]
			}
		}
		swap {
			segment1 {
				start_extent = 0
				extent_count = 2
				type = "striped"
				stripe_count = 1
				stripes = ["pv0", 20]
			}
			segment2 {
				start_extent = 2
				extent_count = 2
				type = "striped"
				stripe_count = 1
				stripes = ["pv0", 40]
			}
		}
		fast {
			segment1 {
				start_extent = 0
				extent_count = 10
				type = "raid1"
				raids = ["fast_rmeta_0", "fast_rimage_0"]
			}
		}
	}
}
contents = "Text Format Volume Group"
version = 1
"#;

/// A physical volume with the label in sector 1 and [`GROUP`] in its metadata area.
fn build() -> Vec<u8> {
    let mut v = vec![0u8; AREA_AT + AREA_LEN];
    let s = &mut v[512..1024];
    s[..8].copy_from_slice(b"LABELONE");
    s[8..16].copy_from_slice(&1u64.to_le_bytes());
    s[20..24].copy_from_slice(&32u32.to_le_bytes());
    s[24..32].copy_from_slice(b"LVM2 001");
    s[32..64].copy_from_slice(b"abcdef0123456789ABCDEFGHIJKLMNOP");
    s[64..72].copy_from_slice(&(1u64 << 30).to_le_bytes());
    s[72..80].copy_from_slice(&(1u64 << 20).to_le_bytes());
    s[104..112].copy_from_slice(&(AREA_AT as u64).to_le_bytes());
    s[112..120].copy_from_slice(&(AREA_LEN as u64).to_le_bytes());
    let area = &mut v[AREA_AT..];
    area[4..20].copy_from_slice(b" LVM2 x[5A%r0N*>");
    area[40..48].copy_from_slice(&512u64.to_le_bytes());
    area[48..56].copy_from_slice(&(GROUP.len() as u64).to_le_bytes());
    area[512..512 + GROUP.len()].copy_from_slice(GROUP.as_bytes());
    v
}

/// The base volume.
pub fn base() -> &'static [u8] {
    static BASE: OnceLock<Vec<u8>> = OnceLock::new();
    BASE.get_or_init(build)
}

/// The seeds: the volume unchanged and from zeros, the text alone.
pub fn seeds() -> Vec<Vec<u8>> {
    let mut text = vec![TEXT];
    text.extend_from_slice(GROUP.as_bytes());
    vec![image::unchanged(0), image::encode(0, base()), text]
}

fn volumes(group: &Group, pv: &str) {
    for volume in &group.volumes {
        if let Some(runs) = group.runs_on(volume, pv) {
            assert!(!runs.is_empty(), "a volume without runs");
        }
    }
}

/// What `ext4_volumes` of the kernel reads, in its order.
pub fn run(data: &[u8]) {
    if data.first().is_some_and(|f| f & TEXT != 0) {
        let text = String::from_utf8_lossy(&data[1..]);
        if let Some(group) = Group::parse(&text) {
            for (_, id, _) in &group.physical {
                volumes(&group, id);
            }
        }
        return;
    }
    let pv = image::decode(data, base(), MAX).bytes;
    let Some(label) = disk::label(&pv[..pv.len().min(disk::LABEL_SECTORS * 512)]) else {
        return;
    };
    let (offset, size) = label.metadata;
    if offset % disk::SECTOR != 0 || size > MAX_AREA {
        return;
    }
    let start = offset as usize;
    let len = (size / disk::SECTOR * disk::SECTOR) as usize;
    let Some(area) = start.checked_add(len).and_then(|end| pv.get(start..end)) else {
        return;
    };
    if let Some(group) = disk::text(area).as_deref().and_then(Group::parse) {
        volumes(&group, &label.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_base_volume_has_the_group_and_its_runs() {
        let pv = base();
        let label = disk::label(&pv[..2048]).unwrap();
        let area = &pv[AREA_AT..AREA_AT + AREA_LEN];
        let group = Group::parse(&disk::text(area).unwrap()).unwrap();
        assert_eq!(group.volumes.len(), 3);
        assert_eq!(
            group.runs_on(&group.volumes[0], &label.id),
            Some(vec![(0, 64, 2048)])
        );
        assert_eq!(
            group.runs_on(&group.volumes[1], &label.id).map(|r| r.len()),
            Some(2)
        );
        for s in seeds() {
            run(&s);
        }
    }
}
