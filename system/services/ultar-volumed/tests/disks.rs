//! Disks as a whole over the real bus (OFFEN-PLAN 9.9a, 9.9c, 9.13): the real `ultar-volumed`, a
//! stand-in for the system dialog, and disks that are image files of this test. Every step is
//! judged from the outside – `sgdisk`, `e2fsck`, `fsck.exfat`, where the machine has them – and
//! nothing is written without a confirmation for exactly that change.

mod bench;

use bench::*;
use std::os::unix::fs::FileExt;
use std::time::Duration;
use ultar_bus::messages::volumes::FileSystem;
use ultar_bus::messages::volumes_disks::{
    ChangeOutcome, Content, DiskChange, EraseWay, PartRole, Slice, TableKind, WorkState,
};
use ultar_svckit::testkit::{wait_until, WAIT};
use ultar_volumed::growth;
use ultar_volumed::table::{apply, Disk, Gpt};

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;
/// The built-in disk of these tests.
const DISK: &str = "nvme0n1";

fn create(start: u64, size_bytes: u64, name: &str, fs: FileSystem) -> DiskChange {
    DiskChange::Create {
        start,
        size_bytes,
        name: name.into(),
        fs,
        encrypt: false,
    }
}

/// The slices of the built-in disk.
fn slices(b: &Bench) -> Vec<Slice> {
    b.disk(DISK).slices
}

/// What cannot be is refused at once, and nobody is asked.
#[test]
fn a_change_that_cannot_be_is_refused_without_a_question() {
    let b = Bench::new("plattenohne");
    b.put_in(&[(DISK, GIB, "fest frei"), ("usb0", GIB, "wechsel system")]);
    let disk = b.disk(DISK);
    assert_eq!((disk.table, disk.slices.len()), (TableKind::None, 0));
    assert_eq!(disk.erase, [EraseWay::Overwrite]);
    assert!(b.disk("usb0").system && b.disk("usb0").erase.is_empty());
    // the system's own disk, one that is not there, a partition without a table
    assert_eq!(
        b.change("usb0", DiskChange::NewTable),
        ChangeOutcome::System
    );
    assert_eq!(
        b.change("sd0", DiskChange::NewTable),
        ChangeOutcome::Unknown
    );
    let wish = || create(MIB, 256 * MIB, "Bilder", FileSystem::Ext4);
    assert_eq!(b.change(DISK, wish()), ChangeOutcome::Unsupported);
    assert!(b.asked().is_empty());
    assert_eq!(b.done(DISK, DiskChange::NewTable), WorkState::Done);
    assert_eq!(
        b.asked(),
        ["volumes.confirm.new_table", "SSD/HDD", "1024 MB"]
    );
    assert_eq!(b.done(DISK, wish()), WorkState::Done);
    // taken room, and a partition that is none
    assert_eq!(b.change(DISK, wish()), ChangeOutcome::Invalid);
    let gone = DiskChange::Delete { start: 300 * MIB };
    assert_eq!(b.change(DISK, gone), ChangeOutcome::Unknown);
}

#[test]
fn a_disk_is_set_up_partitioned_named_enlarged_and_erased() {
    let b = Bench::new("platten");
    b.put_in(&[(DISK, GIB, "fest frei")]);
    assert_eq!(b.done(DISK, DiskChange::NewTable), WorkState::Done);
    b.verified(DISK);
    let ext4 = create(MIB, 256 * MIB, "Bilder", FileSystem::Ext4);
    assert_eq!(b.done(DISK, ext4), WorkState::Done);
    let exfat = create(600 * MIB, 128 * MIB, "Reise", FileSystem::ExFat);
    assert_eq!(b.done(DISK, exfat), WorkState::Done);
    b.verified(DISK);
    let all = slices(&b);
    let shown = |s: &Slice| (s.start / MIB, s.size_bytes / MIB, s.role, s.content);
    let files = PartRole::Files;
    let want = [
        (1, 256, files, Content::Ext4),
        (257, 343, PartRole::Free, Content::Unknown),
        (600, 128, files, Content::ExFat),
        (728, 295, PartRole::Free, Content::Unknown),
    ];
    assert_eq!(all.iter().map(shown).collect::<Vec<_>>(), want);
    assert_eq!(
        (all[0].name.as_str(), all[0].label.as_str()),
        ("Bilder", "Bilder")
    );
    assert_eq!((all[0].grow_to, all[2].grow_to), (599 * MIB, 0));
    b.checked(DISK, (MIB, 256 * MIB), "e2fsck", &["-fn"]);
    b.checked(DISK, (600 * MIB, 128 * MIB), "fsck.exfat", &["-n"]);

    let (start, size_bytes) = (MIB, 599 * MIB);
    let grow = DiskChange::Grow { start, size_bytes };
    assert_eq!(b.done(DISK, grow), WorkState::Done);
    b.verified(DISK);
    b.checked(DISK, (start, size_bytes), "e2fsck", &["-fn"]);
    assert_eq!(b.file_system(DISK, start), Some(size_bytes));
    let name = "صور".to_owned();
    assert_eq!(
        b.done(DISK, DiskChange::Rename { start, name }),
        WorkState::Done
    );
    let start = 600 * MIB;
    assert_eq!(b.done(DISK, DiskChange::Delete { start }), WorkState::Done);
    b.verified(DISK);
    let left: Vec<String> = slices(&b).into_iter().map(|s| s.name).collect();
    assert_eq!(left, ["صور", ""]);

    let way = EraseWay::Overwrite;
    assert_eq!(b.done(DISK, DiskChange::Erase { way }), WorkState::Done);
    b.verified(DISK);
    assert_eq!(b.disk(DISK).slices.len(), 1, "free room only");
    let mut inside = vec![1; 1000 * MIB as usize];
    b.image(DISK).read_exact_at(&mut inside, MIB).unwrap();
    assert!(inside.iter().all(|x| *x == 0), "nothing is left");
    let said = b.posts();
    assert!(said.contains("volumed.disk.erased"), "{said}");
}

/// No confirmation, one for something else, an old one: nothing is changed, and the app learns it.
#[test]
fn without_a_confirmation_for_exactly_this_nothing_is_changed() {
    let b = Bench::new("plattennein");
    b.put_in(&[(DISK, 256 * MIB, "fest frei")]);
    assert_eq!(b.done(DISK, DiskChange::NewTable), WorkState::Done);
    let before = b.bytes(DISK);
    let wish = || create(MIB, 64 * MIB, "Bilder", FileSystem::Ext4);
    for answer in [
        Answer::No,
        Answer::ForAnotherDisk,
        Answer::Old,
        Answer::Again,
    ] {
        b.answers(answer);
        assert_eq!(b.done(DISK, wish()), WorkState::Refused, "{answer:?}");
        assert!(b.bytes(DISK) == before, "{answer:?}");
    }
    b.answers(Answer::Yes);
    assert_eq!(b.done(DISK, wish()), WorkState::Done);
    // while the administrator is asked nothing else is begun
    b.answers(Answer::Late);
    let start = MIB;
    b.begin(DISK, DiskChange::Delete { start });
    assert_eq!(b.change(DISK, DiskChange::NewTable), ChangeOutcome::Busy);
    assert_eq!(b.end(), WorkState::Done);
}

/// Another disk that has the name by the time the administrator agrees is left alone.
#[test]
fn a_disk_that_was_swapped_meanwhile_is_left_alone() {
    let b = Bench::new("plattentausch");
    b.put_in(&[("usb0", 256 * MIB, "wechsel frei")]);
    assert_eq!(b.done("usb0", DiskChange::NewTable), WorkState::Done);
    let mut image = b.image("usb0");
    b.meanwhile(move || {
        // of the same size, with a table of its own
        let other = Gpt::new(512, 256 * MIB / 512, [9; 16]);
        apply(&mut image, &other.steps(true)).unwrap();
    });
    let wish = create(MIB, 64 * MIB, "x", FileSystem::ExFat);
    assert_eq!(b.done("usb0", wish), WorkState::Failed);
    assert_eq!(b.bytes("usb0")[568..584], [9; 16]);
    let left = b.disk("usb0").slices;
    assert!(left.iter().all(|s| s.role == PartRole::Free), "{left:?}");
    assert!(b.posts().contains("volumed.disk.failed"));
}

#[test]
fn an_encrypted_partition_opens_with_its_password_until_it_is_deleted() {
    let b = Bench::new("plattencrypt");
    b.put_in(&[(DISK, 256 * MIB, "fest frei")]);
    assert_eq!(b.done(DISK, DiskChange::NewTable), WorkState::Done);
    let empty = b.bytes(DISK);
    let wish = || DiskChange::Create {
        start: MIB,
        size_bytes: 128 * MIB,
        name: "Geheim".into(),
        fs: FileSystem::Ext4,
        encrypt: true,
    };
    // no password: no partition
    assert_eq!(b.done(DISK, wish()), WorkState::Refused);
    assert!(b.bytes(DISK) == empty);
    b.types("ein gutes Kennwort");
    assert_eq!(b.done(DISK, wish()), WorkState::Done);
    assert_eq!(slices(&b)[0].content, Content::Luks);
    // the kernel gets the key, so that the partition is open at once
    let order = std::fs::read_to_string(b.root.join("sys/kernel/ultar/laufwerke"));
    let order = order.unwrap();
    assert!(order.starts_with("auf nvme0n1-2048 "), "{order}");
    let place = (MIB, 128 * MIB);
    assert!(b.opens(DISK, place, "ein gutes Kennwort"));
    assert!(!b.opens(DISK, place, "ein anderes"));
    let start = MIB;
    assert_eq!(b.done(DISK, DiskChange::Delete { start }), WorkState::Done);
    assert!(
        !b.opens(DISK, place, "ein gutes Kennwort"),
        "its keys are gone"
    );
}

/// The disk ends in the middle of a growth: at the fourth flush.
struct Cut {
    file: std::fs::File,
    flushes: usize,
}

impl Disk for Cut {
    fn read(&self, at: u64, buf: &mut [u8]) -> std::io::Result<()> {
        self.file.read_exact_at(buf, at)
    }
    fn write(&mut self, at: u64, data: &[u8]) -> std::io::Result<()> {
        match self.flushes {
            // (of the changes themselves only every other one arrives)
            2 if (at / 512).is_multiple_of(2) => Ok(()),
            3.. => Err(std::io::ErrorKind::BrokenPipe.into()),
            _ => self.file.write_all_at(data, at),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.flushes += 1;
        self.file.sync_data()
    }
}

#[test]
fn a_growth_that_was_cut_off_is_ended_when_the_disk_is_there_again() {
    let b = Bench::new("plattenwuchs");
    b.put_in(&[("usb0", GIB, "wechsel frei")]);
    assert_eq!(b.done("usb0", DiskChange::NewTable), WorkState::Done);
    let wish = create(MIB, 200 * MIB, "Bilder", FileSystem::Ext4);
    assert_eq!(b.done("usb0", wish), WorkState::Done);
    let place = growth::Place {
        start: MIB,
        size: 800 * MIB,
    };
    // pulled out, and by the time it comes back its partition is larger and the growth half done
    b.put_in(&[]);
    std::thread::sleep(Duration::from_secs(3));
    b.enlarge("usb0", MIB, place.size);
    let mut cut = Cut {
        file: b.image("usb0"),
        flushes: 0,
    };
    assert!(growth::grow(&mut cut, place).is_err());
    assert!(growth::unfinished(&b.image("usb0"), place));
    b.list(&[("usb0", GIB, "wechsel frei")]);
    let ended = || !growth::unfinished(&b.image("usb0"), place);
    assert!(wait_until(WAIT, ended));
    b.checked("usb0", (place.start, place.size), "e2fsck", &["-fn"]);
    assert_eq!(b.file_system("usb0", MIB), Some(place.size));
}
