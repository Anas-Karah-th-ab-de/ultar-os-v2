//! More archives on a real temporary file system: tar.xz, tar.zst and 7z unpack like the
//! others (and their hostile entries write nowhere but below the new folder), and a look into
//! an archive lists it without writing anything.
mod common;

use common::*;
use std::io::Write;
use ultar_files::fs::archive::{extract, format_of, Format};
use ultar_files::fs::archive_more::{list, MAX_LISTED};
use ultar_files::fs::copy::{Cancel, Job, Progress, Report};
use ultar_files::fs::{AreaId, FsError};

fn unpack(root: &Root, name: &str) -> Report {
    let fs = root.fs();
    let mut sink = |_: Progress| {};
    let mut job = Job::new(&fs, Cancel::default(), &mut sink);
    extract(&mut job, &fs, &loc(AreaId::Documents, &[name]))
}

fn read(root: &Root, rel: &str) -> String {
    std::fs::read_to_string(root.path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// A tar with two good files and an entry that points outside.
fn tar() -> Vec<u8> {
    let mut tar = tar::Builder::new(Vec::new());
    let mut put = |name: &[u8], data: &[u8]| {
        let mut header = tar::Header::new_gnu();
        header.as_old_mut().name[..name.len()].copy_from_slice(name);
        header.set_entry_type(tar::EntryType::Regular);
        header.set_mode(0o777);
        header.set_size(data.len() as u64);
        header.set_cksum();
        tar.append(&header, data).unwrap();
    };
    put(b"top/a.txt", b"alpha");
    put("top/مجلد/b.txt".as_bytes(), b"beta");
    put(b"../evil.txt", b"outside");
    tar.into_inner().unwrap()
}

fn xz(data: &[u8]) -> Vec<u8> {
    let options = lzma_rust2::XzOptions::with_preset(1);
    let mut writer = lzma_rust2::XzWriter::new(Vec::new(), options).unwrap();
    writer.write_all(data).unwrap();
    writer.finish().unwrap()
}

fn zst(data: &[u8]) -> Vec<u8> {
    ruzstd::encoding::compress_to_vec(data, ruzstd::encoding::CompressionLevel::Fastest)
}

fn bz(data: &[u8]) -> Vec<u8> {
    let mut writer = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
    writer.write_all(data).unwrap();
    writer.finish().unwrap()
}

fn seven() -> Vec<u8> {
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter};
    let mut writer = ArchiveWriter::new(std::io::Cursor::new(Vec::new())).unwrap();
    let none: Option<&[u8]> = None;
    writer
        .push_archive_entry(ArchiveEntry::new_directory("dir"), none)
        .unwrap();
    for (name, data) in [
        ("dir/a.txt", &b"alpha"[..]),
        ("صورة.txt", "مرحبا".as_bytes()),
        ("../evil.txt", b"outside"),
    ] {
        writer
            .push_archive_entry(ArchiveEntry::new_file(name), Some(data))
            .unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn the_new_endings_are_known() {
    for (name, format, stem) in [
        ("a.tar.xz", Format::TarXz, "a"),
        ("a.TXZ", Format::TarXz, "a"),
        ("b.tar.zst", Format::TarZst, "b"),
        ("b.tzst", Format::TarZst, "b"),
        ("c.tar.bz2", Format::TarBz2, "c"),
        ("c.TBZ2", Format::TarBz2, "c"),
        ("c.tbz", Format::TarBz2, "c"),
        ("صور.7z", Format::SevenZ, "صور"),
    ] {
        assert_eq!(format_of(name), Some((format, stem)), "{name}");
    }
    assert_eq!(format_of("a.RAR"), Some((Format::Rar, "a")));
    assert_eq!(format_of(".7z"), None);
}

#[test]
fn packed_tars_unpack_and_stay_below_the_new_folder() {
    for (name, data) in [
        ("x.tar.xz", xz(&tar())),
        ("z.tar.zst", zst(&tar())),
        ("y.tar.bz2", bz(&tar())),
        // two streams in a row, as a parallel packer writes them
        ("w.tbz2", {
            let (t, mut two) = (tar(), Vec::new());
            two.extend(bz(&t[..512]));
            two.extend(bz(&t[512..]));
            two
        }),
    ] {
        let root = Root::new();
        root.write(&format!("documents/{name}"), &data);
        let report = unpack(&root, name);
        let folder = &name[..1];
        assert_eq!(
            read(&root, &format!("documents/{folder}/top/a.txt")),
            "alpha",
            "{name}"
        );
        assert_eq!(
            read(&root, &format!("documents/{folder}/top/مجلد/b.txt")),
            "beta"
        );
        assert_eq!(report.done.len(), 1, "{name}");
        assert_eq!(
            report.failed.len(),
            1,
            "{name}: the entry that points outside"
        );
        assert_eq!(report.failed[0].1, FsError::BadName);
        assert!(!exists(&root.path("evil.txt")) && !exists(&root.path("documents/evil.txt")));
    }
}

#[test]
fn an_error_that_ends_the_unpacking_is_told_whatever_comes_after_it() {
    use std::os::unix::fs::PermissionsExt;
    let root = Root::new();
    root.write("documents/s.7z", &seven());
    let folder = root.path("documents/s");
    let mode = |mode| {
        let _ = std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode));
    };
    // (root writes everywhere: nothing to see then)
    std::fs::create_dir(&folder).unwrap();
    mode(0o500);
    let closed = std::fs::write(folder.join("x"), b"x").is_err();
    mode(0o700);
    std::fs::remove_dir_all(&folder).unwrap();
    if !closed {
        return;
    }
    // the first file cannot be written, all after it could be again
    let mut seen = 0;
    let mut sink = |_: Progress| {
        seen += usize::from(folder.exists());
        mode(if seen < 3 { 0o500 } else { 0o700 });
    };
    let fs = root.fs();
    let mut job = Job::new(&fs, Cancel::default(), &mut sink);
    let report = extract(&mut job, &fs, &loc(AreaId::Documents, &["s.7z"]));
    let why: Vec<FsError> = report.failed.iter().map(|f| f.1).collect();
    assert_eq!(why, [FsError::Permission], "{report:?}");
}

#[test]
fn a_7z_archive_unpacks_and_stays_below_the_new_folder() {
    let root = Root::new();
    root.write("documents/s.7z", &seven());
    let report = unpack(&root, "s.7z");
    assert_eq!(read(&root, "documents/s/dir/a.txt"), "alpha");
    assert_eq!(read(&root, "documents/s/صورة.txt"), "مرحبا");
    assert_eq!(report.done.len(), 1);
    assert_eq!(
        report.failed.iter().map(|f| f.1).collect::<Vec<_>>(),
        [FsError::BadName]
    );
    assert!(!exists(&root.path("evil.txt")) && !exists(&root.path("documents/evil.txt")));
    // what is no archive leaves no folder behind
    for name in ["bad.7z", "bad.tar.xz", "bad.tar.zst", "bad.tar.bz2"] {
        root.write(
            &format!("documents/{name}"),
            b"this is not an archive at all",
        );
        let report = unpack(&root, name);
        assert!(
            report.done.is_empty() && !report.failed.is_empty(),
            "{name}"
        );
        assert!(!exists(&root.path("documents/bad")), "{name}");
    }
}

#[test]
fn a_look_into_an_archive_lists_it_and_writes_nothing() {
    let root = Root::new();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    zip.add_directory("dir/", o).unwrap();
    zip.start_file("dir/a\u{1b}[31m.txt", o).unwrap();
    zip.write_all(b"alpha").unwrap();
    for i in 0..MAX_LISTED + 5 {
        zip.start_file(format!("many/{i}"), o).unwrap();
    }
    root.write("documents/a.zip", &zip.finish().unwrap().into_inner());
    root.write("documents/z.tar.zst", &zst(&tar()));
    root.write("documents/s.7z", &seven());
    let fs = root.fs();
    let look = |name: &str| list(&fs, &loc(AreaId::Documents, &[name])).unwrap();

    let zip = look("a.zip");
    assert_eq!(zip.entries.len(), MAX_LISTED);
    assert!(zip.more);
    assert!(zip.entries[0].folder && zip.entries[0].path == "dir/");
    // a control character of a name never reaches the screen
    assert_eq!(
        (zip.entries[1].path.as_str(), zip.entries[1].size),
        ("dir/a[31m.txt", 5)
    );

    let tar = look("z.tar.zst");
    let names: Vec<_> = tar
        .entries
        .iter()
        .map(|e| (e.path.as_str(), e.size))
        .collect();
    assert_eq!(
        names,
        [("top/a.txt", 5), ("top/مجلد/b.txt", 4), ("../evil.txt", 7)]
    );
    assert!(!tar.more);

    let seven = look("s.7z");
    assert_eq!(seven.entries.len(), 4);
    assert!(seven.entries.iter().any(|e| e.folder && e.path == "dir"));
    assert!(seven
        .entries
        .iter()
        .any(|e| e.path == "صورة.txt" && e.size == 10));

    // nothing was unpacked by looking
    for folder in ["documents/a", "documents/z", "documents/s"] {
        assert!(!exists(&root.path(folder)), "{folder}");
    }
    root.write("documents/no.zip", b"nothing");
    assert_eq!(
        list(&fs, &loc(AreaId::Documents, &["no.zip"])).err(),
        Some(FsError::BadRecord)
    );
}

#[test]
fn the_menu_command_shows_what_an_archive_holds() {
    use ultar_files::action::Command;
    use ultar_files::model::Dialog;
    use ultar_ui::event::ActionKind;
    let root = Root::new();
    root.write("documents/s.7z", &seven());
    let mode = ultar_files::Mode::Window;
    let (mut app, _) = app(
        &root,
        mode,
        ultar_i18n::Lang::En,
        Some("files://documents/"),
    );
    let items = app.built().items.expect("items");
    app.state.selected = vec!["s.7z".into()];
    let menu = ultar_files::view::item_menu(&app.state);
    assert!(menu.items.iter().any(|i| i.id == Command::Peek.id()));
    act(&mut app, items, ActionKind::MenuChosen(Command::Peek.id()));
    let Some(Dialog::Contents(archive, listing)) = &app.state.dialog else {
        panic!("{:?}", app.state.dialog);
    };
    assert_eq!(archive.name(), Some("s.7z"));
    assert_eq!(listing.entries.len(), 4);
    assert!(!exists(&root.path("documents/s")), "nothing was unpacked");
}

#[test]
fn a_removable_drive_is_formatted_only_after_the_question() {
    use ultar_files::action::{Command, Target};
    use ultar_files::model::Dialog;
    use ultar_ui::event::ActionKind;
    let root = Root::new();
    root.write("removable/USB/old.txt", b"old");
    let mode = ultar_files::Mode::Window;
    let (mut app, fake) = app(
        &root,
        mode,
        ultar_i18n::Lang::En,
        Some("files://documents/"),
    );
    // not in a drive's folder: no such command, and choosing it does nothing
    let menu = ultar_files::view::item_menu(&app.state);
    assert!(!menu.items.iter().any(|i| i.id == Command::Format.id()));
    let drive = node(&app, &Target::Drive(0));
    click(&mut app, drive);
    let menu = ultar_files::view::item_menu(&app.state);
    assert!(menu.items.iter().any(|i| i.id == Command::Format.id()));
    let items = app.built().items.expect("items");
    act(
        &mut app,
        items,
        ActionKind::MenuChosen(Command::Format.id()),
    );
    assert!(matches!(app.state.dialog, Some(Dialog::Format(..))));
    assert!(
        fake.borrow().formatted.is_empty(),
        "nothing happens before the answer"
    );
    // cancel: nothing; then "Format only"; the drive leaves the list
    let cancel = node(&app, &Target::DialogCancel);
    click(&mut app, cancel);
    assert!(app.state.dialog.is_none() && fake.borrow().formatted.is_empty());
    let items = app.built().items.expect("items");
    act(
        &mut app,
        items,
        ActionKind::MenuChosen(Command::Format.id()),
    );
    let quick = node(&app, &Target::DialogAlt);
    click(&mut app, quick);
    let asked = fake.borrow().formatted.clone();
    // the stick has no label: it gets none, not the name it is shown with
    assert_eq!(asked, [("sdb1".to_owned(), String::new(), false)]);
    assert!(app.state.drives.is_empty());
    assert_eq!(
        app.state.notice.as_ref().map(|n| n.key),
        Some("files.notice.formatting")
    );
}

fn locked_zip() -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default()
        .with_aes_encryption(zip::AesMode::Aes256, "sesam öffne");
    zip.start_file("geheim.txt", o).unwrap();
    zip.write_all(b"top secret").unwrap();
    zip.finish().unwrap().into_inner()
}

fn locked_seven() -> Vec<u8> {
    use sevenz_rust2::encoder_options::AesEncoderOptions;
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderMethod, Password};
    let mut writer = ArchiveWriter::new(std::io::Cursor::new(Vec::new())).unwrap();
    writer.set_content_methods(vec![
        AesEncoderOptions::new(Password::from("sesam öffne")).into(),
        EncoderMethod::LZMA2.into(),
    ]);
    let entry = ArchiveEntry::new_file("geheim.txt");
    writer
        .push_archive_entry(entry, Some(&b"top secret"[..]))
        .unwrap();
    writer.finish().unwrap().into_inner()
}

#[test]
fn a_locked_archive_asks_for_its_password_and_opens_only_with_the_right_one() {
    use ultar_files::fs::archive::extract_with;
    use ultar_files::fs::archive_more::locked;
    for (name, data) in [("z.zip", locked_zip()), ("s.7z", locked_seven())] {
        let root = Root::new();
        root.write(&format!("documents/{name}"), &data);
        root.write("documents/open.7z", &seven());
        let fs = root.fs();
        let archive = loc(AreaId::Documents, &[name]);
        assert!(locked(&fs, &archive), "{name}");
        assert!(!locked(&fs, &loc(AreaId::Documents, &["open.7z"])));
        let with = |password: Option<&str>| {
            let mut sink = |_: Progress| {};
            let mut job = Job::new(&fs, Cancel::default(), &mut sink);
            extract_with(&mut job, &fs, &archive, password)
        };
        let folder = format!("documents/{}", &name[..1]);
        // no password, and a wrong one: nothing readable, no folder left behind
        for wrong in [None, Some("falsch")] {
            let report = with(wrong);
            assert!(
                report.done.is_empty() && !report.failed.is_empty(),
                "{name} {wrong:?}"
            );
            assert!(!exists(&root.path(&folder)), "{name} {wrong:?}");
        }
        let report = with(Some("sesam öffne"));
        assert!(report.failed.is_empty(), "{name}: {:?}", report.failed);
        assert_eq!(
            read(&root, &format!("{folder}/geheim.txt")),
            "top secret",
            "{name}"
        );
    }
}

#[test]
fn extract_on_a_locked_archive_opens_the_password_dialog() {
    use ultar_files::action::Command;
    use ultar_files::model::Dialog;
    use ultar_ui::event::ActionKind;
    let root = Root::new();
    root.write("documents/z.zip", &locked_zip());
    let mode = ultar_files::Mode::Window;
    let (mut app, _) = app(
        &root,
        mode,
        ultar_i18n::Lang::En,
        Some("files://documents/"),
    );
    let items = app.built().items.expect("items");
    app.state.selected = vec!["z.zip".into()];
    act(
        &mut app,
        items,
        ActionKind::MenuChosen(Command::Extract.id()),
    );
    assert!(
        matches!(app.state.dialog, Some(Dialog::Password(..))),
        "{:?}",
        app.state.dialog
    );
    assert!(
        !exists(&root.path("documents/z")),
        "nothing is unpacked before the password"
    );
}

#[test]
fn a_wrong_password_is_named_as_such() {
    use ultar_files::fs::archive::extract_with;
    for (name, data) in [("z.zip", locked_zip()), ("s.7z", locked_seven())] {
        let root = Root::new();
        root.write(&format!("documents/{name}"), &data);
        let fs = root.fs();
        let mut sink = |_: Progress| {};
        let mut job = Job::new(&fs, Cancel::default(), &mut sink);
        let report = extract_with(
            &mut job,
            &fs,
            &loc(AreaId::Documents, &[name]),
            Some("falsch"),
        );
        assert!(report.done.is_empty(), "{name}");
        assert_eq!(
            report.failed.first().map(|f| f.1),
            Some(FsError::WrongPassword),
            "{name}: {:?}",
            report.failed
        );
    }
    // the message says so in every built-in language
    for lang in [ultar_i18n::Lang::Ar, ultar_i18n::Lang::En] {
        let tr = ultar_files::i18n::translator(lang);
        let text = tr.t(FsError::WrongPassword.key());
        assert_ne!(text, FsError::WrongPassword.key(), "{lang:?}");
    }
}

/// Takes `path` out of the archive `name` in the documents.
fn take(root: &Root, name: &str, path: &str, password: Option<&str>) -> Report {
    use ultar_files::fs::archive::extract_one;
    let fs = root.fs();
    let mut sink = |_: Progress| {};
    let mut job = Job::new(&fs, Cancel::default(), &mut sink);
    extract_one(
        &mut job,
        &fs,
        &loc(AreaId::Documents, &[name]),
        path,
        password,
    )
}

/// The names in the documents folder.
fn documents(root: &Root) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.path("documents"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn one_file_is_taken_out_beside_the_archive_and_nothing_else() {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    zip.add_directory("top/", o).unwrap();
    zip.start_file("top/a.txt", o).unwrap();
    zip.write_all(b"alpha").unwrap();
    zip.start_file("top/مجلد/b.txt", o).unwrap();
    zip.write_all(b"beta").unwrap();
    let zip = zip.finish().unwrap().into_inner();
    for (name, data) in [
        ("t.tar.xz", xz(&tar())),
        ("t.tar.bz2", bz(&tar())),
        ("t.zip", zip),
    ] {
        let root = Root::new();
        root.write(&format!("documents/{name}"), &data);
        // the listed path of a nested entry: the file lands beside the archive
        let report = take(&root, name, "top/مجلد/b.txt", None);
        assert!(report.failed.is_empty(), "{name}: {:?}", report.failed);
        assert_eq!(report.done.len(), 1, "{name}");
        assert_eq!(report.done[0].1, loc(AreaId::Documents, &["b.txt"]));
        assert_eq!(read(&root, "documents/b.txt"), "beta", "{name}");
        // a second time: the taken name gets a number, the first file stays
        let report = take(&root, name, "top/مجلد/b.txt", None);
        assert_eq!(report.done[0].1, loc(AreaId::Documents, &["b 2.txt"]));
        assert_eq!(read(&root, "documents/b 2.txt"), "beta");
        assert_eq!(read(&root, "documents/b.txt"), "beta");
        // no folder of the archive and no other entry was made
        assert_eq!(documents(&root), ["b 2.txt", "b.txt", name], "{name}");
        // a path the archive does not hold, and one that points outside
        let missing = take(&root, name, "top/c.txt", None);
        assert!(missing.done.is_empty());
        assert_eq!(missing.failed[0].1, FsError::NotFound, "{name}");
        let outside = take(&root, name, "../evil.txt", None);
        assert!(outside.done.is_empty());
        assert_eq!(outside.failed[0].1, FsError::BadName, "{name}");
        assert!(!exists(&root.path("evil.txt")) && !exists(&root.path("documents/evil.txt")));
        assert_eq!(documents(&root).len(), 3, "{name}");
    }
}

#[test]
fn one_file_of_a_7z_and_of_a_locked_archive_is_taken_out() {
    let root = Root::new();
    root.write("documents/s.7z", &seven());
    let report = take(&root, "s.7z", "صورة.txt", None);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(read(&root, "documents/صورة.txt"), "مرحبا");
    // a folder is no file to take out
    let folder = take(&root, "s.7z", "dir", None);
    assert!(folder.done.is_empty());
    for (name, data) in [("z.zip", locked_zip()), ("l.7z", locked_seven())] {
        root.write(&format!("documents/{name}"), &data);
        let wrong = take(&root, name, "geheim.txt", Some("falsch"));
        assert!(wrong.done.is_empty(), "{name}");
        assert_eq!(wrong.failed[0].1, FsError::WrongPassword, "{name}");
        assert!(!exists(&root.path("documents/geheim.txt")), "{name}");
        let right = take(&root, name, "geheim.txt", Some("sesam öffne"));
        assert!(right.failed.is_empty(), "{name}: {:?}", right.failed);
        assert_eq!(read(&root, "documents/geheim.txt"), "top secret");
        std::fs::remove_file(root.path("documents/geheim.txt")).unwrap();
    }
}
