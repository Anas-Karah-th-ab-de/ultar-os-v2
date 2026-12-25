//! Where a new backup can go: what the page offers of the drives of a real device, which one is
//! chosen, and what it says of one that is too small.
#![allow(clippy::unwrap_used)]

mod world;

use std::time::{Duration, Instant};
use ultar_backup::app::{BackupApp, Page, Target};
use ultar_bus::messages::volumes::{DriveKind, Mounted, VolumesState};
use ultar_i18n::Lang;
use ultar_ui::event::ActionKind;
use world::*;

/// A device whose drives are the folders `names`.
fn device(name: &str, names: &[&str]) -> World {
    let w = World::new(name);
    let drives = w.0.join("areas/removable");
    std::fs::remove_dir(drives.join("STICK")).unwrap();
    for name in names {
        std::fs::create_dir(drives.join(name)).unwrap();
    }
    w
}

fn can_go(app: &BackupApp) -> bool {
    !app.ui.is_disabled(app.node(Target::Go).unwrap())
}

fn chosen(app: &BackupApp) -> Option<usize> {
    app.ui
        .radio_selected(app.node(Target::Place).unwrap())
        .unwrap()
}

/// Turns of the window until `there`.
fn until(app: &mut BackupApp, what: &str, there: impl Fn(&mut BackupApp) -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !there(app) {
        assert!(Instant::now() < end, "{what}: {}", read(app));
        std::thread::sleep(Duration::from_millis(20));
        app.poll().unwrap();
    }
}

fn make(app: &mut BackupApp) {
    write(app, Target::Words, WORDS);
    write(app, Target::Again, WORDS);
    click(app, Target::Go);
    assert!(wait(app));
    assert_eq!(said(app), Some("backup.done"));
}

/// The test device on 25.12.2026: Ubuntu on the built-in disk and a stick with three partitions.
/// The start partition of Ubuntu was chosen, and most drives had the names of the kernel.
#[test]
fn of_the_seven_drives_of_the_device_the_page_offers_the_stick_by_its_name() {
    let names = [
        "nvme0n1-2048",
        "nvme0n1-2203648",
        "nvme0n1-6397952",
        "nvme0n1-635543552",
        "usb0-2048",
        "usb0-34816",
        "usb0-6000640",
    ];
    let w = device("seven", &names);
    let outside = w.outside("data");
    outside.drives_are(VolumesState {
        mounted: vec![
            drive(names[1], DriveKind::Disk, ""),
            drive(names[2], DriveKind::Disk, ""),
            drive(names[3], DriveKind::Disk, ""),
            drive(names[6], DriveKind::Usb, "ULTAR-PRUEF"),
        ],
        boot: vec![
            drive(names[0], DriveKind::Disk, ""),
            drive(names[4], DriveKind::Usb, ""),
            drive(names[5], DriveKind::Usb, ""),
        ],
        ..VolumesState::default()
    });
    let mut app = w.open_with("data", Lang::De, WIDE, outside.clone());
    click(&mut app, Target::SetUp);
    let text = read(&mut app);
    assert!(text.contains("ULTAR-PRUEF"), "{text}");
    for no in ["nvme", "usb0", "Festplatte"] {
        assert!(!text.contains(no), "{no}: {text}");
    }
    assert_eq!((chosen(&app), can_go(&app)), (Some(0), true));
    shot(&mut app, "de-setup-seven");
    make(&mut app);
    assert_eq!(w.store("data").read().drive, "ULTAR-PRUEF");
    let drives = w.0.join("areas/removable");
    let there = |n: &&&str| drives.join(n).join("Ultar-Backup").exists();
    let with: Vec<_> = names.iter().filter(there).collect();
    assert_eq!(with, [&"usb0-6000640"]);
    // a drive without a label is called what it is and how big it is
    outside.drives_are(VolumesState {
        mounted: vec![drive(names[6], DriveKind::Usb, "")],
        ..VolumesState::default()
    });
    click(&mut app, Target::Other);
    until(&mut app, "its size", |app| {
        read(app).contains("USB-Speicher 2,0")
    });
    // and one the drive service has not told of is not called by its folder either
    outside.drives_are(VolumesState::default());
    until(&mut app, "no size any more", |app| {
        let text = read(app);
        text.contains("USB-Speicher") && !text.contains("2,0")
    });
    assert!(!read(&mut app).contains("usb0"));
}

/// More than any drive holds, without writing it: the file is a hole.
const HUGE: u64 = 8 << 40;

#[test]
fn a_drive_too_small_for_the_chosen_areas_cannot_be_chosen_until_one_is_left_out() {
    let w = device("small", &["STICK"]);
    let videos = w.0.join("areas/media-videos");
    std::fs::create_dir(&videos).unwrap();
    let film = std::fs::File::create(videos.join("Film.mkv")).unwrap();
    film.set_len(HUGE).unwrap();
    for (lang, small, name) in [
        (Lang::De, "Zu klein:", "de"),
        (Lang::En, "Too small:", "en"),
        (Lang::Ar, "صغير جدًا:", "ar"),
    ] {
        let mut app = w.open("data", lang, PHONE);
        click(&mut app, Target::SetUp);
        until(&mut app, "too small", |app| read(app).contains(small));
        assert_eq!((chosen(&app), can_go(&app)), (None, false));
        shot(&mut app, &format!("{name}-setup-small"));
    }
    let mut app = w.open("data", Lang::De, WIDE);
    click(&mut app, Target::SetUp);
    until(&mut app, "too small", |app| read(app).contains("Zu klein:"));
    assert!(read(&mut app).contains("Kein Laufwerk ist groß genug"));
    shot(&mut app, "de-setup-small-wide");
    // it is chosen again as soon as it is large enough
    let videos = Target::Area("media-videos");
    tell(&mut app, videos, ActionKind::Toggled(false));
    assert_eq!((chosen(&app), can_go(&app)), (Some(0), true));
    assert!(!read(&mut app).contains("Zu klein"));
    // without any area there is nothing to back up
    for area in ["documents", "media-pictures", "home"] {
        tell(&mut app, Target::Area(area), ActionKind::Toggled(false));
    }
    assert!(!can_go(&app) && read(&mut app).contains("was gesichert werden soll"));
    tell(
        &mut app,
        Target::Area("documents"),
        ActionKind::Toggled(true),
    );
    make(&mut app);
    assert_eq!(w.store("data").read().last.unwrap().files, 1);
}

/// What was chosen stays chosen, by the person or by the page: another drive that is put in does
/// not take its place, nor one that is there when it is pulled out.
#[test]
fn the_chosen_drive_stays_chosen_while_others_come_and_go() {
    let w = device("stays", &["M"]);
    let outside = w.outside("data");
    let mut app = w.open_with("data", Lang::De, WIDE, outside.clone());
    click(&mut app, Target::SetUp);
    write(&mut app, Target::Words, WORDS);
    write(&mut app, Target::Again, WORDS);
    let drives = w.0.join("areas/removable");
    // (as much room as the first, and before it in the list)
    std::fs::create_dir(drives.join("A")).unwrap();
    outside.drives_are(w.told());
    let place = |app: &BackupApp| chosen(app);
    until(&mut app, "the new one", |app| place(app) == Some(1));
    std::fs::rename(drives.join("M"), w.0.join("weg")).unwrap();
    outside.drives_are(w.told());
    until(&mut app, "nothing chosen", |app| place(app).is_none());
    assert!(!can_go(&app) && read(&mut app).contains("Wähle oben ein Laufwerk aus."));
    std::fs::rename(w.0.join("weg"), drives.join("M")).unwrap();
    outside.drives_are(w.told());
    until(&mut app, "it is back", |app| place(app) == Some(1));
    tell(&mut app, Target::Place, ActionKind::Selected(0));
    assert_eq!((place(&app), can_go(&app)), (Some(0), true));
    click(&mut app, Target::Go);
    assert!(wait(&mut app));
    assert_eq!((app.page(), said(&app)), (Page::Home, Some("backup.done")));
    assert!(drives.join("A/Ultar-Backup").exists());
    assert!(!drives.join("M/Ultar-Backup").exists());
}

/// A disk that stays in the computer can take the backup, but only when the person says so.
#[test]
fn a_built_in_disk_is_offered_and_not_chosen() {
    let w = device("fixed", &["daten"]);
    let outside = w.outside("data");
    outside.drives_are(VolumesState {
        mounted: vec![Mounted {
            read_only: false,
            ..drive("daten", DriveKind::Disk, "")
        }],
        ..VolumesState::default()
    });
    let mut app = w.open_with("data", Lang::De, WIDE, outside);
    click(&mut app, Target::SetUp);
    assert_eq!((chosen(&app), can_go(&app)), (None, false));
    assert!(read(&mut app).contains("Wähle oben ein Laufwerk aus."));
    shot(&mut app, "de-setup-fixed");
    tell(&mut app, Target::Place, ActionKind::Selected(0));
    make(&mut app);
}
