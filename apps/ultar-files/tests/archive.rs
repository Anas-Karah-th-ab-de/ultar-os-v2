//! Archives on a real temporary file system: unpacking zip, tar and tar.gz into a new folder
//! beside the archive, packing a zip, and hostile archives – entries that point outside,
//! links, devices, duplicates, damaged files – which never write anywhere but below the new
//! folder. The window: opening an archive, the menu commands, undo.
mod common;

use common::*;
use std::io::{Read, Write};
use ultar_files::action::{Command, Target};
use ultar_files::fs::archive::{extract, pack, How};
use ultar_files::fs::copy::{Cancel, Job, Progress, Report};
use ultar_files::fs::{AreaId, FsError, Kind};
use ultar_files::Mode;
use ultar_i18n::Lang;
use ultar_ui::event::ActionKind;

fn run(root: &Root, f: impl FnOnce(&mut Job<'_>, &ultar_files::fs::Fs) -> Report) -> Report {
    let fs = root.fs();
    let mut sink = |_: Progress| {};
    let mut job = Job::new(&fs, Cancel::default(), &mut sink);
    f(&mut job, &fs)
}

fn unpack(root: &Root, name: &str) -> Report {
    run(root, |job, fs| {
        extract(job, fs, &loc(AreaId::Documents, &[name]))
    })
}

fn read(root: &Root, rel: &str) -> String {
    std::fs::read_to_string(root.path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// A zip with good entries and every kind of bad one.
fn hostile_zip() -> Vec<u8> {
    use zip::write::SimpleFileOptions;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let file = |zip: &mut zip::ZipWriter<_>, name: &str, data: &[u8]| {
        zip.start_file(name, o).unwrap();
        zip.write_all(data).unwrap();
    };
    file(&mut zip, "a.txt", b"alpha");
    zip.add_directory("dir/", o).unwrap();
    file(&mut zip, "dir/صورة.txt", "مرحبا".as_bytes());
    file(&mut zip, "deep/er/still/b.txt", b"beta");
    file(&mut zip, "../evil.txt", b"outside");
    file(&mut zip, "dir/../../evil2.txt", b"outside");
    file(&mut zip, "/abs/x.txt", b"rooted in the new folder");
    zip.add_symlink("link", "/etc/passwd", o).unwrap();
    file(&mut zip, "dir", b"a file where a folder is already");
    file(&mut zip, "bad\nname.txt", b"control character");
    zip.finish().unwrap().into_inner()
}

/// A tar entry with a raw name (the builder refuses `..` itself).
fn tar_raw(tar: &mut tar::Builder<Vec<u8>>, name: &[u8], kind: tar::EntryType, data: &[u8]) {
    let mut header = tar::Header::new_gnu();
    header.as_old_mut().name[..name.len()].copy_from_slice(name);
    header.set_entry_type(kind);
    header.set_mode(0o777);
    header.set_size(data.len() as u64);
    if kind.is_symlink() || kind.is_hard_link() {
        header.set_link_name("/etc/passwd").unwrap();
    }
    header.set_cksum();
    tar.append(&header, data).unwrap();
}

fn hostile_tar() -> Vec<u8> {
    use tar::EntryType as T;
    let mut tar = tar::Builder::new(Vec::new());
    tar_raw(&mut tar, b"top/", T::Directory, b"");
    tar_raw(&mut tar, b"top/a.txt", T::Regular, b"alpha");
    tar_raw(&mut tar, "top/مجلد/b.txt".as_bytes(), T::Regular, b"beta");
    tar_raw(&mut tar, b"../evil.txt", T::Regular, b"outside");
    tar_raw(&mut tar, b"top/../../evil2.txt", T::Regular, b"outside");
    tar_raw(&mut tar, b"/abs.txt", T::Regular, b"rooted");
    tar_raw(&mut tar, b"top/sym", T::Symlink, b"");
    tar_raw(&mut tar, b"top/hard", T::Link, b"");
    tar_raw(&mut tar, b"top/dev", T::Char, b"");
    tar_raw(&mut tar, b"top/pipe", T::Fifo, b"");
    // a file where a folder is needed: the entry below it is left out
    tar_raw(&mut tar, b"top/a.txt/under", T::Regular, b"x");
    tar.into_inner().unwrap()
}

fn gz(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(data).unwrap();
    e.finish().unwrap()
}

#[test]
fn a_zip_unpacks_below_its_new_folder_and_nowhere_else() {
    let root = Root::new();
    root.write("documents/pack.zip", &hostile_zip());
    let report = unpack(&root, "pack.zip");
    assert_eq!(
        report.done,
        [(
            loc(AreaId::Documents, &["pack.zip"]),
            loc(AreaId::Documents, &["pack"])
        )]
    );
    assert_eq!(read(&root, "documents/pack/a.txt"), "alpha");
    assert_eq!(read(&root, "documents/pack/dir/صورة.txt"), "مرحبا");
    assert_eq!(read(&root, "documents/pack/deep/er/still/b.txt"), "beta");
    assert_eq!(
        read(&root, "documents/pack/abs/x.txt"),
        "rooted in the new folder"
    );
    // nothing outside the new folder, no link, no second file over the first
    for outside in [
        "documents/evil.txt",
        "evil.txt",
        "evil2.txt",
        "documents/evil2.txt",
    ] {
        assert!(!exists(&root.path(outside)), "{outside}");
    }
    assert!(!exists(&root.path("documents/pack/link")));
    let reasons: Vec<FsError> = report.failed.iter().map(|(_, e)| *e).collect();
    assert_eq!(
        reasons,
        [
            FsError::BadName,
            FsError::BadName,
            FsError::Link,
            FsError::Exists,
            FsError::BadName
        ]
    );
    assert!(!report.cancelled);
    // the archive itself is still there, and nothing is executable
    assert!(exists(&root.path("documents/pack.zip")));
    let fs = root.fs();
    let mode = fs
        .stat(&loc(AreaId::Documents, &["pack", "a.txt"]))
        .unwrap()
        .mode;
    assert_eq!(mode & 0o111, 0);
}

#[test]
fn tar_and_tar_gz_unpack_the_same_way() {
    for (name, folder, data) in [
        ("t.tar", "t", hostile_tar()),
        ("u.tar.gz", "u", gz(&hostile_tar())),
        ("v.TGZ", "v", gz(&hostile_tar())),
    ] {
        let root = Root::new();
        let outside = Root::new();
        root.write(&format!("documents/{name}"), &data);
        let report = unpack(&root, name);
        assert_eq!(report.done.len(), 1, "{name}");
        let base = format!("documents/{folder}");
        assert_eq!(read(&root, &format!("{base}/top/a.txt")), "alpha");
        assert_eq!(read(&root, &format!("{base}/top/مجلد/b.txt")), "beta");
        assert_eq!(read(&root, &format!("{base}/abs.txt")), "rooted");
        for gone in ["top/sym", "top/hard", "top/dev", "top/pipe"] {
            assert!(
                !exists(&root.path(&format!("{base}/{gone}"))),
                "{name} {gone}"
            );
        }
        for out in ["documents/evil.txt", "evil.txt", "evil2.txt"] {
            assert!(!exists(&root.path(out)), "{name} {out}");
        }
        let reasons: Vec<FsError> = report.failed.iter().map(|(_, e)| *e).collect();
        assert_eq!(
            reasons,
            [
                FsError::BadName,
                FsError::BadName,
                FsError::Link,
                FsError::Link,
                FsError::Link,
                FsError::Link,
                FsError::Exists
            ],
            "{name}"
        );
        drop(outside);
    }
}

#[test]
fn a_taken_name_gets_a_number_and_a_damaged_archive_leaves_nothing() {
    let root = Root::new();
    root.write("documents/pack.zip", &hostile_zip());
    root.write("documents/pack/mine.txt", b"mine");
    let report = unpack(&root, "pack.zip");
    assert_eq!(report.done[0].1, loc(AreaId::Documents, &["pack 2"]));
    assert_eq!(read(&root, "documents/pack/mine.txt"), "mine");
    assert_eq!(read(&root, "documents/pack 2/a.txt"), "alpha");

    for (name, data) in [
        ("bad.zip", b"this is no zip at all".to_vec()),
        ("bad.tar", vec![0x55; 4096]),
        ("bad.tar.gz", b"not gzip".to_vec()),
        ("cut.zip", hostile_zip()[..40].to_vec()),
    ] {
        root.write(&format!("documents/{name}"), &data);
        let report = unpack(&root, name);
        assert!(report.done.is_empty(), "{name}: {report:?}");
        assert_eq!(report.failed.len(), 1, "{name}");
        let folder = name.split('.').next().unwrap();
        assert!(
            !exists(&root.path(&format!("documents/{folder}"))),
            "{name}"
        );
    }
    // not an archive by its name
    root.write("documents/x.txt", b"x");
    assert!(unpack(&root, "x.txt").done.is_empty());
}

#[test]
fn a_cut_tar_keeps_what_came_before_the_damage() {
    let root = Root::new();
    let whole = hostile_tar();
    // the first two entries and half a header
    root.write("documents/cut.tar", &whole[..512 * 3 + 100]);
    let report = unpack(&root, "cut.tar");
    assert_eq!(report.done.len(), 1);
    assert_eq!(read(&root, "documents/cut/top/a.txt"), "alpha");
    assert!(!report.failed.is_empty());
}

#[test]
fn packing_makes_a_zip_that_unpacks_to_the_same_files() {
    let root = Root::new();
    root.write("documents/عقود/a.txt", b"alpha");
    root.write("documents/عقود/sub/b.bin", &[7u8; 300_000]);
    root.write("documents/c.txt", b"gamma");
    std::fs::create_dir_all(root.path("documents/عقود/empty")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", root.path("documents/عقود/link")).unwrap();
    let docs = loc(AreaId::Documents, &[]);
    let sources = [
        loc(AreaId::Documents, &["عقود"]),
        loc(AreaId::Documents, &["c.txt"]),
    ];
    let report = run(&root, |job, fs| {
        pack(job, fs, &sources, (&docs, "documents.zip"), &How::default())
    });
    assert_eq!(report.done.len(), 1, "{report:?}");
    assert_eq!(report.done[0].1, loc(AreaId::Documents, &["documents.zip"]));
    // no part file is left
    let left: Vec<String> = std::fs::read_dir(root.path("documents"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".part"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    // another program reads it: names, contents, no link
    let file = std::fs::File::open(root.path("documents/documents.zip")).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    let mut names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "c.txt",
            "عقود/",
            "عقود/a.txt",
            "عقود/empty/",
            "عقود/sub/",
            "عقود/sub/b.bin"
        ]
    );
    let mut big = Vec::new();
    zip.by_name("عقود/sub/b.bin")
        .unwrap()
        .read_to_end(&mut big)
        .unwrap();
    assert_eq!(big, vec![7u8; 300_000]);
}

#[test]
fn files_unpacks_its_own_zip_and_numbers_a_second_one() {
    let root = Root::new();
    root.write("documents/عقود/a.txt", b"alpha");
    root.write("documents/c.txt", b"gamma");
    std::fs::create_dir_all(root.path("documents/عقود/empty")).unwrap();
    let docs = loc(AreaId::Documents, &[]);
    let sources = [
        loc(AreaId::Documents, &["عقود"]),
        loc(AreaId::Documents, &["c.txt"]),
    ];
    let report = run(&root, |job, fs| {
        pack(job, fs, &sources, (&docs, "documents.zip"), &How::default())
    });
    assert_eq!(report.done.len(), 1, "{report:?}");
    let report = unpack(&root, "documents.zip");
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(read(&root, "documents/documents/عقود/a.txt"), "alpha");
    assert_eq!(read(&root, "documents/documents/c.txt"), "gamma");
    let fs = root.fs();
    let empty = fs
        .stat(&loc(AreaId::Documents, &["documents", "عقود", "empty"]))
        .unwrap();
    assert_eq!(empty.kind, Kind::Folder);
    // a second zip of the same name gets a number
    let report = run(&root, |job, fs| {
        pack(job, fs, &sources, (&docs, "documents.zip"), &How::default())
    });
    assert_eq!(
        report.done[0].1,
        loc(AreaId::Documents, &["documents 2.zip"])
    );
}

#[test]
fn a_cancelled_job_leaves_no_half_archive_and_no_half_file() {
    let root = Root::new();
    root.write("documents/big/a.bin", &vec![1u8; 2_000_000]);
    root.write("documents/pack.zip", &hostile_zip());
    let fs = root.fs();
    let cancel = Cancel::default();
    cancel.cancel();
    let mut sink = |_: Progress| {};
    let mut job = Job::new(&fs, cancel.clone(), &mut sink);
    let docs = loc(AreaId::Documents, &[]);
    let report = pack(
        &mut job,
        &fs,
        &[loc(AreaId::Documents, &["big"])],
        (&docs, "big.zip"),
        &How::default(),
    );
    assert!(report.cancelled && report.done.is_empty());
    assert!(!exists(&root.path("documents/big.zip")));
    assert!(!exists(&root.path("documents/.big.zip.part")));
    let report = extract(&mut job, &fs, &loc(AreaId::Documents, &["pack.zip"]));
    assert!(report.cancelled);
    assert!(!exists(&root.path("documents/pack")));
}

#[test]
fn opening_an_archive_unpacks_it_and_undo_takes_the_folder_away() {
    let root = Root::new();
    root.write("documents/pack.zip", &hostile_zip());
    let (mut app, fake) = app(&root, Mode::Window, Lang::De, Some("files://documents/"));
    let zip = node(&app, &Target::Item("pack.zip".into()));
    double_click(&mut app, zip);
    // nothing is started, no install sheet: the new folder is there and selected
    assert!(fake.borrow().opened.is_empty() && app.state.dialog.is_some());
    assert_eq!(read(&root, "documents/pack/a.txt"), "alpha");
    assert_eq!(app.state.selected, ["pack"]);
    let notice = app.state.notice.clone().expect("notice");
    assert_eq!((notice.key, notice.undo), ("files.notice.extracted", true));
    // the entries that were left out are said
    assert!(matches!(
        app.state.dialog,
        Some(ultar_files::model::Dialog::Failed(FsError::BadName, 5))
    ));
    let close = node(&app, &Target::DialogCancel);
    click(&mut app, close);
    // undo: the folder goes to the trash, the archive stays
    let effects = ultar_files::update::command(&mut app.state, Command::Undo);
    app.apply(effects);
    assert!(!exists(&root.path("documents/pack")));
    assert!(exists(&root.path("documents/pack.zip")));
}

#[test]
fn the_menu_extracts_one_archive_and_compresses_any_selection() {
    let root = Root::new();
    root.write("documents/pack.tar", &hostile_tar());
    root.write("documents/a.txt", b"a");
    root.write("documents/b.txt", b"b");
    let (mut app, _) = app(&root, Mode::Window, Lang::En, Some("files://documents/"));
    let items = app.built().items.expect("items");
    // one archive: Extract is offered and works
    app.state.selected = vec!["pack.tar".into()];
    let menu = ultar_files::view::item_menu(&app.state);
    let ids: Vec<u32> = menu.items.iter().map(|i| i.id).collect();
    assert!(ids.contains(&Command::Extract.id()) && ids.contains(&Command::Compress.id()));
    act(
        &mut app,
        items,
        ActionKind::MenuChosen(Command::Extract.id()),
    );
    assert_eq!(read(&root, "documents/pack/top/a.txt"), "alpha");
    // plain files: no Extract; Compress makes a zip named after the folder
    app.state.dialog = None;
    app.state.selected = vec!["a.txt".into(), "b.txt".into()];
    let menu = ultar_files::view::item_menu(&app.state);
    assert!(!menu.items.iter().any(|i| i.id == Command::Extract.id()));
    act(
        &mut app,
        items,
        ActionKind::MenuChosen(Command::Extract.id()),
    );
    act(
        &mut app,
        items,
        ActionKind::MenuChosen(Command::Compress.id()),
    );
    assert!(exists(&root.path("documents/documents.zip")));
    assert_eq!(app.state.selected, ["documents.zip"]);
    assert_eq!(
        app.state.notice.as_ref().map(|n| n.key),
        Some("files.notice.packed")
    );
    // one item: the zip carries its name
    app.state.selected = vec!["a.txt".into()];
    act(
        &mut app,
        items,
        ActionKind::MenuChosen(Command::Compress.id()),
    );
    assert!(exists(&root.path("documents/a.txt.zip")));
    // in the trash neither is offered
    let trash = node(&app, &Target::TrashPlace);
    click(&mut app, trash);
    let menu = ultar_files::view::item_menu(&app.state);
    assert!(!menu
        .items
        .iter()
        .any(|i| i.id == Command::Extract.id() || i.id == Command::Compress.id()));
}
