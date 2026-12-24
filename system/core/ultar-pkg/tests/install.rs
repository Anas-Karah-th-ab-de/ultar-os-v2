//! Signature gate of `.uap` packages: only packages signed by a trusted key are installed.

use std::path::{Path, PathBuf};

struct Env {
    dir: tempfile::TempDir,
    private_key: String,
}

fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let (private_key, public_key) = ultar_pkg::keygen();
    std::fs::create_dir_all(dir.path().join("trusted")).unwrap();
    std::fs::write(dir.path().join("trusted/publisher.ed25519"), public_key).unwrap();
    Env { dir, private_key }
}

fn build(e: &Env, id: &str, key: &str) -> PathBuf {
    build_kind(e, id, key, "data")
}

fn build_kind(e: &Env, id: &str, key: &str, kind: &str) -> PathBuf {
    let src = e.dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("hello.txt"), b"hello app").unwrap();
    let manifest = e.dir.path().join("manifest.toml");
    let text = format!("id = \"{id}\"\nname = \"Test\"\nversion = \"1.0.0\"\nkind = \"{kind}\"\npermissions = [\"network\"]\n");
    std::fs::write(&manifest, text).unwrap();
    let out = e.dir.path().join("out.uap");
    ultar_pkg::pack_and_sign(&manifest, &src, &out, key).unwrap();
    out
}

fn trusted(e: &Env) -> PathBuf {
    e.dir.path().join("trusted")
}

fn is_empty_or_missing(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|mut d| d.next().is_none())
        .unwrap_or(true)
}

#[test]
fn trusted_package_installs_under_the_given_root() {
    let e = env();
    let uap = build(&e, "com.example.app", &e.private_key);
    let root = e.dir.path().join("root");
    let m = ultar_pkg::install_at(&uap, &trusted(&e), &root).unwrap();
    assert_eq!(
        (m.id.as_str(), m.version.as_str()),
        ("com.example.app", "1.0.0")
    );
    assert_eq!(m.permissions, vec!["network"]);
    let file = root.join("data/ultar/apps/com.example.app/hello.txt");
    assert_eq!(std::fs::read(file).unwrap(), b"hello app");
    assert!(root
        .join("data/ultar/installed/com.example.app.toml")
        .exists());
    assert_eq!(
        ultar_pkg::verify(&uap, &trusted(&e)).unwrap().id,
        "com.example.app"
    );
    assert_eq!(ultar_pkg::info(&uap).unwrap().name, "Test");
}

#[test]
fn a_language_pack_is_unpacked_into_its_locale_folder() {
    let e = env();
    let uap = build_kind(&e, "fa", &e.private_key, "locale");
    let root = e.dir.path().join("root");
    ultar_pkg::install_at(&uap, &trusted(&e), &root).unwrap();
    let file = root.join(ultar_pkg::LOCALE_DIR).join("fa/hello.txt");
    assert_eq!(std::fs::read(file).unwrap(), b"hello app");
    let (other_private, _) = ultar_pkg::keygen();
    let unsigned = build_kind(&e, "tr", &other_private, "locale");
    assert!(ultar_pkg::install_at(&unsigned, &trusted(&e), &root).is_err());
    assert!(!root.join(ultar_pkg::LOCALE_DIR).join("tr").exists());
}

#[test]
fn a_font_pack_is_unpacked_into_the_folder_of_its_script() {
    let e = env();
    let uap = build_kind(&e, "Hebr", &e.private_key, "font");
    let root = e.dir.path().join("root");
    ultar_pkg::install_at(&uap, &trusted(&e), &root).unwrap();
    let file = root.join(ultar_pkg::FONT_DIR).join("Hebr/hello.txt");
    assert_eq!(std::fs::read(file).unwrap(), b"hello app");
    // an id that is not a script code never becomes a folder
    let odd = build_kind(&e, "hebrew", &e.private_key, "font");
    assert!(ultar_pkg::install_at(&odd, &trusted(&e), &root).is_err());
    assert!(!root.join(ultar_pkg::FONT_DIR).join("hebrew").exists());
}

#[test]
fn package_signed_with_an_unknown_key_is_rejected_and_nothing_is_written() {
    let e = env();
    let (other_private, _) = ultar_pkg::keygen();
    let uap = build(&e, "com.example.app", &other_private);
    let root = e.dir.path().join("root");
    assert!(ultar_pkg::install_at(&uap, &trusted(&e), &root).is_err());
    assert!(ultar_pkg::verify(&uap, &trusted(&e)).is_err());
    assert!(is_empty_or_missing(&root));
}

#[test]
fn tampered_package_is_rejected() {
    let e = env();
    let uap = build(&e, "com.example.app", &e.private_key);
    let mut bytes = std::fs::read(&uap).unwrap();
    let pos = bytes.windows(4).position(|w| w == b"1.0.").unwrap();
    bytes[pos] = b'9';
    std::fs::write(&uap, &bytes).unwrap();
    let root = e.dir.path().join("root");
    assert!(ultar_pkg::install_at(&uap, &trusted(&e), &root).is_err());
    assert!(is_empty_or_missing(&root));
}

#[test]
fn no_trusted_keys_means_no_installation() {
    let e = env();
    let uap = build(&e, "com.example.app", &e.private_key);
    let empty = e.dir.path().join("no-keys");
    std::fs::create_dir_all(&empty).unwrap();
    let root = e.dir.path().join("root");
    assert!(ultar_pkg::install_at(&uap, &empty, &root).is_err());
    assert!(ultar_pkg::install_at(&uap, &e.dir.path().join("absent"), &root).is_err());
    assert!(is_empty_or_missing(&root));
}

#[test]
fn garbage_files_and_path_like_ids_are_rejected() {
    let e = env();
    let garbage = e.dir.path().join("garbage.uap");
    std::fs::write(&garbage, b"this is not a tar archive at all").unwrap();
    let root = e.dir.path().join("root");
    assert!(ultar_pkg::install_at(&garbage, &trusted(&e), &root).is_err());
    assert!(ultar_pkg::install_at(&e.dir.path().join("missing.uap"), &trusted(&e), &root).is_err());

    // Even a correctly signed package may not choose a directory outside the app area.
    let evil = build(&e, "../../outside", &e.private_key);
    assert!(ultar_pkg::install_at(&evil, &trusted(&e), &root).is_err());
    assert!(is_empty_or_missing(&root));
    assert!(!e.dir.path().join("outside").exists());

    for good in ["com.kmcc.pos", "a", "app_1-2"] {
        assert!(ultar_pkg::valid_id(good), "{good}");
    }
    for bad in ["", "..", "a/b", "../x", ".hidden", "a b"] {
        assert!(!ultar_pkg::valid_id(bad), "{bad}");
    }
}

/// A manifest after `docs/referenz/APP-REGELN.md` §3 (`[permissions]` as a table, `[limits]`) can be
/// packed and signed, and the launcher gets exactly the signed bytes back.
#[test]
fn app_rules_manifest_is_signed_and_its_bytes_come_back_verified() {
    let e = env();
    let src = e.dir.path().join("src2");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.txt"), b"x").unwrap();
    let manifest = e.dir.path().join("rules.toml");
    let text =
        "id = \"camera\"\nname = \"app.camera.name\"\nversion = \"1.4.0\"\nkind = \"native\"\n\
                exec = \"/usr/lib/ultar/apps/camera/camera\"\n\n[permissions]\nnetwork = \"none\"\n\
                background = false\nui = [\"ui.capture\"]\n\n[limits]\nmemory_mb = 120\n";
    std::fs::write(&manifest, text).unwrap();
    let out = e.dir.path().join("rules.uap");
    ultar_pkg::pack_and_sign(&manifest, &src, &out, &e.private_key).unwrap();
    let bytes = ultar_pkg::verify_manifest_bytes(&out, &trusted(&e)).unwrap();
    assert_eq!(bytes, text.as_bytes());
    let legacy = ultar_pkg::verify(&out, &trusted(&e)).unwrap();
    assert_eq!(legacy.id, "camera");
    assert!(legacy.permissions.is_empty());
    let (other, _) = ultar_pkg::keygen();
    let forged = e.dir.path().join("forged.uap");
    ultar_pkg::pack_and_sign(&manifest, &src, &forged, &other).unwrap();
    assert!(ultar_pkg::verify_manifest_bytes(&forged, &trusted(&e)).is_err());
    // the verifying key is named: its id and the name of its file
    let signed = ultar_pkg::verify_signed(&out, &trusted(&e)).unwrap();
    assert_eq!(signed.bytes, text.as_bytes());
    assert_eq!(signed.key_name, "publisher");
    assert_eq!(signed.key_id.len(), 16);
    assert!(ultar_pkg::verify_signed(&forged, &trusted(&e)).is_err());
}

/// OFFEN-PLAN 2.4 (b): checking a package goes through the piece-by-piece reader (the payload
/// is never held in memory) – which also refuses a file that names a member twice. Counter-
/// check: the same members once are accepted, by `verify` and by `install_at` alike.
#[test]
fn verify_reads_in_pieces_and_refuses_a_member_twice() {
    let e = env();
    let good = build(&e, "com.example.app", &e.private_key);
    assert!(ultar_pkg::verify(&good, &trusted(&e)).is_ok());
    // the members of the good package, with the manifest once more at the end
    let mut members = Vec::new();
    let mut archive = tar::Archive::new(std::fs::File::open(&good).unwrap());
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        let name = entry.path().unwrap().to_string_lossy().into_owned();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        members.push((name, bytes));
    }
    let manifest = members
        .iter()
        .find(|(n, _)| n == ultar_pkg::M_MANIFEST)
        .cloned()
        .unwrap();
    members.push(manifest);
    let twice = e.dir.path().join("twice.uap");
    let mut builder = tar::Builder::new(std::fs::File::create(&twice).unwrap());
    for (name, bytes) in &members {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, name, bytes.as_slice())
            .unwrap();
    }
    builder.into_inner().unwrap();
    let refused = ultar_pkg::verify(&twice, &trusted(&e)).unwrap_err();
    assert!(refused.contains("twice"), "{refused}");
    let root = e.dir.path().join("root-twice");
    assert!(ultar_pkg::install_at(&good, &trusted(&e), &root).is_ok());
}
