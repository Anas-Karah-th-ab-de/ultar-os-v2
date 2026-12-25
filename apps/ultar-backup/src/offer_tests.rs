//! The drives that are offered: the seven of the test device as it had them, and what is chosen.

use super::*;
use ultar_bus::messages::volumes::{DriveKind, Mounted, VolumesState};
use ultar_i18n::Lang;

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

fn stick(name: &str, free: u64) -> Stick {
    Stick {
        root: PathBuf::from("/areas/removable").join(name),
        free,
    }
}

/// A partition as the drive service tells it: built in and only to be read, or on USB.
fn told(name: &str, kind: DriveKind, size_bytes: u64) -> Mounted {
    Mounted {
        id: format!("kern:{name}"),
        name: name.into(),
        uri: format!("file:///media/{name}"),
        internal: kind == DriveKind::Disk,
        read_only: kind == DriveKind::Disk,
        kind,
        size_bytes,
        ..Mounted::default()
    }
}

/// The device of 25.12.2026: Ubuntu on the built-in disk, an Ultar medium with a partition for files
/// put in. The kernel did not say of any place that it can only be read.
fn device() -> (Vec<Stick>, Known) {
    use DriveKind::{Disk, Usb};
    let sticks = vec![
        stick("nvme0n1-2048", GB),
        stick("nvme0n1-2203648", 1_600 * MB),
        stick("nvme0n1-6397952", 174 * GB),
        stick("nvme0n1-635543552", 293 * GB),
        stick("usb0-2048", 9 * MB),
        stick("usb0-34816", 56 * MB),
        stick("usb0-6000640", 52 * GB),
    ];
    let mut large = told("usb0-6000640", Usb, 59 * GB);
    large.label = "ULTAR-PRUEF".into();
    let state = VolumesState {
        mounted: vec![
            told("nvme0n1-2203648", Disk, 2 * GB),
            told("nvme0n1-6397952", Disk, 300 * GB),
            told("nvme0n1-635543552", Disk, 628 * GB),
            large,
        ],
        boot: vec![
            told("nvme0n1-2048", Disk, GB),
            told("usb0-2048", Usb, 16 * MB),
            told("usb0-34816", Usb, 64 * MB),
        ],
        ..VolumesState::default()
    };
    (sticks, known(state))
}

fn known(state: VolumesState) -> Known {
    let mut known = Known::default();
    known.drives_are(state);
    known
}

fn names(offers: &[Offer]) -> Vec<String> {
    let name = |o: &Offer| o.root.file_name().unwrap().to_string_lossy().into_owned();
    offers.iter().map(name).collect()
}

#[test]
fn of_the_seven_drives_of_the_device_only_the_stick_is_offered() {
    let (sticks, known) = device();
    let offers = offers(&sticks, &known);
    assert_eq!(names(&offers), ["usb0-6000640"]);
    assert_eq!(first(&offers), offers.first());
    // and no drive is called what the kernel calls it, wherever it is named
    let tr = crate::i18n::translator(Lang::De);
    let called: Vec<String> = sticks
        .iter()
        .map(|s| known.called(&s.root, &tr))
        .collect();
    assert_eq!(called[6], "ULTAR-PRUEF");
    assert_eq!(called[1], "Festplatte 2,0 GB");
    for name in called {
        assert!(!name.contains("nvme") && !name.contains("usb0"), "{name}");
    }
}

#[test]
fn what_can_be_pulled_out_comes_first_and_the_one_with_the_most_room_is_chosen() {
    let disk = |name: &str| Mounted {
        read_only: false,
        ..told(name, DriveKind::Disk, 500 * GB)
    };
    let state = VolumesState {
        mounted: vec![
            disk("daten"),
            told("klein", DriveKind::Usb, 32 * GB),
            told("gross", DriveKind::Usb, 64 * GB),
            told("karte", DriveKind::Card, 8 * GB),
            told("voll", DriveKind::Usb, 64 * GB),
            // the drive the system itself runs from is no other place for the files
            Mounted {
                internal: true,
                ..told("system", DriveKind::Usb, 128 * GB)
            },
        ],
        ..VolumesState::default()
    };
    let sticks = [
        stick("daten", 400 * GB),
        stick("gross", 50 * GB),
        stick("karte", 7 * GB),
        stick("klein", 20 * GB),
        stick("system", 90 * GB),
        stick("voll", ROOM - 1),
        stick("fremd", 900 * GB),
    ];
    let known = known(state);
    let all = offers(&sticks, &known);
    assert_eq!(names(&all), ["gross", "klein", "karte", "daten", "system"]);
    assert_eq!(first(&all).map(|o| o.free), Some(50 * GB));
    // without a drive that can be pulled out nothing is chosen
    let fixed = [sticks[0].clone(), sticks[4].clone()];
    let all = offers(&fixed, &known);
    assert_eq!((all.len(), first(&all)), (2, None));
    // before the drive service has told anything there is nothing to offer
    assert_eq!(offers(&sticks, &Known::default()), []);
}

#[test]
fn the_areas_are_weighed_without_what_links_point_to() {
    let dir = std::env::temp_dir().join(format!("ultar-backup-weights-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for folder in ["documents/2026/12", "home"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    std::fs::write(dir.join("documents/a"), [0; 100]).unwrap();
    std::fs::write(dir.join("documents/2026/12/b"), [0; 20]).unwrap();
    std::fs::write(dir.join("home/c"), [0; 3]).unwrap();
    std::os::unix::fs::symlink(dir.join("documents"), dir.join("home/link")).unwrap();
    let mut weights = Weights::count(&Places::new(&dir));
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let all = || ["documents", "home"].into_iter();
    while weights.of(all()).is_none() {
        assert!(std::time::Instant::now() < end, "never counted");
        weights.poll();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(weights.of(all()), Some(123));
    assert_eq!(weights.of(["home"].into_iter()), Some(3));
    assert_eq!(weights.of(["downloads"].into_iter()), None);
    weights.end();
    assert_eq!(weights.of(all()), None);
    std::fs::remove_dir_all(dir).unwrap();
}
