//! Repairing an installed Ultar OS from the assistant (board InstallerRepair, OFFEN-PLAN P5.7),
//! clicked as a person does on a disk image: what is offered, what has to be typed, and byte for
//! byte what the repair writes – never anything of the person's data.
mod common;

use common::*;
use std::path::{Path, PathBuf};
use ultar_i18n::Lang;
use ultar_installer_ui::action::Act;
use ultar_installer_ui::engine::{repair, write, EngineError, Existing};
use ultar_installer_ui::wizard::{DiskMode, Step};
use ultar_installer_ui::{Exit, InstallerApp};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::{audit, Size};

const LANGS: [Lang; 3] = [Lang::Ar, Lang::De, Lang::En];
/// What a disk of the kernel's name `nvme0n1` is called.
const CALLED: [&str; 3] = ["قرص", "Festplatte", "Disk"];

/// The assistant on the step before the disk, with `disks` (image, kernel's name).
fn before_the_disk(src: &Path, disks: &[(&Path, &str)], lang: Lang) -> InstallerApp {
    let disks = disks.iter().map(|(p, name)| disk_info(p, name)).collect();
    let mut w = wizard_at(src, disks, Step::Extras);
    w.account = Default::default();
    app_with(&world(), w, lang, ThemeKind::Dark, Size::new(1280.0, 800.0))
}

fn press(app: &mut InstallerApp, act: Act) {
    let node = app
        .view
        .registry
        .node(act)
        .unwrap_or_else(|| panic!("{act:?}"));
    click(app, node);
}

/// Chooses option `n` of a group or list.
fn choose(app: &mut InstallerApp, act: Act, n: usize) {
    let node = app.view.registry.node(act).unwrap();
    let kind = ActionKind::Selected(n);
    app.actions(vec![Action { node, kind }]).unwrap();
}

fn type_name(app: &mut InstallerApp, name: &str) {
    let node = app.view.registry.node(Act::RepairName).unwrap();
    app.ui.set_text(node, name).unwrap();
    let kind = ActionKind::TextChanged;
    app.actions(vec![Action { node, kind }]).unwrap();
}

/// Why "Next" does not go on, as the button and the text beside it have it.
fn stops(app: &InstallerApp) -> Option<&'static str> {
    let reason = app.model.wizard.blocked();
    let next = app.view.next.unwrap();
    assert_eq!(app.ui.is_disabled(next), reason.is_some(), "{reason:?}");
    reason
}

/// Everything the page says, without the marks that keep a name's direction.
fn said(app: &mut InstallerApp) -> String {
    let tr = app.ui.translator().clone();
    let tree = app.ui.a11y_tree();
    let labels = tree
        .iter()
        .flat_map(|n| [&n.name, &n.value, &n.description]);
    let texts = labels.flatten().map(|l| l.resolve(&tr).into_owned());
    let texts = texts.collect::<Vec<_>>().join("\n");
    texts.replace(['\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}'], "")
}

fn keep(app: &mut InstallerApp, name: &str) {
    if let Some(dir) = std::env::var_os("ULTAR_CONFORMANCE_OUT") {
        write_png(&PathBuf::from(dir).join(format!("{name}.png")), &mut app.ui);
    }
}

/// Nothing on the page is cut, squeezed or without its text.
fn is_whole(app: &mut InstallerApp, what: &str) {
    let (_, drawn) = audit::record(|| ultar_ui::snapshot::render(&mut app.ui).unwrap());
    let problems = audit::problems(&drawn);
    assert!(problems.is_empty(), "{what}: {problems:?}");
    let raw = said(app)
        .lines()
        .find(|l| l.starts_with("installer."))
        .map(str::to_owned);
    assert_eq!(raw, None, "{what}");
}

/// The name as it is shown lets on, and nothing else.
fn only_its_name_lets_on(app: &mut InstallerApp, called: &str) {
    for (typed, reason) in [
        ("", Some("installer.reason.repair_name")),
        ("nvme0n1", Some("installer.reason.repair_name")),
        (called, None),
        (
            &called[..called.len() - 2],
            Some("installer.reason.repair_name"),
        ),
        (&format!(" {} ", called.to_uppercase()), None),
    ] {
        type_name(app, typed);
        assert_eq!(stops(app), reason, "{called}: {typed:?}");
    }
}

#[test]
fn a_disk_with_ultar_is_offered_its_repair_first_and_its_name_is_typed() {
    let dir = scratch("ui-repair");
    let (src, tgt) = installed(&dir);
    put_kernel(&src, part(&src, "ultar-kernel").first * 512, 9014);
    put_kernel(&tgt, part(&tgt, "ultar-kernel-a").first * 512, 9009);
    for (lang, called) in LANGS.into_iter().zip(CALLED) {
        let mut app = before_the_disk(&src, &[(&tgt, "nvme0n1")], lang);
        press(&mut app, Act::Next);
        let w = &app.model.wizard;
        assert_eq!((w.step, w.layout.mode), (Step::Disk, DiskMode::Repair));
        assert_eq!(
            w.modes(),
            [DiskMode::Repair, DiskMode::Whole, DiskMode::Manual]
        );
        let page = said(&mut app);
        assert!(page.contains("Ultar OS 0.9.9"), "{lang:?}: {page}");
        assert!(
            page.contains("ultar-data") && page.contains("48"),
            "{lang:?}"
        );
        is_whole(&mut app, &format!("{lang:?}"));
        keep(&mut app, &format!("InstallerRepair-{}", lang.code()));
        only_its_name_lets_on(&mut app, called);
        press(&mut app, Act::Next);
        assert_eq!(
            app.model.wizard.step,
            Step::Summary,
            "no account is asked for"
        );
        let sum = said(&mut app);
        assert!(sum.contains(called) && sum.contains("ultar-data"), "{sum}");
        is_whole(&mut app, &format!("{lang:?}, summary"));
        keep(
            &mut app,
            &format!("InstallerRepair-summary-{}", lang.code()),
        );
        for step in [Step::Encryption, Step::Account, Step::TimeZone] {
            assert!(!app.model.wizard.jump(step), "{step:?} is left out");
        }
        press(&mut app, Act::Prev);
        assert_eq!(
            app.model.wizard.step,
            Step::Disk,
            "back past what is left out"
        );
        assert_eq!(stops(&app), None, "what was typed is still there");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// Where the system's partitions are on `tgt`, in bytes (from, to).
fn system_of(tgt: &Path) -> Vec<(u64, u64)> {
    let start = ["ULTAR-EFI", "ULTAR-BOOTCTL"];
    let slots = [
        "ultar-kernel-a",
        "ultar-kernel-b",
        "ultar-system-a",
        "ultar-system-b",
    ];
    let system = start.into_iter().chain(slots).map(|name| part(tgt, name));
    let span = |e: Existing| (e.first * 512, e.first * 512 + e.bytes());
    system.map(span).collect()
}

/// The whole image before and after: only the system's partitions are other bytes.
#[test]
fn a_repair_writes_the_system_and_not_one_byte_of_the_persons_data() {
    let dir = scratch("ui-repair-bytes");
    let (src, tgt) = installed(&dir);
    let data = part(&tgt, "ultar-data");
    poke(&tgt, data.first * 512 + 4096, b"DATEN-DER-PERSON");
    poke(
        &tgt,
        data.first * 512 + data.bytes() - 16,
        b"LETZTE-16-BYTES!",
    );
    // a broken system
    for name in ["ULTAR-EFI", "ultar-system-a", "ultar-kernel-a"] {
        poke(&tgt, part(&tgt, name).first * 512, &[0xEE; 8192]);
    }
    let size = std::fs::metadata(&tgt).unwrap().len();
    let before = bytes(&tgt, 0, size);
    let mut app = before_the_disk(&src, &[(&tgt, "nvme0n1")], Lang::De);
    press(&mut app, Act::Next);
    type_name(&mut app, "Festplatte");
    press(&mut app, Act::Next);
    assert!(
        app.take_repair().is_none(),
        "nothing before the last button"
    );
    assert!(bytes(&tgt, 0, size) == before, "and nothing written");
    press(&mut app, Act::Next);
    assert!(app.take_install().is_none(), "no installation comes of it");
    let (confirm, plan) = app.take_repair().expect("the repair, confirmed");
    assert_eq!(app.model.wizard.step, Step::Install);
    let mut steps = 0;
    repair::execute(&plan, &confirm, &mut |_d: u64, _t: u64| steps += 1).unwrap();
    assert!(steps > 0);
    let after = bytes(&tgt, 0, size);
    let system = system_of(&tgt);
    let mut changed = 0;
    for (at, (a, b)) in before.iter().zip(&after).enumerate() {
        if a != b {
            changed += 1;
            let within = |&(from, to): &(u64, u64)| (from..to).contains(&(at as u64));
            assert!(system.iter().any(within), "byte {at} is none of the system");
        }
    }
    assert!(changed > 8192, "the broken system is written anew");
    let kept = |from: u64, text: &[u8]| after[from as usize..].starts_with(text);
    assert!(kept(data.first * 512 + 4096, b"DATEN-DER-PERSON"));
    app.finished(Ok(())).unwrap();
    let page = said(&mut app);
    assert!(page.contains("Ultar OS ist repariert"), "{page}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// Whoever goes over to an installation loses the data, so it asks for all an installation asks.
#[test]
fn an_installation_never_comes_of_a_repair_unasked() {
    let dir = scratch("ui-repair-over");
    let (src, tgt) = installed(&dir);
    let before = sha(&tgt);
    let mut app = before_the_disk(&src, &[(&tgt, "nvme0n1")], Lang::En);
    press(&mut app, Act::Next);
    type_name(&mut app, "Disk");
    press(&mut app, Act::Next);
    press(&mut app, Act::Edit(Step::Disk));
    assert!(app.model.wizard.editing);
    choose(&mut app, Act::DiskMode, 1);
    let page = said(&mut app);
    assert!(page.contains("including your data of Ultar OS"), "{page}");
    assert_eq!(app.model.wizard.layout.mode, DiskMode::Whole);
    // not back to the summary: the account comes, and it is empty
    press(&mut app, Act::Next);
    assert_eq!(app.model.wizard.step, Step::Account);
    assert!(stops(&app).is_some());
    let w = &mut app.model.wizard;
    w.step = Step::Summary;
    assert_eq!(w.blocked(), Some("installer.reason.confirm"));
    assert!(w.confirm_repair().is_err() && w.confirm_install().is_err());
    // and the other way round: the erase line of the installation confirms no repair
    w.erase_confirmed = true;
    w.set_mode(DiskMode::Repair);
    w.layout.repair.typed.clear();
    assert!(w.confirm_repair().is_err() && w.confirm_install().is_err());
    // left at the last step: nothing was written
    let mut app = before_the_disk(&src, &[(&tgt, "nvme0n1")], Lang::En);
    press(&mut app, Act::Next);
    type_name(&mut app, "Disk");
    press(&mut app, Act::Next);
    press(&mut app, Act::Cancel);
    press(&mut app, Act::CancelYes);
    assert_eq!(app.exit(), Some(Exit::Cancelled));
    assert!(app.take_repair().is_none() && app.take_install().is_none());
    assert_eq!(sha(&tgt), before, "nothing written");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_a_disk_with_ultar_is_repaired_and_an_older_medium_says_so() {
    let dir = scratch("ui-repair-which");
    let (src, tgt) = installed(&dir);
    let other = dir.join("other.img");
    gpt_image(&other, 300 * MIB, &[("Windows", 2048, 65 * 2048 - 1)]);
    let disks = [(tgt.as_path(), "nvme0n1"), (other.as_path(), "nvme1n1")];
    let mut app = before_the_disk(&src, &disks, Lang::De);
    press(&mut app, Act::Next);
    type_name(&mut app, "Festplatte 1");
    assert_eq!(stops(&app), None, "two disks have numbers");
    // the other disk: no word of a repair, and what was typed does not count there
    choose(&mut app, Act::DiskSelect, 1);
    let w = &app.model.wizard;
    let kinds = [DiskMode::Whole, DiskMode::Beside, DiskMode::Manual];
    assert_eq!((w.layout.mode, w.modes()), (DiskMode::Whole, &kinds[..]));
    assert!(!said(&mut app).contains("reparieren"));
    choose(&mut app, Act::DiskSelect, 0);
    assert_eq!(app.model.wizard.layout.mode, DiskMode::Repair);
    assert_eq!(stops(&app), Some("installer.reason.repair_name"));
    // a medium older than the system on the disk
    put_kernel(&src, part(&src, "ultar-kernel").first * 512, 9013);
    put_kernel(&tgt, part(&tgt, "ultar-kernel-a").first * 512, 9014);
    let before = sha(&tgt);
    let mut app = before_the_disk(&src, &[(&tgt, "nvme0n1")], Lang::De);
    press(&mut app, Act::Next);
    type_name(&mut app, "Festplatte");
    assert_eq!(stops(&app), Some("installer.repair.older"));
    let page = said(&mut app);
    assert!(
        page.contains("Ultar OS 0.9.14") && page.contains("älter als"),
        "{page}"
    );
    assert_eq!(sha(&tgt), before);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Without a screen nothing changed: a disk with Ultar OS is installed on when the file says so.
#[test]
fn the_wizard_alone_goes_on_installing() {
    let dir = scratch("ui-repair-headless");
    let (src, tgt) = installed(&dir);
    let mut w = wizard_at(&src, vec![disk_info(&tgt, "nvme0n1")], Step::Disk);
    assert!(w.finds_ultar() && w.layout.mode == DiskMode::Whole);
    assert_eq!(w.blocked(), None);
    w.step = Step::Summary;
    w.erase_confirmed = true;
    let (confirm, plan) = w.confirm_install().unwrap();
    write::execute(&plan, &confirm, &mut |_d: u64, _t: u64| {}).unwrap();
    // a repair that cannot be planned is no installation either
    let mut w = wizard_at(&src, vec![disk_info(&src, "usb0")], Step::Disk);
    w.set_mode(DiskMode::Repair);
    assert!(w.blocked().is_some() && w.plan.is_none());
    w.layout.repair.plan = Some(Err(EngineError::TargetIsSource));
    assert_eq!(w.blocked(), Some("installer.reason.source"));
    std::fs::remove_dir_all(dir).unwrap();
}
