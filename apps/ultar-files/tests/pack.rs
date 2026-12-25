//! "Pack…" (OFFEN-PLAN 9.8b): every kind of archive with and without a password, whole and in
//! parts, packed and unpacked again on a real temporary file system; what ends badly leaves
//! nothing; the question in the window.
mod common;

use common::*;
use std::io::{Read, Seek, SeekFrom, Write};
use ultar_files::action::{Command, Target};
use ultar_files::fs::archive::{extract_with, format_of, pack, How, PackFormat};
use ultar_files::fs::archive_more::{list, locked};
use ultar_files::fs::copy::{Cancel, Job, Progress, Report};
use ultar_files::fs::{AreaId, Fs, FsError};
use ultar_files::model::Dialog;
use ultar_files::packing::{Field, PARTS};
use ultar_files::Mode;
use ultar_i18n::Lang;
use ultar_ui::event::{ActionKind, Key, Modifiers};
use ultar_ui::snapshot::{render, write_atomic, Image};
use ultar_ui::Size;

const WORD: &str = "Grüße 7 مرحبا";

fn run(root: &Root, f: impl FnOnce(&mut Job<'_>, &Fs) -> Report) -> Report {
    let fs = root.fs();
    let mut sink = |_: Progress| {};
    let mut job = Job::new(&fs, Cancel::default(), &mut sink);
    f(&mut job, &fs)
}

/// Bytes that do not pack to nothing.
fn noise(len: usize) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.extend(x.to_le_bytes());
    }
    out.truncate(len);
    out
}

/// A folder with everything that can go wrong in a name or a size.
fn filled() -> Root {
    let root = Root::new();
    root.write("documents/Reise/عقود/a.txt", b"alpha");
    root.write("documents/Reise/Bild.raw", &noise(700_000));
    root.write("documents/Reise/leer.txt", b"");
    root.write("documents/c.txt", &b"gamma\n".repeat(40_000));
    std::fs::create_dir_all(root.path("documents/Reise/empty")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", root.path("documents/Reise/link")).unwrap();
    root
}

fn packed(root: &Root, name: &str, how: &How) -> Report {
    let docs = loc(AreaId::Documents, &[]);
    let sources = ["Reise", "c.txt"].map(|n| loc(AreaId::Documents, &[n]));
    run(root, |job, fs| pack(job, fs, &sources, (&docs, name), how))
}

/// Names in the folder "documents" but the ones packed.
fn made(root: &Root) -> Vec<String> {
    let all = std::fs::read_dir(root.path("documents")).unwrap();
    let names = all.map(|e| e.unwrap().file_name().to_string_lossy().into_owned());
    let mut names: Vec<String> = names.filter(|n| n != "Reise" && n != "c.txt").collect();
    names.sort();
    names
}

fn same(root: &Root, name: &str, below: &str) {
    let read = |rel: &str| std::fs::read(root.path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    for file in [
        "Reise/عقود/a.txt",
        "Reise/Bild.raw",
        "Reise/leer.txt",
        "c.txt",
    ] {
        let (from, back) = (
            format!("documents/{file}"),
            format!("documents/{below}/{file}"),
        );
        assert!(read(&from) == read(&back), "{name}: {file}");
    }
    let folder = root.path(&format!("documents/{below}/Reise"));
    assert!(folder.join("empty").is_dir() && !exists(&folder.join("link")));
}

#[test]
fn what_is_packed_comes_out_again_with_every_choice() {
    let out = std::env::var_os("ULTAR_PACK_OUT").map(std::path::PathBuf::from);
    let out = out.as_deref();
    for format in PackFormat::ALL {
        for word in [None, Some(WORD)] {
            for part in [None, Some(300_000)] {
                if word.is_none() || format.locks() {
                    there_and_back(format, word, part, out);
                }
            }
        }
    }
}

/// Packs the folder and unpacks it again; `out`: a copy of the archive goes there, for another
/// program to read.
fn there_and_back(
    format: PackFormat,
    word: Option<&str>,
    part: Option<u64>,
    out: Option<&std::path::Path>,
) {
    let root = filled();
    let how = How {
        format,
        password: word.map(str::to_owned),
        part,
    };
    let name = format!("Alles{}", format.ending());
    let report = packed(&root, &name, &how);
    let done = report.failed.is_empty() && !report.done.is_empty();
    assert!(done, "{how:?} {report:?}");
    // one file, or parts of exactly the size asked for, and nothing half made
    let names = made(&root);
    let file = |n: &String| root.path(&format!("documents/{n}"));
    let size = |n: &String| file(n).metadata().unwrap().len();
    if let Some(part) = part {
        let sizes: Vec<u64> = names.iter().map(size).collect();
        let (last, whole) = sizes.split_last().unwrap();
        assert!(whole.len() >= 2 && *last <= part, "{sizes:?}");
        assert!(whole.iter().all(|s| *s == part), "{sizes:?}");
        assert_eq!(names[0], format!("{name}.001"));
    } else {
        assert_eq!(names, [name], "{how:?}");
    }
    if let Some(out) = out {
        let to = out.join(format!("{}-{}", word.is_some(), part.is_some()));
        std::fs::create_dir_all(&to).unwrap();
        for n in &names {
            std::fs::copy(file(n), to.join(n)).unwrap();
        }
    }
    let archive = loc(AreaId::Documents, &[&names[0]]);
    assert!(format_of(&names[0]).is_some_and(|(_, stem)| stem == "Alles"));
    assert_eq!(locked(&root.fs(), &archive), word.is_some(), "{how:?}");
    let report = run(&root, |job, fs| extract_with(job, fs, &archive, word));
    assert!(report.failed.is_empty(), "{how:?} {report:?}");
    same(&root, &format!("{how:?}"), "Alles");
}

/// How each file of a zip is held: by its name whether it is there as it was.
fn stored(zip: &std::path::Path) -> Vec<(String, bool)> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
    let held = (0..zip.len()).map(|i| {
        let file = zip.by_index_raw(i).unwrap();
        let name = file.name().unwrap().into_owned();
        (name, file.compression() == zip::CompressionMethod::Stored)
    });
    held.collect()
}

/// Films, photos and archives go in as they are: trying to pack them took 7z half an hour for
/// 3 GB and saved nothing. A disk image that only begins like one is packed.
#[test]
fn what_is_packed_already_goes_in_as_it_is() {
    let film = noise(3_000_000);
    let mut disk = noise(1_000_000);
    disk.resize(4_000_000, 0);
    for (format, word) in [
        (PackFormat::Zip, None),
        (PackFormat::Zip, Some(WORD)),
        (PackFormat::SevenZ, None),
        (PackFormat::SevenZ, Some(WORD)),
        (PackFormat::TarZst, None),
    ] {
        let root = filled();
        root.write("documents/Reise/film.raw", &film);
        root.write("documents/Reise/disk.img", &disk);
        let how = How {
            format,
            password: word.map(str::to_owned),
            part: None,
        };
        let name = format!("dicht{}", format.ending());
        let from = std::time::Instant::now();
        let report = packed(&root, &name, &how);
        assert_eq!(report.done.len(), 1, "{how:?} {report:?}");
        println!("{how:?}: {:?}", from.elapsed());
        let made = root.path(&format!("documents/{name}"));
        let bytes = std::fs::read(&made).unwrap();
        let has = |what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
        // the film as it was, unless it is locked; the image shrank to its first part
        assert_eq!(has(&film[1_500_000..1_500_064]), word.is_none(), "{how:?}");
        assert!(
            (4_700_000..5_200_000).contains(&bytes.len()),
            "{how:?}: {}",
            bytes.len()
        );
        if format == PackFormat::Zip {
            let mut held = stored(&made);
            held.retain(|(_, as_it_was)| *as_it_was);
            held.retain(|(name, _)| !name.ends_with('/'));
            assert_eq!(held, [("Reise/film.raw".to_owned(), true)], "{how:?}");
        }
        if let Some(out) = std::env::var_os("ULTAR_PACK_OUT") {
            let to = format!("dicht-{}{}", word.is_some(), format.ending());
            std::fs::copy(&made, std::path::Path::new(&out).join(to)).unwrap();
        }
        let archive = loc(AreaId::Documents, &[&name]);
        let report = run(&root, |job, fs| extract_with(job, fs, &archive, word));
        assert!(report.failed.is_empty(), "{how:?} {report:?}");
        same(&root, &format!("{how:?}"), "dicht");
        for (file, whole) in [("film.raw", &film), ("disk.img", &disk)] {
            let back = root.path(&format!("documents/dicht/Reise/{file}"));
            assert!(std::fs::read(back).unwrap() == *whole, "{how:?}: {file}");
        }
    }
}

/// The key of a locked 7z takes as much work as 7-Zip's own (2^19 rounds; the crate alone: 2^8),
/// and no two files are locked from the same start.
#[test]
fn a_locked_7z_is_as_hard_to_guess_as_one_of_7_zip() {
    let root = filled();
    let how = How {
        format: PackFormat::SevenZ,
        password: Some(WORD.into()),
        part: None,
    };
    assert_eq!(packed(&root, "fest.7z", &how).done.len(), 1);
    let file = std::fs::File::open(root.path("documents/fest.7z")).unwrap();
    let mut file = std::io::BufReader::new(file);
    let archive = sevenz_rust2::Archive::read(&mut file, &WORD.into()).unwrap();
    let coders = archive.blocks.iter().flat_map(|b| &b.coders);
    let aes = sevenz_rust2::EncoderMethod::ID_AES256_SHA256;
    let locks: Vec<&[u8]> = coders
        .filter(|c| c.encoder_method_id() == aes)
        .map(|c| c.properties())
        .collect();
    assert_eq!(locks.len(), 3, "a.txt, Bild.raw and c.txt");
    let mut starts: Vec<&[u8]> = locks.iter().map(|p| &p[18..34]).collect();
    starts.sort_unstable();
    starts.dedup();
    assert_eq!(starts.len(), locks.len(), "each its own start");
    for lock in locks {
        assert_eq!(lock[0] & 63, 19, "2^19 rounds");
    }
}

#[test]
fn small_files_come_out_again_too() {
    let out = std::env::var_os("ULTAR_PACK_OUT").map(std::path::PathBuf::from);
    for format in PackFormat::ALL {
        for word in [None, Some("Ultar 9.8b")] {
            if word.is_some() && !format.locks() {
                continue;
            }
            let root = Root::new();
            root.write("documents/Brief/عقد.txt", b"Guten Tag\n");
            let how = How {
                format,
                password: word.map(str::to_owned),
                part: None,
            };
            let docs = loc(AreaId::Documents, &[]);
            let sources = [loc(AreaId::Documents, &["Brief"])];
            let name = format!("klein-{}{}", word.is_some(), format.ending());
            let report = run(&root, |job, fs| {
                pack(job, fs, &sources, (&docs, &name), &how)
            });
            assert_eq!(report.done.len(), 1, "{how:?} {report:?}");
            let archive = loc(AreaId::Documents, &[&name]);
            let report = run(&root, |job, fs| extract_with(job, fs, &archive, word));
            assert!(report.failed.is_empty(), "{how:?} {report:?}");
            let back = format!("documents/klein-{}/Brief/عقد.txt", word.is_some());
            assert_eq!(std::fs::read(root.path(&back)).unwrap(), b"Guten Tag\n");
            if let Some(out) = &out {
                let from = root.path(&format!("documents/{name}"));
                std::fs::copy(from, out.join(&name)).unwrap();
            }
        }
    }
}

#[test]
fn a_password_locks_the_content_and_in_7z_the_names_too() {
    for (format, hides) in [(PackFormat::Zip, false), (PackFormat::SevenZ, true)] {
        let root = filled();
        let how = How {
            format,
            password: Some(WORD.into()),
            part: None,
        };
        let name = format!("zu{}", format.ending());
        assert_eq!(packed(&root, &name, &how).done.len(), 1);
        let bytes = std::fs::read(root.path(&format!("documents/{name}"))).unwrap();
        let has = |what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
        let wide = "Bild.raw".encode_utf16().flat_map(u16::to_le_bytes);
        let wide: Vec<u8> = wide.collect();
        assert_eq!(has(b"Bild.raw") || has(&wide), !hides, "{name}");
        assert!(
            !has(&noise(700_000)[1000..1064]),
            "{name}: the content is in it as it was"
        );
        let archive = loc(AreaId::Documents, &[&name]);
        let fs = root.fs();
        let shown = list(&fs, &archive).map(|l| l.entries.len());
        assert_eq!(shown.is_ok_and(|n| n > 0), !hides, "{name}");
        // the wrong word, and none: nothing comes out
        for wrong in [Some("falsch"), None] {
            let report = run(&root, |job, fs| extract_with(job, fs, &archive, wrong));
            assert!(!report.failed.is_empty(), "{name} {wrong:?}: {report:?}");
            assert!(
                !exists(&root.path("documents/zu/c.txt")),
                "{name} {wrong:?}"
            );
        }
    }
}

#[test]
fn a_kind_without_passwords_never_makes_an_open_archive_instead() {
    let root = filled();
    let how = How {
        format: PackFormat::TarZst,
        password: Some(WORD.into()),
        part: None,
    };
    let report = packed(&root, "offen.tar.zst", &how);
    assert!(
        report.done.is_empty() && report.failed.len() == 1,
        "{report:?}"
    );
    assert_eq!(made(&root), Vec::<String>::new());
}

#[test]
fn a_cancel_or_a_file_that_shrinks_leaves_nothing() {
    for format in PackFormat::ALL {
        for shrink in [false, true] {
            let root = filled();
            root.write("documents/Reise/gross.bin", &noise(6_000_000));
            let (fs, cancel) = (root.fs(), Cancel::default());
            let big = root.path("documents/Reise/gross.bin");
            let stop = cancel.clone();
            let mut sink = |p: Progress| {
                if p.done_bytes > 1_500_000 && shrink {
                    let file = std::fs::OpenOptions::new().write(true).open(&big);
                    file.unwrap().set_len(100).unwrap();
                } else if p.done_bytes > 1_500_000 {
                    stop.cancel();
                }
            };
            let mut job = Job::new(&fs, cancel, &mut sink);
            let docs = loc(AreaId::Documents, &[]);
            let sources = [loc(AreaId::Documents, &["Reise"])];
            let how = How {
                format,
                password: None,
                part: Some(1_000_000),
            };
            let name = format!("Reise{}", format.ending());
            let report = pack(&mut job, &fs, &sources, (&docs, &name), &how);
            assert!(report.done.is_empty(), "{how:?} {shrink}: {report:?}");
            assert_eq!(report.cancelled, !shrink, "{how:?}");
            assert_eq!(report.failed.len(), usize::from(shrink), "{how:?}");
            assert_eq!(made(&root), Vec::<String>::new(), "{how:?} {shrink}");
        }
    }
}

#[test]
fn a_taken_name_gets_its_number_before_the_ending() {
    let root = filled();
    let whole = How {
        format: PackFormat::TarZst,
        ..How::default()
    };
    let parts = How {
        part: Some(400_000),
        ..whole.clone()
    };
    for how in [&parts, &whole, &parts] {
        assert!(packed(&root, "Alles.tar.zst", how).failed.is_empty());
    }
    let names = made(&root);
    assert!(names.contains(&"Alles.tar.zst.001".to_owned()), "{names:?}");
    assert!(names.contains(&"Alles 2.tar.zst".to_owned()), "{names:?}");
    assert!(
        names.contains(&"Alles 3.tar.zst.001".to_owned()),
        "{names:?}"
    );
}

#[test]
fn a_missing_or_torn_part_is_a_damaged_archive_and_not_a_short_one() {
    for format in PackFormat::ALL {
        let root = filled();
        let how = How {
            format,
            password: None,
            part: Some(200_000),
        };
        let name = format!("Alles{}", format.ending());
        assert!(packed(&root, &name, &how).failed.is_empty());
        std::fs::remove_file(root.path(&format!("documents/{name}.003"))).unwrap();
        let first = loc(AreaId::Documents, &[&format!("{name}.001")]);
        let report = run(&root, |job, fs| extract_with(job, fs, &first, None));
        let why = report.failed.first().map(|(_, e)| *e);
        assert!(
            matches!(why, Some(FsError::BadRecord | FsError::Io)),
            "{name} {report:?}"
        );
    }
}

#[test]
fn a_zip_says_when_a_file_was_changed_and_its_folders_can_be_opened() {
    let root = filled();
    let changed = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_002);
    let file = root.path("documents/Reise/Bild.raw");
    let file = std::fs::File::options().write(true).open(file).unwrap();
    file.set_modified(changed).unwrap();
    let report = packed(&root, "Alles.zip", &How::default());
    assert!(report.failed.is_empty(), "{report:?}");
    let archive = std::fs::File::open(root.path("documents/Alles.zip")).unwrap();
    let mut zip = zip::ZipArchive::new(archive).unwrap();
    let folder = zip.by_name("Reise/").unwrap().unix_mode().unwrap();
    assert_eq!(folder & 0o777, 0o755, "{folder:o}");
    let entry = zip.by_name("Reise/Bild.raw").unwrap();
    assert_eq!(entry.unix_mode().unwrap() & 0o777, 0o644);
    let at = entry.last_modified().unwrap();
    let at = (
        at.year(),
        at.month(),
        at.day(),
        at.hour(),
        at.minute(),
        at.second(),
    );
    // 1_790_000_002 s: 21.9.2026, 14:13:22 UTC (no zone was handed over)
    assert_eq!(at, (2026, 9, 21, 14, 13, 22));
}

/// How much memory and time a large folder takes; `cargo test --release --test pack -- --ignored
/// --nocapture`. The cell of Files has 384 MB (`ultar-app.toml`), the window needs some of it.
/// `ULTAR_PACK_FILMS`: how many films of 120 MB lie in the folder (1).
#[test]
#[ignore = "a measurement: some minutes in a debug build"]
fn what_a_large_folder_costs() {
    let high = || {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
        let kilobytes = line.split_whitespace().nth(1).unwrap();
        kilobytes.parse::<u64>().unwrap() / 1024
    };
    let root = Root::new();
    let films = std::env::var("ULTAR_PACK_FILMS").ok();
    for n in 1..=films.and_then(|n| n.parse().ok()).unwrap_or(1) {
        let film = format!("documents/Reise/film-{n}.raw");
        root.write(&film, &noise(120_000_000));
    }
    let text = "Bericht über die Reise, Seite 1\n".repeat(2_000_000);
    root.write("documents/Reise/text.txt", text.as_bytes());
    drop(text);
    root.write("documents/c.txt", b"c");
    for format in [PackFormat::Zip, PackFormat::TarZst, PackFormat::SevenZ] {
        std::fs::write("/proc/self/clear_refs", "5").unwrap();
        let (before, from) = (high(), std::time::Instant::now());
        let how = How {
            format,
            password: format.locks().then(|| WORD.to_owned()),
            part: Some(50_000_000),
        };
        let report = packed(&root, &format!("Alles{}", format.ending()), &how);
        assert!(report.failed.is_empty(), "{report:?}");
        let (most, time) = (high(), from.elapsed().as_secs_f32());
        println!("{format:?}: {before} -> {most} MiB, {time:.1} s");
        assert!(
            most - before < 160,
            "{format:?} takes {} MiB",
            most - before
        );
    }
}

fn question(app: &ultar_files::App) -> &ultar_files::packing::Packing {
    match &app.state.dialog {
        Some(Dialog::Pack(p)) => p,
        other => panic!("no question: {other:?}"),
    }
}

/// A window on the filled folder with "Pack…" chosen for `items`.
fn asked(root: &Root, lang: Lang, size: Size, items: &[&str]) -> ultar_files::App {
    let (mut app, _) = app(root, Mode::Window, lang, Some("files://documents/"));
    app.ui.set_size(size).unwrap();
    app.state.selected = items.iter().map(|n| (*n).to_owned()).collect();
    app.rebuild().unwrap();
    app.ui.layout();
    let list = app.built().items.unwrap();
    act(&mut app, list, ActionKind::MenuChosen(Command::Pack.id()));
    assert!(matches!(app.state.dialog, Some(Dialog::Pack(_))));
    app
}

fn write(app: &mut ultar_files::App, field: Field, text: &str) {
    let node = node(app, &Target::Pack(field));
    app.ui.focus(node).unwrap();
    app.ui.set_text(node, text).unwrap();
    act(app, node, ActionKind::TextChanged);
}

fn wait(app: &mut ultar_files::App) {
    for _ in 0..600 {
        app.poll().unwrap();
        if app.state.job.is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the job does not end");
}

#[test]
fn the_question_makes_the_archive_it_says() {
    let root = filled();
    let wide = Size::new(1280.0, 800.0);
    let mut app = asked(&root, Lang::De, wide, &["Reise", "c.txt"]);
    assert_eq!(question(&app).name, "documents");
    write(&mut app, Field::Name, "Urlaub 2026");
    // another kind keeps what was typed, and the focus stays on the choice
    let kind = node(&app, &Target::Pack(Field::Format));
    app.ui.focus(kind).unwrap();
    act(&mut app, kind, ActionKind::Selected(1));
    let again = node(&app, &Target::Pack(Field::Name));
    assert_eq!(app.ui.text(again).unwrap(), "Urlaub 2026");
    assert_eq!(
        app.ui.focused(),
        Some(node(&app, &Target::Pack(Field::Format)))
    );
    // the passwords differ: said at the second field, nothing starts
    write(&mut app, Field::Password, WORD);
    let ok = node(&app, &Target::DialogOk);
    click(&mut app, ok);
    let repeat = node(&app, &Target::Pack(Field::Repeat));
    assert!(app.ui.error(repeat).is_some() && app.state.job.is_none());
    assert_eq!(app.ui.focused(), Some(repeat));
    write(&mut app, Field::Repeat, WORD);
    key(&mut app, Key::Enter, Modifiers::default());
    assert!(app.state.dialog.is_none(), "{:?}", app.state.dialog);
    wait(&mut app);
    assert_eq!(made(&root), ["Urlaub 2026.7z"]);
    assert_eq!(app.state.selected, ["Urlaub 2026.7z"]);
    let archive = loc(AreaId::Documents, &["Urlaub 2026.7z"]);
    let report = run(&root, |job, fs| extract_with(job, fs, &archive, Some(WORD)));
    assert!(report.failed.is_empty(), "{report:?}");
    same(&root, "window", "Urlaub 2026");
}

#[test]
fn the_question_fits_and_a_kind_without_passwords_has_no_field_for_one() {
    let root = filled();
    let shots = std::env::var_os("ULTAR_FILES_SHOTS").map(std::path::PathBuf::from);
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        for (screen, size) in [
            ("", Size::new(1280.0, 860.0)),
            ("-handy", Size::new(390.0, 844.0)),
            ("-niedrig", Size::new(832.0, 456.0)),
        ] {
            let mut app = asked(&root, lang, size, &["Reise"]);
            for format in 0..PackFormat::ALL.len() {
                let kind = node(&app, &Target::Pack(Field::Format));
                act(&mut app, kind, ActionKind::Selected(format));
                let part = node(&app, &Target::Pack(Field::Part));
                act(&mut app, part, ActionKind::Selected(format));
                let has = app.built().node(&Target::Pack(Field::Password)).is_some();
                assert_eq!(has, PackFormat::ALL[format].locks());
                fits(&app, &format!("{lang:?}{screen} {format}"));
                if let (Some(to), 1) = (&shots, format) {
                    let name = format!("FilesPack-{}{screen}.png", lang.code());
                    shot(&mut app, &to.join(name));
                }
            }
        }
    }
}

/// The buttons are inside the window below the choices; those are all in view, or scroll when the
/// window is low.
fn fits(app: &ultar_files::App, what: &str) {
    let rect = |t: Target| app.ui.rect(node(app, &t)).unwrap();
    let ok = rect(Target::DialogOk);
    let size = app.ui.size();
    let inside = ok.x >= 0.0 && ok.x + ok.w <= size.w && ok.y + ok.h <= size.h;
    assert!(inside, "{what}: {ok:?}");
    let sheet = app.ui.rect(app.built().sheet.unwrap()).unwrap();
    assert!(
        sheet.y >= 0.0 && sheet.y + sheet.h <= ok.y,
        "{what}: {sheet:?} {ok:?}"
    );
    let part = rect(Target::Pack(Field::Part));
    let whole = part.y + part.h <= sheet.y + sheet.h;
    assert_eq!(whole, size.h > 500.0, "{what}: {part:?} in {sheet:?}");
}

/// Writes the picture of the window.
fn shot(app: &mut ultar_files::App, to: &std::path::Path) {
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    let picture = Image::from_canvas(&render(&mut app.ui).unwrap());
    write_atomic(to, &picture.encode_png().unwrap()).unwrap();
}

#[test]
fn a_part_can_be_asked_for_and_the_first_one_opens_all() {
    let root = filled();
    let mut app = asked(&root, Lang::En, Size::new(1280.0, 800.0), &["c.txt"]);
    let part = node(&app, &Target::Pack(Field::Part));
    act(&mut app, part, ActionKind::Selected(1));
    assert_eq!(PARTS[question(&app).part], Some(100 << 20));
    let ok = node(&app, &Target::DialogOk);
    click(&mut app, ok);
    wait(&mut app);
    // (what fits into one part is one plain file)
    assert_eq!(made(&root), ["c.txt.zip"]);
}

#[test]
fn a_joined_set_is_the_archive_itself() {
    let root = filled();
    let how = How {
        format: PackFormat::SevenZ,
        password: None,
        part: Some(250_000),
    };
    assert!(packed(&root, "Teile.7z", &how).failed.is_empty());
    let names = made(&root);
    let mut whole = std::fs::File::create(root.path("documents/Ganz.7z")).unwrap();
    for name in &names {
        let mut part = std::fs::File::open(root.path(&format!("documents/{name}"))).unwrap();
        part.seek(SeekFrom::Start(0)).unwrap();
        let mut bytes = Vec::new();
        part.read_to_end(&mut bytes).unwrap();
        whole.write_all(&bytes).unwrap();
    }
    drop(whole);
    let archive = loc(AreaId::Documents, &["Ganz.7z"]);
    let report = run(&root, |job, fs| extract_with(job, fs, &archive, None));
    assert!(report.failed.is_empty(), "{report:?}");
    same(&root, "joined", "Ganz");
}
