//! The questions about a disk as a whole (boards DisksPartitions, DisksCreate, DisksErase; OFFEN-PLAN
//! 9.9a, 9.9c, 9.13): what the person fills in, whether it fits, and the change it comes to. The
//! drive service checks it again and asks an administrator before it does anything.

use ultar_bus::messages::volumes::FileSystem;
use ultar_bus::messages::volumes_disks::{
    ChangeDisk, ChangeOutcome, Disk, DiskChange, EraseWay, PartRole, Slice, ALIGN, MAX_PART_NAME,
    MIN_PART,
};
use ultar_i18n::numbers::{format_fixed, normalize_number_input};
use ultar_i18n::unseen::without_unseen;
use ultar_i18n::Lang;

/// Bytes of a gigabyte, as every size on the screen counts them.
const GB: u64 = 1 << 30;

/// What is to be done with a disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// A new, empty partition table.
    Table,
    /// A new partition in the free room of `most` bytes at `start`.
    Create {
        /// Where the room begins.
        start: u64,
        /// Its bytes.
        most: u64,
    },
    /// Another name for the partition at `start`.
    Rename {
        /// Where it begins.
        start: u64,
    },
    /// More room for the partition at `start`.
    Grow {
        /// Where it begins.
        start: u64,
        /// Its bytes now.
        now: u64,
        /// What it can have.
        most: u64,
    },
    /// The partition at `start` goes.
    Delete {
        /// Where it begins.
        start: u64,
    },
    /// Everything on the disk goes for good.
    Erase,
}

/// A question about a disk, as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The disk.
    pub disk: String,
    /// What to do.
    pub what: What,
    /// The name as typed.
    pub name: String,
    /// The size as typed, in gigabytes.
    pub size: String,
    /// What the size field held at first: all of the room.
    all: String,
    /// The new file system.
    pub fs: FileSystem,
    /// The new partition gets a password.
    pub encrypt: bool,
    /// How the disk is erased.
    pub way: EraseWay,
}

/// `bytes` in gigabytes with two decimals, rounded down.
fn gigabytes(bytes: u64, lang: Lang) -> String {
    let hundredths = u128::from(bytes) * 100 / u128::from(GB);
    format_fixed(i64::try_from(hundredths).unwrap_or(i64::MAX), 2, lang)
}

/// A number of gigabytes as typed – with a point or a comma, in any digits – as bytes in whole
/// [`ALIGN`] units. `None`: it is none.
fn typed(text: &str) -> Option<u64> {
    let text = normalize_number_input(text);
    // the last mark is the decimal one, the others group the digits
    let (whole, part) = match text.rfind([',', '.']) {
        Some(at) => (&text[..at], &text[at + 1..]),
        None => (text.as_str(), ""),
    };
    let whole: String = whole.chars().filter(|c| !matches!(c, ',' | '.')).collect();
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if (whole.is_empty() && part.is_empty()) || !digits(&whole) || !digits(part) {
        return None;
    }
    let whole: u64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let part: String = part.chars().take(6).collect();
    let scale = 10u64.pow(part.len() as u32);
    let part: u64 = if part.is_empty() {
        0
    } else {
        part.parse().ok()?
    };
    let bytes = whole.checked_mul(GB)?.checked_add(part * GB / scale)?;
    Some(bytes / ALIGN * ALIGN)
}

impl Question {
    /// The question `what` about `disk`; `name`: what stands in the field at first.
    pub fn new(disk: &Disk, what: What, name: &str, lang: Lang) -> Question {
        let all = match &what {
            What::Create { most, .. } | What::Grow { most, .. } => gigabytes(*most, lang),
            _ => String::new(),
        };
        Question {
            disk: disk.id.clone(),
            what,
            name: without_unseen(name),
            size: all.clone(),
            all,
            fs: FileSystem::ExFat,
            encrypt: false,
            way: disk.erase.first().copied().unwrap_or(EraseWay::Overwrite),
        }
    }

    /// Whether the partition has a name to type here.
    pub fn has_name(&self) -> bool {
        matches!(self.what, What::Create { .. } | What::Rename { .. })
    }

    /// The most bytes the size field takes; `None`: there is no such field.
    pub fn most(&self) -> Option<u64> {
        match self.what {
            What::Create { most, .. } | What::Grow { most, .. } => Some(most),
            _ => None,
        }
    }

    /// The size that is wanted; `None`: what was typed is no number, too little or too much.
    fn bytes(&self) -> Option<u64> {
        let most = self.most()?;
        if self.size.trim() == self.all {
            return Some(most);
        }
        let least = match self.what {
            What::Grow { now, .. } => now + MIN_PART,
            _ => MIN_PART,
        };
        typed(&self.size).filter(|bytes| (least..=most).contains(bytes))
    }

    /// Why the size does not fit (a text key).
    pub fn size_error(&self) -> Option<&'static str> {
        let fits = self.most().is_none() || self.bytes().is_some();
        (!fits).then_some("disks.change.size_bad")
    }

    /// Why the name does not fit (a text key).
    pub fn name_error(&self) -> Option<&'static str> {
        let long = self.name.trim().encode_utf16().count() > MAX_PART_NAME;
        (self.has_name() && long).then_some("disks.format.name_long")
    }

    /// The change this question comes to, once everything in it fits.
    pub fn wish(&self) -> Option<ChangeDisk> {
        if self.name_error().is_some() {
            return None;
        }
        let name = self.name.trim().to_owned();
        let what = match self.what {
            What::Table => DiskChange::NewTable,
            What::Create { start, .. } => DiskChange::Create {
                start,
                size_bytes: self.bytes()?,
                name,
                fs: self.fs,
                encrypt: self.encrypt,
            },
            What::Rename { start } => DiskChange::Rename { start, name },
            What::Grow { start, .. } => DiskChange::Grow {
                start,
                size_bytes: self.bytes()?,
            },
            What::Delete { start } => DiskChange::Delete { start },
            What::Erase => DiskChange::Erase { way: self.way },
        };
        let disk = self.disk.clone();
        Some(ChangeDisk { disk, what })
    }

    /// The text key of its button.
    pub fn go_key(&self) -> &'static str {
        match self.what {
            What::Table => "disks.change.table_go",
            What::Create { .. } => "disks.change.create_go",
            What::Rename { .. } => "disks.change.rename_go",
            What::Grow { .. } => "disks.change.grow_go",
            What::Delete { .. } => "disks.change.delete_go",
            What::Erase => "disks.change.erase_go",
        }
    }

    /// Whether files are lost by it.
    pub fn loses(&self) -> bool {
        matches!(self.what, What::Table | What::Delete { .. } | What::Erase)
    }
}

/// What may be done with a partition: another name, more room, or that it goes. One a computer
/// starts from, and the parts of a system, go only with the whole disk.
pub fn offers(slice: &Slice) -> Vec<What> {
    let (start, now, most) = (slice.start, slice.size_bytes, slice.grow_to);
    match slice.role {
        PartRole::Boot | PartRole::Ultar | PartRole::Windows | PartRole::Free => Vec::new(),
        _ => {
            let grow = (most > 0).then_some(What::Grow { start, now, most });
            let rename = [What::Rename { start }];
            let all = rename.into_iter().chain(grow);
            all.chain([What::Delete { start }]).collect()
        }
    }
}

/// Why a change was not taken (a text key); `None`: an administrator is asked now.
pub fn refusal(outcome: ChangeOutcome) -> Option<&'static str> {
    match outcome {
        ChangeOutcome::Asked => None,
        ChangeOutcome::Busy => Some("disks.notice.change_busy"),
        ChangeOutcome::System => Some("disks.notice.change_system"),
        ChangeOutcome::Unknown => Some("disks.notice.change_gone"),
        ChangeOutcome::Invalid => Some("disks.notice.change_invalid"),
        ChangeOutcome::Unsupported => Some("disks.notice.change_unsupported"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    fn question(what: What) -> Question {
        Question::new(&Disk::default(), what, "Bilder", Lang::De)
    }

    #[test]
    fn a_size_is_read_as_people_write_it() {
        for (text, mib) in [
            ("1", 1024),
            ("1,5", 1536),
            ("1.5", 1536),
            ("١٫٥", 1536),
            (" 0,25 ", 256),
            (",5", 512),
            ("1.024,5", 1_049_088),
        ] {
            assert_eq!(typed(text), Some(mib * MIB), "{text}");
        }
        for text in ["", ",", "x", "1,5x", "-1", "99999999999999999999"] {
            assert_eq!(typed(text), None, "{text}");
        }
    }

    #[test]
    fn the_size_is_all_of_the_room_until_another_one_is_typed() {
        let (start, most) = (MIB, 343 * MIB);
        let mut q = question(What::Create { start, most });
        assert_eq!(q.size, "0,33");
        let size = |q: &Question| match q.wish()?.what {
            DiskChange::Create { size_bytes, .. } => Some(size_bytes),
            _ => None,
        };
        assert_eq!(
            size(&q),
            Some(most),
            "rounded on the screen, not in the wish"
        );
        q.size = "0,25".into();
        assert_eq!(size(&q), Some(256 * MIB));
        for bad in ["0,05", "0,4", "viel"] {
            q.size = bad.into();
            assert_eq!(
                (size(&q), q.size_error()),
                (None, Some("disks.change.size_bad"))
            );
        }
        let now = 200 * MIB;
        let mut q = question(What::Grow { start, now, most });
        assert!(q.wish().is_some());
        q.size = "0,2".into();
        assert!(q.wish().is_none(), "less than 64 MB more");
    }

    #[test]
    fn a_name_of_the_table_is_36_characters_at_most() {
        let mut q = question(What::Rename { start: MIB });
        q.name = "ص".repeat(36);
        assert!(q.wish().is_some());
        q.name.push('x');
        assert!(q.wish().is_none() && q.name_error().is_some());
        // where no name is asked for, none can be wrong
        let mut q = question(What::Table);
        q.name = "x".repeat(99);
        assert_eq!(q.wish().unwrap().what, DiskChange::NewTable);
    }

    #[test]
    fn a_start_partition_offers_nothing() {
        let slice = |role, grow_to| Slice {
            role,
            grow_to,
            ..Slice::default()
        };
        for role in [
            PartRole::Boot,
            PartRole::Ultar,
            PartRole::Windows,
            PartRole::Free,
        ] {
            assert!(offers(&slice(role, 0)).is_empty(), "{role:?}");
        }
        assert_eq!(offers(&slice(PartRole::Files, 0)).len(), 2);
        assert_eq!(offers(&slice(PartRole::Files, 5)).len(), 3);
    }
}
