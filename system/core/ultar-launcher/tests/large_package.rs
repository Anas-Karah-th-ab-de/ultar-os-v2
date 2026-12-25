//! Large packages (a browser): the launcher verifies and unpacks a package piece by piece
//! from its file – its memory group is far smaller than such a package. A package that is
//! changed, cut short or signed by a stranger leaves nothing: no program, no staging
//! directory, no entry.

mod common;

use common::World;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use ultar_launcher::error::{LaunchError, PackageError};

/// Bytes that do not compress: the package is as large as its files.
fn noise(len: usize, mut seed: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u8
        })
        .collect()
}

/// A store package `store.big` whose payload holds a program and `blob` bytes of noise.
fn big_package(world: &World, version: &str, blob: usize, key: Option<&str>) -> String {
    let src = world.path(&format!("big-{version}"));
    std::fs::create_dir_all(src.join("bin")).unwrap();
    std::fs::write(src.join("bin/app"), b"#!/bin/sh\n").unwrap();
    std::fs::set_permissions(src.join("bin/app"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(src.join("engine.bin"), noise(blob, 42)).unwrap();
    std::fs::write(src.join("version"), version).unwrap();
    let text = format!(
        "id = \"store.big\"\nversion = \"{version}\"\nkind = \"native\"\n\
         name = \"app.big.name\"\nexec = \"/app/bin/app\"\n"
    );
    let name = format!("big-{version}");
    let package = match key {
        Some(key) => world.sign_dir_with(&name, &text, &src, key),
        None => world.sign_dir(&name, &text, &src, false),
    };
    std::fs::remove_dir_all(&src).unwrap();
    package
}

/// The names below `dir` (none if it does not exist).
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn refused(result: Result<impl std::fmt::Debug, LaunchError>) {
    match result {
        Err(LaunchError::Package(PackageError::Signature)) => {}
        other => panic!("not refused by its signature: {other:?}"),
    }
}

#[test]
fn a_package_of_many_pieces_installs_from_its_file() {
    let mut world = World::new("big-install");
    let launcher = world.open(&world.config_text(&["ids", "cell", "groups", "net"], None));
    // 2 MiB that do not compress: more than thirty pieces of 64 KiB
    let package = big_package(&world, "1.0", 2 << 20, None);
    assert!(std::fs::metadata(&package).unwrap().len() > 2 << 20);
    let reply = launcher.install(&package).unwrap();
    assert_eq!(
        (reply.app.as_str(), reply.profile.as_str()),
        ("store.big", "app.standard")
    );
    assert_eq!(names(&world.path("programs")), ["store.big"]);
    let app = world.path("programs/store.big");
    assert_eq!(
        std::fs::read(app.join("engine.bin")).unwrap(),
        noise(2 << 20, 42)
    );
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;
    assert_eq!((mode(&app), mode(&app.join("bin/app"))), (0o755, 0o755));
}

#[test]
fn a_changed_cut_or_foreign_large_package_leaves_nothing() {
    let mut world = World::new("big-refused");
    let launcher = world.open(&world.config_text(&["ids", "cell", "groups", "net"], None));
    let good = std::fs::read(big_package(&world, "1.0", 1 << 20, None)).unwrap();
    let bad = world.path("bad.uap");
    let nothing = |what: &str| {
        assert!(
            names(&world.path("programs")).is_empty(),
            "{what}: programs"
        );
        assert!(
            names(&world.path("state/manifests")).is_empty(),
            "{what}: manifest"
        );
        assert!(
            world.launcher.as_ref().unwrap().list().is_empty(),
            "{what}: listed"
        );
    };
    // one byte of the payload changed
    let mut flipped = good.clone();
    flipped[good.len() / 2] ^= 0x40;
    std::fs::write(&bad, &flipped).unwrap();
    refused(launcher.install(&bad.display().to_string()));
    nothing("one byte changed");
    // cut in the payload, and cut before the signature
    for keep in [good.len() / 2, good.len() - 2048] {
        std::fs::write(&bad, &good[..keep]).unwrap();
        refused(launcher.install(&bad.display().to_string()));
        nothing("cut short");
    }
    // signed by a key the device does not know
    let stranger = ultar_pkg::keygen().0;
    refused(launcher.install(&big_package(&world, "1.1", 1 << 20, Some(&stranger))));
    nothing("foreign key");
}

#[test]
fn a_refused_large_update_keeps_the_installed_version_whole() {
    let mut world = World::new("big-update");
    let launcher = world.open(&world.config_text(&["ids", "cell", "groups", "net"], None));
    launcher
        .install(&big_package(&world, "1.0", 1 << 20, None))
        .unwrap();
    let update = big_package(&world, "2.0", 1 << 20, None);
    let mut bytes = std::fs::read(&update).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    std::fs::write(&update, &bytes).unwrap();
    refused(launcher.install(&update));
    assert_eq!(names(&world.path("programs")), ["store.big"]);
    let version = world.path("programs/store.big/version");
    assert_eq!(std::fs::read_to_string(version).unwrap(), "1.0");
    // the untouched update goes in
    bytes[middle] ^= 1;
    std::fs::write(&update, &bytes).unwrap();
    launcher.install(&update).unwrap();
    // the version before stays as the one to go back to (OFFEN-PLAN 2.13)
    assert_eq!(
        names(&world.path("programs")),
        [".prev-store.big", "store.big"]
    );
    let version = world.path("programs/store.big/version");
    assert_eq!(std::fs::read_to_string(version).unwrap(), "2.0");
}

/// Set for the installing process of [`a_package_above_the_memory_group_needs_little_memory`].
const MEMORY_WORLD: &str = "ULTAR_BIG_WORLD";
/// Most that process may ever hold, its program and the libraries included.
const MEMORY_BOUND_KIB: u64 = 32 << 10;

/// Installs the package in the world another process made, then says its own largest size so far.
fn install_measured(dir: &Path) {
    let mut world = World::made_in(dir);
    let launcher = world.open(&world.config_text(&["ids", "cell", "groups", "net"], None));
    let package = world.path("big.uap").display().to_string();
    assert_eq!(launcher.install(&package).unwrap().app, "big.pack");
    let blob = std::fs::metadata(world.path("programs/big.pack/engine.bin")).unwrap();
    assert_eq!(blob.len(), 72 << 20);
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let peak = status.lines().find(|l| l.starts_with("VmHWM:"));
    println!("\n{}", peak.unwrap_or("VmHWM: not said"));
}

/// OFFEN-PLAN 2.4: a package of 72 MiB, more than the launcher's whole memory group (64 MiB), is
/// installed by a process that never holds more than half of that group. (The payload is stored
/// without compression: large, and quick to make.)
#[test]
fn a_package_above_the_memory_group_needs_little_memory() {
    if let Some(dir) = std::env::var_os(MEMORY_WORLD) {
        return install_measured(Path::new(&dir));
    }
    let world = World::new("big-memory");
    let key = world.another_key("keys", "big");
    let stored = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::none());
    let mut tb = tar::Builder::new(stored);
    for (name, bytes, mode) in [
        ("bin/app", b"#!/bin/sh\n".to_vec(), 0o755),
        ("engine.bin", vec![7; 72 << 20], 0o644),
    ] {
        let mut h = tar::Header::new_gnu();
        h.set_size(bytes.len() as u64);
        h.set_mode(mode);
        tb.append_data(&mut h, name, bytes.as_slice()).unwrap();
    }
    let payload = tb.into_inner().unwrap().finish().unwrap();
    let manifest = b"id = \"big.pack\"\nversion = \"1.0\"\nkind = \"native\"\n\
                     name = \"app.big.name\"\nexec = \"/app/bin/app\"\n";
    let uap = world.path("big.uap");
    ultar_pkg::sign_payload(manifest, &payload, &uap, &key).unwrap();
    let run = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--nocapture"])
        .arg("a_package_above_the_memory_group_needs_little_memory")
        .env(MEMORY_WORLD, &world.dir)
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    let said = String::from_utf8_lossy(&run.stdout);
    let peak = said.lines().find_map(|l| l.strip_prefix("VmHWM:")).unwrap();
    let first = peak.split_whitespace().next().unwrap_or_default();
    let Ok(peak) = first.parse::<u64>() else {
        eprintln!("NICHT GEPRÜFT: dieser Kern nennt keinen Spitzenwert (VmHWM)");
        return;
    };
    println!("package 73728 KiB, peak {peak} KiB");
    assert!(peak < MEMORY_BOUND_KIB, "the installation held {peak} KiB");
}

/// The real size: a package above 64 MiB, the launcher's whole memory group
/// (`rootfs/etc/ultar/services/launcher.toml`). Slow in a test build and needs about
/// 300 MiB of disk for a moment:
///   cargo test -p ultar-launcher --test large_package -- --ignored
#[test]
#[ignore = "builds and installs a package of 72 MiB"]
fn a_package_above_64_mib_installs() {
    let mut world = World::new("big-real");
    let launcher = world.open(&world.config_text(&["ids", "cell", "groups", "net"], None));
    let package = big_package(&world, "1.0", 72 << 20, None);
    assert!(std::fs::metadata(&package).unwrap().len() > 64 << 20);
    launcher.install(&package).unwrap();
    let blob = world.path("programs/store.big/engine.bin");
    assert_eq!(std::fs::read(blob).unwrap(), noise(72 << 20, 42));
}
