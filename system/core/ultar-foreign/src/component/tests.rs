//! Tests of the Linux area component.

use super::*;
use crate::layout::field_in;

fn manifest(arch: &str, archive: &str) -> String {
    format!(
        "id = \"{ID}\"\nname = \"Linux area\"\nversion = \"26.04-20261128\"\narch = \"{arch}\"\n\
         kind = \"data\"\npublisher = \"KM Code Craft\"\nsize = 1\n[component]\n\
         archive = \"{archive}\"\nsize = 10\nsha256 = \"{}\"\nunpacked = 20\ncomponents = \"windows\"\n",
        "ab".repeat(32)
    )
}

#[test]
fn only_a_component_for_this_device_with_a_plain_archive_name_is_taken() {
    let good = "foreign.linux-runtime-26.04-20261128-x86_64.tar.gz";
    let m = Manifest::parse(manifest("x86_64", good).as_bytes(), "x86_64").unwrap();
    assert_eq!(m.component.components, "windows");
    assert!(Manifest::parse(manifest("aarch64", good).as_bytes(), "x86_64").is_none());
    for bad in [
        "../foreign.linux-runtime-x.tar.gz",
        "/etc/foreign.linux-runtime-x.tar.gz",
        "linux.tar.gz",
        "foreign.linux-runtime-x.tar",
    ] {
        assert!(
            Manifest::parse(manifest("x86_64", bad).as_bytes(), "x86_64").is_none(),
            "{bad}"
        );
    }
    let other = manifest("x86_64", good).replace(ID, "editor");
    assert!(Manifest::parse(other.as_bytes(), "x86_64").is_none());
}

#[test]
fn versions_compare_by_their_numbers() {
    assert!(version_key("26.04-20261201") > version_key("26.04-20261128"));
    assert!(version_key("26.10-1") > version_key("26.04-99999999"));
    assert!(version_key("26.04-2") > version_key(""));
}

#[test]
fn entries_outside_the_area_or_inside_mounted_places_are_left_out() {
    for ok in ["usr/bin/sh", "./etc/passwd", "proc", "dev", "tmp/"] {
        assert!(entry_ok(Path::new(ok)), "{ok}");
    }
    for bad in [
        "",
        ".",
        "./",
        "/etc/passwd",
        "../x",
        "usr/../../x",
        "proc/1/mem",
        "dev/sda",
        "run/lock/x",
    ] {
        assert!(!entry_ok(Path::new(bad)), "{bad}");
    }
}

/// A small Linux area as `archive`: a set-id program, a link, a device node and
/// directories of mounted places.
fn write_test_archive(archive: &Path) {
    {
        let gz = flate2::write::GzEncoder::new(
            std::fs::File::create(archive).unwrap(),
            flate2::Compression::fast(),
        );
        let mut b = tar::Builder::new(gz);
        let mut add =
            |path: &str, kind: tar::EntryType, mode: u32, data: &[u8], link: Option<&str>| {
                let mut h = tar::Header::new_gnu();
                h.set_entry_type(kind);
                h.set_mode(mode);
                h.set_size(data.len() as u64);
                if let Some(l) = link {
                    h.set_link_name(l).unwrap();
                }
                h.set_cksum();
                b.append_data(&mut h, path, data).unwrap();
            };
        add("usr/", tar::EntryType::Directory, 0o755, b"", None);
        add("usr/bin/", tar::EntryType::Directory, 0o755, b"", None);
        add("usr/bin/su", tar::EntryType::Regular, 0o4755, b"#!", None);
        add(
            "usr/bin/sh",
            tar::EntryType::Symlink,
            0o777,
            b"",
            Some("dash"),
        );
        add("dev/", tar::EntryType::Directory, 0o755, b"", None);
        add("dev/null", tar::EntryType::Char, 0o666, b"", None);
        add("proc/", tar::EntryType::Directory, 0o555, b"", None);
        add("etc/", tar::EntryType::Directory, 0o755, b"", None);
        add(
            "etc/ultar-runtime",
            tar::EntryType::Regular,
            0o644,
            b"version=1\n",
            None,
        );
        b.into_inner().unwrap().finish().unwrap();
    }
}

#[test]
fn unpacking_keeps_the_tree_and_drops_devices_links_out_and_set_id_bits() {
    use std::os::unix::fs::PermissionsExt;
    let work = std::env::temp_dir().join(format!("ultar-foreign-unpack-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(work.join("into")).unwrap();
    let archive = work.join("a.tar.gz");
    write_test_archive(&archive);
    let into = work.join("into");
    unpack(&archive, &into, false).unwrap();
    let su = std::fs::metadata(into.join("usr/bin/su")).unwrap();
    assert_eq!(su.permissions().mode() & 0o7777, 0o755);
    assert_eq!(
        std::fs::read_link(into.join("usr/bin/sh")).unwrap(),
        Path::new("dash")
    );
    assert!(into.join("dev").is_dir() && !into.join("dev/null").exists());
    assert!(into.join("proc").is_dir());
    assert_eq!(field_in(&into, "version"), "1");
    empty(&into).unwrap();
    assert_eq!(std::fs::read_dir(&into).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn components_are_found_below_the_sources_and_links_are_not_followed() {
    let work = std::env::temp_dir().join(format!("ultar-foreign-find-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let stick = work.join("media/stick/ultar");
    std::fs::create_dir_all(&stick).unwrap();
    std::fs::write(stick.join("foreign.linux-runtime-1-x86_64.uap"), b"x").unwrap();
    std::fs::write(
        work.join("media/foreign.linux-runtime-2-x86_64.uap.part"),
        b"x",
    )
    .unwrap();
    std::os::unix::fs::symlink(
        "/etc/passwd",
        work.join("media/foreign.linux-runtime-3-x86_64.uap"),
    )
    .unwrap();
    let found = candidates(&[work.join("media")]);
    assert_eq!(
        found,
        vec![stick.join("foreign.linux-runtime-1-x86_64.uap")]
    );
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn a_full_drive_does_not_hide_the_downloads() {
    let work = std::env::temp_dir().join(format!("ultar-foreign-full-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let downloads = work.join("areas/downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::write(downloads.join("foreign.linux-runtime-1-x86_64.uap"), b"x").unwrap();
    // a mounted disk with more entries than are looked at
    let disk = work.join("media/disk/usr");
    std::fs::create_dir_all(&disk).unwrap();
    for i in 0..=MAX_ENTRIES {
        std::fs::write(disk.join(format!("f{i}")), b"").unwrap();
    }
    let found = candidates(&[work.join("areas"), work.join("media")]);
    assert_eq!(
        found,
        vec![downloads.join("foreign.linux-runtime-1-x86_64.uap")]
    );
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn a_named_component_adds_a_part_and_never_takes_one_away() {
    use choose::{decide, Area, Decision};
    let good = "foreign.linux-runtime-26.04-20261128-x86_64.tar.gz";
    let windows = Manifest::parse(manifest("x86_64", good).as_bytes(), "x86_64").unwrap();
    let mut plain = windows.clone();
    plain.component.components = String::new();
    let mut android = windows.clone();
    android.component.android = "0.3".into();
    let area = |version: &str, windows, android| Area {
        version: version.into(),
        windows,
        android,
    };
    // nothing installed: anything valid is installed
    assert_eq!(decide(None, &plain, false), Decision::Install);
    // the same version: unchanged, unless the named one brings a part
    let same = area("26.04-20261128", false, false);
    assert_eq!(decide(Some(&same), &plain, true), Decision::Unchanged);
    assert_eq!(decide(Some(&same), &windows, false), Decision::Unchanged);
    assert_eq!(decide(Some(&same), &windows, true), Decision::Install);
    assert_eq!(decide(Some(&same), &android, true), Decision::Install);
    // an older one never, a newer one always
    let newer = area("26.04-20261201", false, false);
    assert_eq!(decide(Some(&newer), &windows, true), Decision::Unchanged);
    let older = area("26.04-20261101", false, false);
    assert_eq!(decide(Some(&older), &plain, false), Decision::Install);
    // a named component that lacks what the area has is refused, however new
    let with_wine = area("26.04-20261101", true, false);
    assert_eq!(decide(Some(&with_wine), &plain, true), Decision::Loses);
    assert_eq!(decide(Some(&with_wine), &windows, true), Decision::Install);
    let with_android = area("26.04-20261128", true, true);
    assert_eq!(decide(Some(&with_android), &windows, true), Decision::Loses);
    assert_eq!(
        decide(Some(&with_android), &android, true),
        Decision::Unchanged
    );
}

#[test]
fn only_a_plain_component_file_name_may_be_named() {
    use choose::package_ok;
    assert!(package_ok(""));
    assert!(package_ok(
        "foreign.linux-runtime-26.04-1-windows-amd64.uap"
    ));
    for bad in [
        "editor.uap",
        "foreign.linux-runtime-1.tar.gz",
        "foreign.linux-runtime-/../x.uap",
        "foreign.linux-runtime-..uap",
        "foreign.linux-runtime-a b.uap",
    ] {
        assert!(!package_ok(bad), "{bad}");
    }
    assert!(!package_ok(&format!("{PREFIX}{}.uap", "a".repeat(200))));
}

/// Signs a component (small file only) into `dir`; `stem`: its file name without ending.
fn sign_into(dir: &Path, stem: &str, key: &str, components: &str) {
    let work = dir.join("pkg");
    std::fs::create_dir_all(work.join("payload")).unwrap();
    std::fs::write(work.join("payload/runtime.txt"), b"x").unwrap();
    let text = manifest(std::env::consts::ARCH, &format!("{stem}.tar.gz")).replace(
        "components = \"windows\"",
        &format!("components = \"{components}\""),
    );
    std::fs::write(work.join("manifest.toml"), text).unwrap();
    ultar_pkg::pack_and_sign(
        &work.join("manifest.toml"),
        &work.join("payload"),
        &dir.join(format!("{stem}.uap")),
        key,
    )
    .unwrap();
    std::fs::remove_dir_all(work).unwrap();
}

#[test]
fn a_named_component_is_the_one_taken_and_an_unknown_signer_never_is() {
    let work = std::env::temp_dir().join(format!("ultar-foreign-named-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let (downloads, keys, inbox) = (
        work.join("areas/downloads"),
        work.join("keys"),
        work.join("inbox"),
    );
    for dir in [&downloads, &keys, &inbox] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let (private, public) = ultar_pkg::keygen();
    std::fs::write(keys.join("km-code-craft.ed25519"), public).unwrap();
    let (stranger, _) = ultar_pkg::keygen();
    let plain = "foreign.linux-runtime-26.04-20261128-amd64";
    let wine = "foreign.linux-runtime-26.04-20261128-windows-amd64";
    let forged = "foreign.linux-runtime-26.04-20261128-android-amd64";
    sign_into(&downloads, plain, &private, "");
    sign_into(&downloads, wine, &private, "windows");
    sign_into(&downloads, forged, &stranger, "windows");
    let ctx = Ctx {
        layout: crate::layout::Layout::new(&work.join("root")),
        helper: "/nonexistent/helper".into(),
        sources: vec![work.join("areas")],
        trusted: keys,
        room: "/nonexistent/room".into(),
    };
    // unnamed: the first of the newest (as before)
    let any = newest(&ctx, &inbox).unwrap().unwrap();
    assert_eq!(any.uap, downloads.join(format!("{plain}.uap")));
    // named: exactly that one, with what its signed manifest says
    let named = |package: &str| newest_named(&ctx, &inbox, package).unwrap();
    let taken = named(&format!("{wine}.uap")).unwrap();
    assert_eq!(taken.uap, downloads.join(format!("{wine}.uap")));
    assert!(choose::has_windows(&taken.manifest.component));
    assert_eq!(taken.signer, "km-code-craft");
    // naming a file does not make it trusted, and a name that is not there finds nothing
    assert!(named(&format!("{forged}.uap")).is_none());
    assert!(named("foreign.linux-runtime-9-amd64.uap").is_none());
    // nothing is left in the inbox
    assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn a_damaged_archive_and_a_place_that_takes_no_files_are_different_faults() {
    let work = std::env::temp_dir().join(format!("ultar-foreign-fault-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(work.join("into")).unwrap();
    let archive = work.join("a.tar.gz");
    write_test_archive(&archive);
    // the kernel takes no new entry there, whoever asks
    let refused = unpack(&archive, Path::new("/proc"), false).unwrap_err();
    assert!(
        matches!(refused.cause, Cause::Device(n) if n != 0),
        "{refused}"
    );
    let mut bytes = std::fs::read(&archive).unwrap();
    let mid = bytes.len() / 2;
    bytes.truncate(mid);
    std::fs::write(&archive, &bytes).unwrap();
    let torn = unpack(&archive, &work.join("into"), false).unwrap_err();
    assert_eq!(torn.cause, Cause::Source, "{torn}");
    let missing = unpack(&work.join("none"), &work.join("into"), false).unwrap_err();
    assert_eq!(missing.cause, Cause::Cell, "{missing}");
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn emptying_goes_on_past_an_entry_that_refuses() {
    let work = std::env::temp_dir().join(format!("ultar-foreign-empty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    for d in ["a/deep/er", "b/bad", "c"] {
        std::fs::create_dir_all(work.join(d)).unwrap();
    }
    for f in ["a/deep/er/1", "b/bad/2", "b/3", "c/4", "5"] {
        std::fs::write(work.join(f), b"x").unwrap();
    }
    std::os::unix::fs::symlink("/etc", work.join("c/etc")).unwrap();
    // a disk that does not let go of two entries
    let refusing = |at: &Path, is_dir: bool| {
        if at.ends_with("b/bad/2") || at.ends_with("c/4") {
            Err(std::io::Error::from_raw_os_error(5))
        } else if is_dir {
            std::fs::remove_dir(at)
        } else {
            std::fs::remove_file(at)
        }
    };
    let fault = archive::empty_with(&work, &refusing).unwrap_err();
    assert_eq!(fault.cause, Cause::Device(5));
    assert!(fault.said.starts_with("2 entries"), "{fault}");
    let left: Vec<bool> = ["a", "b/3", "c/etc", "5", "b/bad/2", "c/4"]
        .iter()
        .map(|p| work.join(p).exists())
        .collect();
    assert_eq!(left, [false, false, false, false, true, true]);
    // the next try takes the rest
    assert_eq!(empty(&work), Ok(()));
    assert_eq!(std::fs::read_dir(&work).unwrap().count(), 0);
    assert!(Path::new("/etc").is_dir());
    let _ = std::fs::remove_dir_all(&work);
}

/// An area, as far as [`area_ok`] looks.
fn write_area(at: &Path, mark: &str) {
    std::fs::create_dir_all(at.join("usr/bin")).unwrap();
    std::fs::create_dir_all(at.join("var/lib/dpkg")).unwrap();
    std::fs::write(at.join("var/lib/dpkg/status"), b"").unwrap();
    std::fs::write(at.join("mark"), mark).unwrap();
}

#[test]
fn an_exchange_cut_off_between_its_steps_brings_the_old_area_back() {
    let work = std::env::temp_dir().join(format!("ultar-foreign-settle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let layout = crate::layout::Layout::new(&work);
    let mark = || std::fs::read_to_string(layout.runtime().join("mark")).unwrap_or_default();
    write_area(&work.join("linux.old"), "old");
    write_area(&work.join("linux.new"), "new");
    settle(&layout);
    assert_eq!(mark(), "old");
    assert_eq!(leftovers(&work), [work.join("linux.new")]);
    // an area in place stays, and a half emptied one is none
    write_area(&work.join("linux.old"), "older");
    settle(&layout);
    assert_eq!(mark(), "old");
    std::fs::remove_dir_all(layout.runtime()).unwrap();
    std::fs::remove_dir_all(work.join("linux.old/usr")).unwrap();
    settle(&layout);
    assert!(!layout.runtime().exists());
    // what did not go once is found again
    std::fs::create_dir(work.join("linux.left-3")).unwrap();
    assert_eq!(leftovers(&work).len(), 3);
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn a_copy_in_the_inbox_is_readable_by_the_cell_whatever_the_umask() {
    use std::os::unix::fs::PermissionsExt;
    let work = std::env::temp_dir().join(format!("ultar-inbox-mode-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("src"), b"archive").unwrap();
    let old = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    let mut from = std::fs::File::open(work.join("src")).unwrap();
    let copied = copy::limited(&mut from, &work.join("copy"), 100);
    rustix::process::umask(old);
    assert_eq!(copied.unwrap(), 7);
    let mode = std::fs::metadata(work.join("copy"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o644);
    let _ = std::fs::remove_dir_all(&work);
}
