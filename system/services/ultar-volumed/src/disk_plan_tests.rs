//! Tests of the plans for a disk (included as `disk_plan::tests`).

use super::*;
use crate::health::Identity;
use ultar_bus::messages::volumes_disks::{Content, MAX_PART_NAME};
use ultar_hal_linux::disks::KernelDisk;

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;

/// A disk of 10 GiB with a start partition, files (ext4 that may grow) and free room behind.
fn look(table: Table) -> (Look, Vec<Slice>) {
    let disk = KernelDisk {
        name: "nvme0n1".into(),
        bytes: 10 * GIB,
        sector: 512,
        removable: false,
        system: false,
    };
    let who = Identity {
        model: "Muster SSD".into(),
        ..Identity::default()
    };
    let slice = |start, size_bytes, role, name: &str, grow_to| Slice {
        start,
        size_bytes,
        role,
        name: name.into(),
        content: Content::Ext4,
        grow_to,
        ..Slice::default()
    };
    let slices = vec![
        slice(MIB, 512 * MIB, PartRole::Boot, "EFI System", 0),
        slice(GIB, GIB, PartRole::Files, "Bilder", 4 * GIB),
        slice(5 * GIB, GIB, PartRole::Files, "", 0),
        slice(6 * GIB, 3 * GIB, PartRole::Free, "", 0),
    ];
    (Look { disk, table, who }, slices)
}

fn gpt() -> Table {
    let mut t = Gpt::new(512, 10 * GIB / 512, [1; 16]);
    let (mib, gib) = (MIB / 512, GIB / 512);
    let make = |t: &mut Gpt, place, n: u8, name: &str| {
        t.create(place, LINUX_FILES, [n; 16], name).unwrap();
    };
    make(&mut t, (mib, 512 * mib), 1, "EFI System");
    make(&mut t, (gib, gib), 2, "Bilder");
    make(&mut t, (5 * gib, gib), 3, "");
    Table::Gpt(t)
}

fn create(start: u64, size_bytes: u64, name: &str, fs: FileSystem) -> DiskChange {
    DiskChange::Create {
        start,
        size_bytes,
        name: name.into(),
        fs,
        encrypt: false,
    }
}

#[test]
fn a_change_must_fit_the_disk_as_it_is() {
    let (look, slices) = look(gpt());
    let plan = |what: DiskChange| planned(&look, &slices, &what).map(|t| t.parts().len());
    let ext4 = FileSystem::Ext4;
    assert_eq!(plan(create(6 * GIB, GIB, "Musik", ext4)), Ok(4));
    for (start, size) in [
        (6 * GIB + 512, GIB), // not aligned
        (6 * GIB, 63 * MIB),  // too small
        (6 * GIB, 4 * GIB),   // over the end
        (GIB, GIB),           // taken
        (u64::MAX & !MIB, 2 * GIB),
    ] {
        let wish = create(start, size, "x", ext4);
        assert_eq!(plan(wish), Err(ChangeOutcome::Invalid), "{start} {size}");
    }
    let long = "x".repeat(MAX_PART_NAME + 1);
    let wish = create(6 * GIB, GIB, &long, ext4);
    assert_eq!(plan(wish), Err(ChangeOutcome::Invalid));
    // the start partition goes with the whole disk only
    let (boot, files, free) = (MIB, GIB, 6 * GIB);
    assert_eq!(plan(DiskChange::Delete { start: files }), Ok(2));
    let no = [
        (boot, ChangeOutcome::Unsupported),
        (free, ChangeOutcome::Unknown),
    ];
    for (start, why) in no {
        assert_eq!(plan(DiskChange::Delete { start }), Err(why));
        let name = "neu".to_owned();
        assert_eq!(plan(DiskChange::Rename { start, name }), Err(why));
        let grow = DiskChange::Grow {
            start,
            size_bytes: 2 * GIB,
        };
        assert_eq!(plan(grow), Err(why));
    }
    let grow = |start, size_bytes| plan(DiskChange::Grow { start, size_bytes });
    assert_eq!(grow(files, 4 * GIB), Ok(3));
    assert_eq!(grow(files, 2 * GIB), Ok(3));
    assert_eq!(
        grow(files, GIB + MIB),
        Err(ChangeOutcome::Invalid),
        "too little"
    );
    assert_eq!(grow(files, 4 * GIB + MIB), Err(ChangeOutcome::Invalid));
    assert_eq!(grow(5 * GIB, 6 * GIB), Err(ChangeOutcome::Unsupported));
    assert_eq!(plan(DiskChange::NewTable), Ok(0));
}

#[test]
fn a_disk_without_a_gpt_gets_only_a_new_table() {
    for table in [Table::None, Table::Damaged, Table::Mbr(Vec::new())] {
        let (look, slices) = look(table);
        let plan = |what| planned(&look, &slices, &what).map(|t| t.parts().len());
        assert_eq!(plan(DiskChange::NewTable), Ok(0));
        let wish = create(6 * GIB, GIB, "x", FileSystem::ExFat);
        assert_eq!(plan(wish), Err(ChangeOutcome::Unsupported));
        let way = EraseWay::Overwrite;
        assert_eq!(plan(DiskChange::Erase { way }), Ok(0));
        // it cannot do that itself
        let way = EraseWay::Key;
        assert_eq!(
            plan(DiskChange::Erase { way }),
            Err(ChangeOutcome::Unsupported)
        );
    }
}

#[test]
fn the_question_names_the_disk_the_partition_and_what_happens() {
    let (mut look, slices) = look(gpt());
    let values = |look: &Look, what: DiskChange| {
        let s = subject(look, &slices, &what);
        let values: Vec<String> = s.args.into_iter().map(|(_, value)| value).collect();
        (s.tool, values.join("|"))
    };
    let asked = |look: &Look, what| values(look, what).1;
    let exfat = create(6 * GIB, 100 * MIB, " ", FileSystem::ExFat);
    assert_eq!(asked(&look, exfat), "Muster SSD|10 GB|ULTAR|100 MB");
    let start = GIB;
    let delete = asked(&look, DiskChange::Delete { start });
    assert_eq!(delete, "Muster SSD|10 GB|Bilder|1024 MB");
    let start = 5 * GIB;
    let name = " Musik ".to_owned();
    let rename = asked(&look, DiskChange::Rename { start, name });
    assert_eq!(rename, "Muster SSD|10 GB|#3|Musik");
    look.who.model.clear();
    look.disk.removable = true;
    let way = EraseWay::Overwrite;
    let (key, said) = values(&look, DiskChange::Erase { way });
    assert_eq!(
        (key.as_str(), said.as_str()),
        (CONFIRM_OVERWRITE, "USB|10 GB")
    );
    let way = EraseWay::Blocks;
    assert_eq!(values(&look, DiskChange::Erase { way }).0, CONFIRM_ERASE);
}
