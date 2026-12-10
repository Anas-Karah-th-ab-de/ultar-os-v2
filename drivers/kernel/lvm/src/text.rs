//! The volume group as LVM writes it, and where each logical volume lies.
//!
//! The text is a tree of sections (`name { … }`) with settings (`key = value`); values are
//! numbers, strings in quotes and lists in brackets. Comments start with `#`.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// A value of a setting.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    Number(u64),
    Words(String),
    List(Vec<Value>),
}

/// A section: its settings and the sections inside it.
#[derive(Debug, Default)]
struct Section {
    name: String,
    settings: Vec<(String, Value)>,
    inner: Vec<Section>,
}

impl Section {
    fn number(&self, key: &str) -> Option<u64> {
        self.settings.iter().find_map(|(k, v)| match v {
            Value::Number(n) if k == key => Some(*n),
            _ => None,
        })
    }
    fn words(&self, key: &str) -> Option<&str> {
        self.settings.iter().find_map(|(k, v)| match v {
            Value::Words(w) if k == key => Some(w.as_str()),
            _ => None,
        })
    }
    fn list(&self, key: &str) -> Option<&[Value]> {
        self.settings.iter().find_map(|(k, v)| match v {
            Value::List(l) if k == key => Some(l.as_slice()),
            _ => None,
        })
    }
    fn section(&self, name: &str) -> Option<&Section> {
        self.inner.iter().find(|s| s.name == name)
    }
}

/// The text, one character at a time.
struct Reader<'a> {
    rest: &'a str,
}

impl<'a> Reader<'a> {
    /// Skips blanks, line ends, commas and comments.
    fn skip(&mut self) {
        loop {
            self.rest = self.rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
            match self.rest.strip_prefix('#') {
                Some(comment) => self.rest = comment.split_once('\n').map_or("", |(_, after)| after),
                None => return,
            }
        }
    }

    fn take(&mut self, sign: char) -> bool {
        self.skip();
        match self.rest.strip_prefix(sign) {
            Some(after) => {
                self.rest = after;
                true
            }
            None => false,
        }
    }

    /// A name: everything up to a blank or a sign of the format.
    fn name(&mut self) -> Option<&'a str> {
        self.skip();
        let end = self.rest.find(|c: char| c.is_whitespace() || "={}[],\"#".contains(c)).unwrap_or(self.rest.len());
        let (name, after) = self.rest.split_at(end);
        self.rest = after;
        (!name.is_empty()).then_some(name)
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        self.skip();
        if self.take('"') {
            let (words, after) = self.rest.split_once('"')?;
            self.rest = after;
            return Some(Value::Words(words.to_string()));
        }
        if self.take('[') {
            let mut list = Vec::new();
            while !self.take(']') {
                if depth == 0 || self.rest.is_empty() {
                    return None;
                }
                list.push(self.value(depth - 1)?);
            }
            return Some(Value::List(list));
        }
        let word = self.name()?;
        Some(word.parse().map_or_else(|_| Value::Words(word.to_string()), Value::Number))
    }

    /// What stands in a section, up to its closing brace (or the end of the text at the top).
    fn section(&mut self, name: &str, depth: usize) -> Option<Section> {
        let mut section = Section { name: name.to_string(), ..Section::default() };
        loop {
            self.skip();
            // the text ends at the top only: a section that is not closed was cut off
            if self.rest.is_empty() {
                return name.is_empty().then_some(section);
            }
            if self.take('}') {
                return Some(section);
            }
            let key = self.name()?;
            if self.take('=') {
                section.settings.push((key.to_string(), self.value(4)?));
            } else if self.take('{') && depth > 0 {
                section.inner.push(self.section(key, depth - 1)?);
            } else {
                return None;
            }
        }
    }
}

/// One piece of a logical volume, in extents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// First extent of the piece inside the logical volume.
    pub start: u64,
    /// Number of extents.
    pub count: u64,
    /// Name of the physical volume it lies on (`pv0`) and its first extent there; `None`: a
    /// kind of piece this crate does not map (mirror, RAID, thin, …).
    pub place: Option<(String, u64)>,
}

/// A logical volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    /// Its name (`ubuntu-lv`).
    pub name: String,
    /// Its pieces in the order of the volume.
    pub pieces: Vec<Piece>,
}

/// A volume group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Its name (`ubuntu-vg`).
    pub name: String,
    /// Sectors per extent.
    pub extent_sectors: u64,
    /// The physical volumes: name in the text, identifier, first sector of extent 0.
    pub physical: Vec<(String, String, u64)>,
    /// The logical volumes.
    pub volumes: Vec<Volume>,
}

fn piece(segment: &Section) -> Option<Piece> {
    let plain = match segment.words("type")? {
        "linear" => true,
        "striped" => segment.number("stripe_count") == Some(1),
        _ => false,
    };
    let place = match segment.list("stripes").or_else(|| segment.list("areas")) {
        Some([Value::Words(pv), Value::Number(first)]) if plain => Some((pv.clone(), *first)),
        _ => None,
    };
    Some(Piece { start: segment.number("start_extent")?, count: segment.number("extent_count")?, place })
}

impl Group {
    /// Reads the group out of the text of a metadata area; `None`: not understood.
    pub fn parse(text: &str) -> Option<Group> {
        let top = Reader { rest: text }.section("", 6)?;
        // the group is the one section at the top that has an extent size
        let group = top.inner.iter().find(|s| s.number("extent_size").is_some())?;
        let physical = group.section("physical_volumes").map_or(Vec::new(), |pvs| {
            pvs.inner.iter().filter_map(|pv| Some((pv.name.clone(), pv.words("id")?.to_string(), pv.number("pe_start")?))).collect()
        });
        let volumes = group.section("logical_volumes").map_or(Vec::new(), |lvs| {
            lvs.inner
                .iter()
                .map(|lv| {
                    let mut pieces: Vec<Piece> = lv.inner.iter().filter(|s| s.name.starts_with("segment")).filter_map(piece).collect();
                    pieces.sort_by_key(|p| p.start);
                    Volume { name: lv.name.clone(), pieces }
                })
                .collect()
        });
        Some(Group { name: group.name.clone(), extent_sectors: group.number("extent_size")?, physical, volumes })
    }

    /// The runs of sectors `volume` consists of, if all of it lies in plain pieces on the
    /// physical volume with identifier `pv_id`: for each run the first sector inside the
    /// volume, the number of sectors, and the first sector from the start of that physical
    /// volume. Pieces that follow each other on the disk are one run. `None`: part of it lies
    /// elsewhere or in pieces that are not mapped, or the pieces leave a gap.
    pub fn runs_on(&self, volume: &Volume, pv_id: &str) -> Option<Vec<(u64, u64, u64)>> {
        let (pv, _, first_sector) = self.physical.iter().find(|(_, id, _)| id == pv_id)?;
        let sectors = |extents: u64| extents.checked_mul(self.extent_sectors);
        let mut runs: Vec<(u64, u64, u64)> = Vec::new();
        let mut next = 0; // extent of the volume the next piece must start at
        for p in &volume.pieces {
            let (on, at) = p.place.as_ref()?;
            if on != pv || p.start != next || p.count == 0 {
                return None;
            }
            next = p.start.checked_add(p.count)?;
            let (from, len, to) = (sectors(p.start)?, sectors(p.count)?, first_sector.checked_add(sectors(*at)?)?);
            // the numbers come from the disk: joining two pieces must not overflow either
            match runs.last_mut() {
                Some(last) if last.0.checked_add(last.1) == Some(from) && last.2.checked_add(last.1) == Some(to) => last.1 = last.1.checked_add(len)?,
                _ => runs.push((from, len, to)),
            }
        }
        (!runs.is_empty()).then_some(runs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As `vgcfgbackup` writes an Ubuntu installation whose volume was grown twice.
    const UBUNTU: &str = r#"ubuntu-vg {
	id = "Rk3ZzP-0Xb1-2c3D-4e5F-6g7H-8i9J-KlMnOp"
	seqno = 4
	format = "lvm2"			# informational
	status = ["RESIZEABLE", "READ", "WRITE"]
	flags = []
	extent_size = 8192		# 4 Megabytes
	max_lv = 0
	max_pv = 0
	metadata_copies = 0

	physical_volumes {

		pv0 {
			id = "abcdef-0123-4567-89AB-CDEF-GHIJ-KLMNOP"
			device = "/dev/nvme0n1p3"	# Hint only

			status = ["ALLOCATABLE"]
			flags = []
			dev_size = 1996290048	# 951.905 Gigabytes
			pe_start = 2048
			pe_count = 243687	# 951.902 Gigabytes
		}
	}

	logical_volumes {

		ubuntu-lv {
			id = "QwErTy-0000-1111-2222-3333-4444-555555"
			status = ["READ", "WRITE", "VISIBLE"]
			flags = []
			creation_time = 1757000000	# 2025-09-04
			creation_host = "ubuntu-server"
			segment_count = 2

			segment1 {
				start_extent = 0
				extent_count = 25600	# 100 Gigabytes

				type = "striped"
				stripe_count = 1	# linear

				stripes = [
					"pv0", 0
				]
			}
			segment2 {
				start_extent = 25600
				extent_count = 218087

				type = "striped"
				stripe_count = 1	# linear

				stripes = [
					"pv0", 25600
				]
			}
		}

		swap {
			segment_count = 2
			segment1 {
				start_extent = 0
				extent_count = 10
				type = "striped"
				stripe_count = 1
				stripes = ["pv0", 243000]
			}
			segment2 {
				start_extent = 10
				extent_count = 10
				type = "striped"
				stripe_count = 1
				stripes = ["pv0", 243500]
			}
		}

		fast {
			segment_count = 1
			segment1 {
				start_extent = 0
				extent_count = 100
				type = "raid1"
				device_count = 2
				raids = ["fast_rmeta_0", "fast_rimage_0", "fast_rmeta_1", "fast_rimage_1"]
			}
		}
	}
}
# Generated by LVM2 version 2.03.31(2) (2025-02-27): Thu Sep  4 10:00:00 2025

contents = "Text Format Volume Group"
version = 1

description = ""

creation_host = "ubuntu-server"	# Linux ubuntu-server 6.14.0 x86_64
creation_time = 1757000000	# Thu Sep  4 10:00:00 2025
"#;
    const PV: &str = "abcdef-0123-4567-89AB-CDEF-GHIJ-KLMNOP";

    #[test]
    fn a_volume_grown_in_place_is_one_run_on_its_disk() {
        let g = Group::parse(UBUNTU).unwrap();
        assert_eq!((g.name.as_str(), g.extent_sectors), ("ubuntu-vg", 8192));
        assert_eq!(g.physical, [("pv0".to_string(), PV.to_string(), 2048)]);
        let lv = &g.volumes[0];
        assert_eq!((lv.name.as_str(), lv.pieces.len()), ("ubuntu-lv", 2));
        assert_eq!(g.runs_on(lv, PV), Some(vec![(0, 243_687 * 8192, 2048)]));
    }

    #[test]
    fn a_volume_in_several_runs_names_each_run() {
        let g = Group::parse(UBUNTU).unwrap();
        let by = |name: &str| g.volumes.iter().find(|v| v.name == name).unwrap();
        let e = 8192;
        assert_eq!(g.runs_on(by("swap"), PV), Some(vec![(0, 10 * e, 2048 + 243_000 * e), (10 * e, 10 * e, 2048 + 243_500 * e)]));
    }

    #[test]
    fn what_lies_elsewhere_or_is_no_plain_volume_is_not_mapped() {
        let g = Group::parse(UBUNTU).unwrap();
        let by = |name: &str| g.volumes.iter().find(|v| v.name == name).unwrap();
        assert_eq!(g.runs_on(by("fast"), PV), None);
        assert_eq!(g.runs_on(by("ubuntu-lv"), "000000-0000-0000-0000-0000-0000-000000"), None);
        // a piece is missing: the volume has a gap
        let mut holed = by("swap").clone();
        holed.pieces.remove(0);
        assert_eq!(g.runs_on(&holed, PV), None);
    }

    #[test]
    fn pieces_at_the_end_of_the_sector_numbers_do_not_overflow() {
        // found while writing the fuzz target `lvm` (tools/fuzz): whether two pieces join was
        // decided on sums of sector numbers from the text, unchecked (a panic in a debug kernel)
        let g = Group::parse(UBUNTU).unwrap();
        let mut lv = g.volumes.iter().find(|v| v.name == "swap").unwrap().clone();
        let (big, e) = (1u64 << 50, 8192); // 2^50 extents of 8192 sectors: 2^63 sectors
        lv.pieces[0].count = big;
        lv.pieces[0].place = Some(("pv0".into(), big));
        lv.pieces[1].start = big;
        lv.pieces[1].count = 1;
        assert_eq!(g.runs_on(&lv, PV), Some(vec![(0, big * e, 2048 + big * e), (big * e, e, 2048 + 243_500 * e)]));
    }

    #[test]
    fn a_text_that_is_cut_off_or_no_group_is_refused() {
        assert_eq!(Group::parse("contents = \"Text Format Volume Group\"\n"), None);
        let cut = UBUNTU.find("logical_volumes").unwrap();
        assert_eq!(Group::parse(&UBUNTU[..cut]), None);
        assert_eq!(Group::parse("vg { extent_size = 8 logical_volumes { a { segment1 { start_extent = [[[[[[1]]]]]] } } } }"), None);
    }
}
