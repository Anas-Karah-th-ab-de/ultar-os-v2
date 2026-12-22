//! Reparieren mit Erhalt der Daten (PRE-PRODUCTION-READY P5.7, `engine::repair`).
mod common;
use common::*;
use std::path::Path;
use ultar_installer_ui::engine::{read_gpt, repair, write, BlockDevice, EngineError, FileDevice};
use ultar_installer_ui::wizard::Step;
use ultar_slots::install::Fill;
use ultar_slots::SlotTable;

fn installed(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let src = medium(dir);
    let tgt = target(dir, 300 * MIB);
    let mut w = wizard_at(&src, vec![disk_info(&tgt, "Disk")], Step::Summary);
    w.erase_confirmed = true;
    let (confirm, plan) = w.confirm_install().expect("confirm");
    write::execute(&plan, &confirm, &mut |_d: u64, _t: u64| {}).unwrap();
    (src, tgt)
}

fn part(tgt: &Path, name: &str) -> ultar_installer_ui::engine::Existing {
    let info = disk_info(tgt, "Disk");
    info.table
        .unwrap()
        .into_iter()
        .find(|e| e.name == name)
        .unwrap()
}

fn bytes(path: &Path, first: u64, len: u64) -> Vec<u8> {
    let mut f = FileDevice::open_read(path).unwrap();
    let mut b = vec![0u8; len as usize];
    f.read_at(first, &mut b).unwrap();
    b
}

fn poke(path: &Path, at: u64, data: &[u8]) {
    use std::os::unix::fs::FileExt;
    let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    f.write_all_at(data, at).unwrap();
    f.sync_all().unwrap();
}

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
    let plan = repair::plan(&src, &disk).unwrap();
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
        repair::plan(&src, &info),
        Err(EngineError::Repair("installer.repair.not_ultar"))
    );
    // the medium itself
    assert_eq!(
        repair::plan(&src, &disk_info(&src, "Medium")),
        Err(EngineError::TargetIsSource)
    );
    // the table changed after planning: nothing is written
    let disk = disk_info(&tgt, "Disk");
    let plan = repair::plan(&src, &disk).unwrap();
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
