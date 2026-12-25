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
    let any = newest(&ctx, &inbox).unwrap();
    assert_eq!(any.uap, downloads.join(format!("{plain}.uap")));
    // named: exactly that one, with what its signed manifest says
    let named = newest_named(&ctx, &inbox, &format!("{wine}.uap")).unwrap();
    assert_eq!(named.uap, downloads.join(format!("{wine}.uap")));
    assert!(choose::has_windows(&named.manifest.component));
    assert_eq!(named.signer, "km-code-craft");
    // naming a file does not make it trusted, and a name that is not there finds nothing
    assert!(newest_named(&ctx, &inbox, &format!("{forged}.uap")).is_none());
    assert!(newest_named(&ctx, &inbox, "foreign.linux-runtime-9-amd64.uap").is_none());
    // nothing is left in the inbox
    assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 0);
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
    let copied = copy_limited(&mut from, &work.join("copy"), 100);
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
