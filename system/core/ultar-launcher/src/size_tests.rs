//! The walk of an app's folders: what counts, what does not, where it gives up.

use super::*;
use std::os::unix::fs::symlink;

const WIDE: Limits = Limits {
    entries: 1000,
    time: Duration::from_secs(30),
};

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ulaunch-size-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A program of 10 + 5 bytes and data of 7 bytes below `dir`.
fn app(dir: &Path) -> Roots {
    let (program, data) = (dir.join("programs/a"), dir.join("data/a"));
    std::fs::create_dir_all(program.join("bin")).unwrap();
    std::fs::create_dir_all(data.join("deep/er")).unwrap();
    std::fs::write(program.join("bin/app"), [0; 10]).unwrap();
    std::fs::write(program.join("version"), "1.0.0").unwrap();
    std::fs::write(data.join("deep/er/notes"), [0; 7]).unwrap();
    Roots {
        program,
        data: vec![data, dir.join("published/a")],
    }
}

#[test]
fn program_and_data_are_summed_and_a_missing_data_folder_counts_nothing() {
    let dir = scratch("sum");
    let roots = app(&dir);
    assert_eq!(measure(&roots, WIDE), Some(22));
    // and each for itself: what the person can free is the data
    let parts = |program, data| Some(Taken { program, data });
    assert_eq!(measure_parts(&roots, WIDE), parts(15, 7));
    std::fs::remove_dir_all(&roots.data[0]).unwrap();
    assert_eq!(measure(&roots, WIDE), Some(15));
    assert_eq!(measure_parts(&roots, WIDE), parts(15, 0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn links_are_never_followed() {
    let dir = scratch("links");
    let roots = app(&dir);
    let outside = dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("big"), vec![0; 4096]).unwrap();
    // A link to a folder and one to a file, planted by the app in its data.
    symlink(&outside, roots.data[0].join("folder")).unwrap();
    symlink(outside.join("big"), roots.data[0].join("file")).unwrap();
    symlink("/", roots.data[0].join("deep/root")).unwrap();
    assert_eq!(measure(&roots, WIDE), Some(22));
    // The data folder itself swapped for a link: nothing of it counts.
    std::fs::remove_dir_all(&roots.data[0]).unwrap();
    symlink(&outside, &roots.data[0]).unwrap();
    assert_eq!(measure(&roots, WIDE), Some(15));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_real_program_folder_there_is_no_number() {
    let dir = scratch("program");
    let mut roots = app(&dir);
    let held = roots.program.clone();
    roots.program = dir.join("programs/absent");
    assert_eq!(measure(&roots, WIDE), None);
    symlink(&held, dir.join("programs/link")).unwrap();
    roots.program = dir.join("programs/link");
    assert_eq!(measure(&roots, WIDE), None);
    roots.program = held.join("version");
    assert_eq!(measure(&roots, WIDE), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_bounds_end_the_walk_without_a_number() {
    let dir = scratch("bounds");
    let roots = app(&dir);
    // bin, bin/app, version, deep, deep/er, deep/er/notes
    let entries = |entries| Limits { entries, ..WIDE };
    assert_eq!(measure(&roots, entries(6)), Some(22));
    assert_eq!(measure(&roots, entries(5)), None);
    assert_eq!(measure(&roots, entries(0)), None);
    let no_time = Limits {
        time: Duration::ZERO,
        ..WIDE
    };
    assert_eq!(measure(&roots, no_time), None);
    // deeper than the walk goes
    let mut deep = roots.data[0].clone();
    for _ in 0..=MAX_DEPTH {
        deep.push("d");
    }
    std::fs::create_dir_all(&deep).unwrap();
    assert_eq!(measure(&roots, WIDE), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_size_holds_until_forgotten_and_for_a_running_app_only_a_while() {
    let id = AppId::new("store.tool").unwrap();
    let start = Instant::now();
    let later = start + KEEP + Duration::from_secs(1);
    let mut sizes = Sizes::default();
    assert_eq!(sizes.held(&id, false, start), None);
    let nine = Some(Taken {
        program: 7,
        data: 2,
    });
    sizes.known.insert(id.clone(), (start, nine));
    assert_eq!(sizes.held(&id, false, later), Some(nine));
    assert_eq!(sizes.held(&id, true, start), Some(nine));
    assert_eq!(sizes.held(&id, true, later), None);
    sizes.forget(&id);
    assert_eq!((sizes.held(&id, false, start), sizes.epoch), (None, 1));
    // a walk without a result is tried again after a while
    sizes.known.insert(id.clone(), (start, None));
    assert_eq!(sizes.held(&id, false, start), Some(None));
    assert_eq!(sizes.held(&id, false, later), None);
}
