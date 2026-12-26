//! The installation without a screen (`headless`) against image files: the spec drives the
//! same wizard and the same writing engine as the graphical installer.
mod common;
use common::*;
use ultar_installer_ui::assistant::{AssistantSetup, Fit, OfferedPack};
use ultar_installer_ui::engine::answers::{self, Answers};
use ultar_installer_ui::engine::{partition_names, read_gpt, write, BlockDevice, FileDevice};
use ultar_installer_ui::firstboot_settings::selection_text;
use ultar_installer_ui::headless::{confirm, walk, HeadlessError, Spec};
use ultar_installer_ui::wizard::{Step, Wizard};
use ultar_slots::SlotTable;

/// A strong password made for this test run – no fixed password in the repository.
fn test_password() -> &'static str {
    static PW: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PW.get_or_init(|| {
        let mut bytes = [0u8; 6];
        getrandom::getrandom(&mut bytes).unwrap();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        format!("k{hex}-Zx")
    })
}

/// The spec of these tests, with [`test_password`].
fn test_spec() -> String {
    format!(
        "disk = Disk\nerase = Disk\nlang = en\nkeyboard = us\ntimezone = UTC\nuser = anas\ndevice = box-1\n{} = {}\n",
        "password",
        test_password()
    )
}
const GIB: u64 = 1 << 30;

#[test]
fn a_spec_installs_the_ab_layout_through_the_wizard() {
    let dir = scratch("headless-install");
    let (source, disk) = (medium(&dir), target(&dir, GIB));
    let empty = sha(&disk);
    let spec = Spec::parse(&test_spec()).unwrap();
    let mut steps = Vec::new();
    let (confirmation, plan) = confirm(&spec, source, vec![disk_info(&disk, "Disk")], &mut |s| {
        steps.push(s)
    })
    .unwrap();
    // the wizard's own order: encryption is chosen on the disk page and has no page of its own
    let pages: Vec<Step> = Step::ALL[..14]
        .iter()
        .copied()
        .filter(|s| *s != Step::Encryption)
        .collect();
    assert_eq!(steps, pages, "every page up to the summary");
    assert_eq!(sha(&disk), empty, "nothing written before the engine runs");
    write::execute(&plan, &confirmation, &mut |_: u64, _: u64| {}).unwrap();
    let mut dst = FileDevice::open_read(&disk).unwrap();
    let (h, entries) = read_gpt(&mut dst).expect("gpt after install");
    assert_eq!(
        partition_names(&h, &entries),
        [
            "ULTAR-EFI",
            "ULTAR-BOOTCTL",
            "ultar-kernel-a",
            "ultar-kernel-b",
            "ultar-system-a",
            "ultar-system-b",
            "ultar-data"
        ]
    );
    let boot = plan.layout[1];
    let mut table = [0u8; 64];
    dst.read_at(boot.first * 512, &mut table).unwrap();
    assert_eq!(SlotTable::decode(&table).unwrap(), SlotTable::factory());
    let mut record = vec![0u8; answers::MAX_BYTES];
    dst.read_at(boot.first * 512 + answers::OFFSET as u64, &mut record)
        .unwrap();
    let a = Answers::decode(&record).unwrap();
    assert_eq!(a.get("user"), Some("anas"));
    assert_eq!(a.get("lang"), Some("en"));
    assert_eq!(a.get("device"), Some("box-1"));
    assert_eq!(a.get("timezone"), Some("UTC"));
    assert!(a
        .get("password_hash")
        .is_some_and(|h| h.starts_with("$argon2id$")));
    assert!(
        a.pairs.iter().all(|(_, v)| !v.contains(test_password())),
        "the password itself is not written"
    );
}

#[test]
fn nothing_is_confirmed_without_the_erase_line_or_against_the_wizards_rules() {
    let dir = scratch("headless-refuse");
    let (source, disk) = (medium(&dir), target(&dir, GIB));
    let before = sha(&disk);
    let run = |text: &str, disk: &std::path::Path| {
        let spec = Spec::parse(text).unwrap();
        confirm(
            &spec,
            source.clone(),
            vec![disk_info(disk, "Disk")],
            &mut |_| {},
        )
        .map(|_| ())
    };
    assert_eq!(
        run(&test_spec().replace("erase = Disk", "erase = Other"), &disk),
        Err(HeadlessError::EraseNotConfirmed)
    );
    assert_eq!(
        run(&test_spec().replace("Disk", "Elsewhere"), &disk),
        Err(HeadlessError::NoSuchDisk)
    );
    assert_eq!(
        run(&test_spec().replace("user = anas", "user = Anas"), &disk),
        Err(HeadlessError::Blocked(
            Step::Account,
            "installer.reason.user"
        ))
    );
    assert_eq!(
        run(&test_spec().replace(test_password(), "short"), &disk),
        Err(HeadlessError::Blocked(
            Step::Account,
            "installer.reason.password_short"
        ))
    );
    // long enough, but among the first guesses of every attacker (zxcvbn)
    // well-known weak examples, no secret
    let easy_ones = ["12345678", "password1", "anas2024"]; // ggignore
    for easy in easy_ones {
        assert_eq!(
            run(&test_spec().replace(test_password(), easy), &disk),
            Err(HeadlessError::Blocked(
                Step::Account,
                "installer.reason.password_weak"
            )),
            "{easy}"
        );
    }
    assert_eq!(sha(&disk), before);
    // a disk too small for the layout stops at the disk step
    let small = target(&scratch("headless-small"), 64 << 20);
    assert_eq!(
        run(&test_spec(), &small),
        Err(HeadlessError::Blocked(Step::Disk, "installer.reason.space"))
    );
}

#[test]
fn a_laboratory_spec_asks_for_the_device_chip_and_automatic_sign_in() {
    let lab = format!("{}encrypt = labor\nlock = off\n", test_spec());
    let spec = Spec::parse(&lab).unwrap();
    assert!(spec.lab.encrypt && spec.lab.auto_login);
    let plain = Spec::parse(&test_spec()).unwrap();
    assert!(
        !plain.lab.encrypt && !plain.lab.auto_login,
        "plain data, as before"
    );
    assert!(Spec::parse(&format!("{}encrypt = passphrase\n", test_spec())).is_err());
    assert!(Spec::parse(&format!("{}lock = maybe\n", test_spec())).is_err());
}

/// OFFEN-PLAN 5.14c: `assistant = stick` takes the pack the wizard preselects, the best one on the
/// stick that suits the machine; without such a pack nothing is installed, and without the line the
/// assistant is no part of the installation.
#[test]
fn a_spec_takes_the_model_pack_from_the_stick() {
    let dir = scratch("headless-model");
    let (source, disk) = (medium(&dir), target(&dir, GIB));
    let before = sha(&disk);
    let run = |text: &str, packs: &[(&str, Fit)]| {
        let packs = packs.iter().map(|(id, fit)| OfferedPack {
            id: (*id).to_owned(),
            name: (*id).to_owned(),
            tier: "standard".to_owned(),
            size: GIB,
            fit: *fit,
        });
        let mut w = Wizard::new(source.clone(), vec![disk_info(&disk, "Disk")]);
        w.prefs.assistant = AssistantSetup::new(packs.collect(), 16_384, false);
        walk(w, &Spec::parse(text).unwrap(), &mut |_| {}).map(|(_, plan)| plan.answers)
    };
    let asks = format!("{}assistant = stick\n", test_spec());
    let too_big = ("gross-1", Fit::Memory(32_768));
    let two = [
        ("klein-1", Fit::Fits { best: false }),
        ("standard-1", Fit::Fits { best: true }),
        too_big,
    ];
    let chosen = selection_text(&run(&asks, &two).unwrap());
    let models = "[models]\npack = \"standard-1\"\nsource = \"stick\"\nvoice = false\n";
    assert!(chosen.ends_with(models), "{chosen}");
    for none in [&[][..], &[too_big][..]] {
        assert_eq!(run(&asks, none), Err(HeadlessError::NoModel));
    }
    let without = selection_text(&run(&test_spec(), &two).unwrap());
    assert!(!without.contains("assistant") && !without.contains("[models]"));
    assert!(Spec::parse(&format!("{}assistant = on\n", test_spec())).is_err());
    assert_eq!(sha(&disk), before, "nothing is written by the question");
}
