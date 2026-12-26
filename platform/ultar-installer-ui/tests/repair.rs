//! Reparieren mit Erhalt der Daten (PRE-PRODUCTION-READY P5.7, `engine::repair`).
mod common;
use common::*;
use ultar_installer_ui::engine::{read_gpt, repair, EngineError, FileDevice};
use ultar_installer_ui::wizard::Step;
use ultar_slots::install::Fill;
use ultar_slots::SlotTable;

#[test]
fn repair_rewrites_the_system_and_keeps_data_and_table() {
    let dir = scratch("repair");
    let (src, tgt) = installed(&dir);
    let data = part(&tgt, "ultar-data");
    // the person's data: a mark in the data partition; a broken system: slot A and the start partition
    poke(&tgt, data.first * 512 + 4096, b"DATEN-DER-PERSON");
    let sys = part(&tgt, "ultar-system-a");
    let esp = part(&tgt, "ULTAR-EFI");
    poke(&tgt, sys.first * 512, &[0xEE; 8192]);
    poke(&tgt, esp.first * 512 + 512, &[0xEE; 512]);
    let data_before = bytes(&tgt, data.first * 512, data.bytes());
    let gpt_before = bytes(&tgt, 0, 34 * 512);
    let disk = disk_info(&tgt, "Disk");
    assert!(repair::possible(&disk));
    let plan = repair::plan(&src, &disk, None).unwrap();
    // the user must type the shown name
    assert!(plan.confirm("Disk", "disk").is_none());
    assert!(plan.confirm("", "").is_none());
    let confirm = plan.confirm("Disk", "Disk").unwrap();
    repair::execute(&plan, &confirm, &mut |_d: u64, _t: u64| {}).unwrap();
    // data and partition table bit for bit
    assert!(
        bytes(&tgt, data.first * 512, data.bytes()) == data_before,
        "data kept"
    );
    assert!(bytes(&tgt, 0, 34 * 512) == gpt_before, "table kept");
    assert!(read_gpt(&mut FileDevice::open_read(&tgt).unwrap()).is_some());
    // system again as on the medium, boot control in factory state
    for (t, e) in &plan.parts {
        if let Fill::Copy((f, l)) = t.fill {
            let n = (l - f + 1) * 512;
            let mut want = bytes(&src, f * 512, n);
            if t.name == "ULTAR-EFI" {
                want[0] = bytes(&tgt, e.first * 512, 1)[0]; // unparked on the target
            }
            assert!(
                bytes(&tgt, e.first * 512, n) == want,
                "{} rewritten",
                t.name
            );
        }
    }
    let boot = part(&tgt, "ULTAR-BOOTCTL");
    let table = bytes(&tgt, boot.first * 512, 64);
    assert_eq!(SlotTable::decode(&table).unwrap(), SlotTable::factory());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn repair_refuses_other_disks_changed_tables_and_the_medium() {
    let dir = scratch("repair-no");
    let (src, tgt) = installed(&dir);
    // not Ultar: a disk with another system only
    let other = dir.join("other.img");
    gpt_image(&other, 300 * MIB, &[("Windows", 2048, 65 * 2048 - 1)]);
    let info = disk_info(&other, "Other");
    assert!(!repair::possible(&info));
    assert_eq!(
        repair::plan(&src, &info, None),
        Err(EngineError::Repair("installer.repair.not_ultar"))
    );
    // the medium itself
    assert_eq!(
        repair::plan(&src, &disk_info(&src, "Medium"), None),
        Err(EngineError::TargetIsSource)
    );
    // the table changed after planning: nothing is written
    let disk = disk_info(&tgt, "Disk");
    let plan = repair::plan(&src, &disk, None).unwrap();
    let confirm = plan.confirm("Disk", "Disk").unwrap();
    let mut changed = plan.clone();
    changed.table[0].last += 1;
    let before = bytes(&tgt, 0, 300 * MIB);
    let r = repair::execute(&changed, &confirm, &mut |_d: u64, _t: u64| {});
    assert_eq!(r, Err(EngineError::TargetChanged));
    assert!(bytes(&tgt, 0, 300 * MIB) == before, "nothing written");
    // a confirmation for another size is refused as well
    let mut bigger = plan.clone();
    bigger.target_bytes += 512;
    assert_eq!(
        repair::execute(&bigger, &confirm, &mut |_d: u64, _t: u64| {}),
        Err(EngineError::TargetChanged)
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_medium_older_than_the_confirmed_system_is_refused_before_writing() {
    let dir = scratch("repair-old");
    let (src, tgt) = installed(&dir);
    let kernel = part(&src, "ultar-kernel").first * 512;
    let (a, b) = (part(&tgt, "ultar-kernel-a"), part(&tgt, "ultar-kernel-b"));
    put_kernel(&src, kernel, 5);
    let disk = disk_info(&tgt, "Disk");
    // the same version, and a newer one in slot B that was never confirmed (factory table: only A)
    put_kernel(&tgt, a.first * 512, 5);
    put_kernel(&tgt, b.first * 512, 9);
    assert!(repair::plan(&src, &disk, None).is_ok());
    put_kernel(&tgt, a.first * 512, 6);
    assert_eq!(
        repair::plan(&src, &disk, None),
        Err(EngineError::Older(5, 6))
    );
    // no readable slot table: both slots count
    let ctl = part(&tgt, "ULTAR-BOOTCTL").first * 512;
    poke(&tgt, ctl, &[0; 64]);
    poke(&tgt, ctl + 32 * 1024, &[0; 64]);
    assert_eq!(
        repair::plan(&src, &disk, None),
        Err(EngineError::Older(5, 9))
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// OFFEN-PLAN 7.35 l: a medium below this machine's rollback floor would erase the disk and then not start.
#[test]
fn a_medium_below_the_rollback_floor_is_refused_by_repair_and_installation() {
    use ultar_installer_ui::wizard::Wizard;
    let dir = scratch("floor");
    let (src, tgt) = installed(&dir);
    let disk = disk_info(&tgt, "Disk");
    put_kernel(&src, part(&src, "ultar-kernel").first * 512, 5);
    let before = sha(&tgt);
    // the repair: the disk's own kernels carry no version here, the machine's floor alone decides
    assert_eq!(
        repair::plan(&src, &disk, Some(6)),
        Err(EngineError::Older(5, 6))
    );
    assert!(repair::plan(&src, &disk, Some(5)).is_ok());
    // the installation: planned again with every choice, blocked with the same text
    for (floor, reason) in [
        (Some(6), Some("installer.repair.older")),
        (Some(5), None),
        (None, None),
    ] {
        let mut w = Wizard::with_tpm(src.clone(), vec![disk.clone()], false);
        w.encryption = ultar_installer_ui::wizard::Encryption::None;
        w.machine.floor = floor;
        w.choose_disk(0);
        w.step = Step::Disk;
        assert_eq!(w.blocked(), reason, "{floor:?}");
        // no way round it: the summary gives no confirmation either
        w.step = Step::Summary;
        w.erase_confirmed = true;
        assert_eq!(w.confirm_install().is_err(), reason.is_some(), "{floor:?}");
    }
    assert_eq!(sha(&tgt), before, "nothing written");
    std::fs::remove_dir_all(dir).unwrap();
}
