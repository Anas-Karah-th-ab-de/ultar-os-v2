//! A whole pack end to end on the file system: cut, sign, find on a stick, install, resume
//! after an interruption, refuse damaged parts and foreign signatures.

use ed25519_dalek::SigningKey;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use ultar_modelpack::manifest::{Manifest, MIN_PART, SUFFIX};
use ultar_modelpack::source::{find, FolderSource, Source};
use ultar_modelpack::store::Store;
use ultar_modelpack::Error;

const PART: u64 = MIN_PART;

fn key_dir(root: &Path, key: &SigningKey) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = root.join("keys");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let f = dir.join("store.ed25519");
    std::fs::write(&f, hex::encode(key.verifying_key().to_bytes()) + "\n").unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
    dir
}

/// Bytes that differ per position (so a swapped part is noticed).
fn data(len: u64, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed) ^ ((i >> 20) as u8))
        .collect()
}

/// Writes the parts of `bytes` into `dir`, answers the [[file]] table.
fn file_entry(dir: &Path, role: &str, name: &str, bytes: &[u8]) -> String {
    let mut parts = Vec::new();
    for chunk in bytes.chunks(PART as usize) {
        let sha = hex::encode(Sha256::digest(chunk));
        std::fs::write(dir.join(&sha), chunk).unwrap();
        parts.push(format!("\"{sha}\""));
    }
    format!(
        "\n[[file]]\nrole = \"{role}\"\nname = \"{name}\"\nsize = {}\nsha256 = \"{}\"\nlicence = \"MIT\"\nparts = [{}]\n",
        bytes.len(),
        hex::encode(Sha256::digest(bytes)),
        parts.join(", ")
    )
}

struct Pack {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    stick: PathBuf,
    manifest: PathBuf,
    trusted: PathBuf,
    chat: Vec<u8>,
    stt: Vec<u8>,
}

fn pack() -> Pack {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    let key = SigningKey::from_bytes(&[7u8; 32]);
    let trusted = key_dir(&root, &key);
    let stick = root.join("media/STICK/ultar-models");
    std::fs::create_dir_all(&stick).unwrap();
    let chat = data(PART + 4321, 1);
    let stt = data(1000, 2);
    let mut body = format!(
        "format = \"ultar-modelpack-v1\"\nid = \"klein-test\"\ntier = \"klein\"\nversion = \"2026.12.1\"\npart_size = {PART}\n\n[needs]\nram_mb = 3000\n\n[name]\nar = \"k-ar\"\nen = \"Small\"\n"
    );
    body += &file_entry(&stick, "chat", "Qwen3-1.7B-Q4_K_M.gguf", &chat);
    body += &file_entry(&stick, "stt", "ggml-base.bin", &stt);
    Manifest::parse(&body).unwrap();
    let manifest = stick.join(format!("klein-test{SUFFIX}"));
    std::fs::write(&manifest, &body).unwrap();
    std::fs::write(
        stick.join(format!("klein-test{SUFFIX}.sig")),
        ultar_modelpack::sign::sign(body.as_bytes(), &key),
    )
    .unwrap();
    Pack {
        _tmp: tmp,
        root,
        stick,
        manifest,
        trusted,
        chat,
        stt,
    }
}

fn load(p: &Pack) -> Manifest {
    ultar_modelpack::sign::load(&p.manifest, &p.trusted)
        .unwrap()
        .0
}

#[test]
fn found_on_the_stick_and_installed() {
    let p = pack();
    let (found, bad) = find(&p.root.join("media"), &p.trusted);
    assert!(bad.is_empty(), "{bad:?}");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].manifest.id, "klein-test");
    let m = &found[0].manifest;
    let store = Store::new(p.root.join("models"));
    assert_eq!(store.missing(m).len(), 3);
    let mut last = (0, 0);
    store
        .fetch(m, &FolderSource(found[0].dir.clone()), &mut |d, t| {
            last = (d, t)
        })
        .unwrap();
    assert_eq!(last.0, last.1, "progress reaches the total");
    store.assemble(m).unwrap();
    let chat = std::fs::read(p.root.join("models/llm/Qwen3-1.7B-Q4_K_M.gguf")).unwrap();
    assert_eq!(chat, p.chat);
    let stt = std::fs::read(p.root.join("models/voice/ggml-base.bin")).unwrap();
    assert_eq!(stt, p.stt);
    assert!(store.installed(m));
    assert!(store.missing(m).is_empty());
    assert!(!p.root.join("models/.staging/klein-test").exists());
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(p.root.join("models/llm/Qwen3-1.7B-Q4_K_M.gguf"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o644, "the model services read it");
}

#[test]
fn an_interrupted_part_resumes_where_it_stopped() {
    let p = pack();
    let m = load(&p);
    let store = Store::new(p.root.join("models"));
    let first = store.missing(&m)[0].clone();
    // half of the first part arrives, then the stick is pulled
    let half = (first.len / 2) as usize;
    let src = FolderSource(p.stick.clone());
    let mut r = src.open(&first.sha256, 0).unwrap().take(half as u64);
    assert!(matches!(
        store.receive(&m, &first, &mut r, &mut |_, _| {}),
        Err(Error::Missing(_))
    ));
    let again = store.missing(&m)[0].clone();
    assert_eq!(again.have, half as u64, "resume point is what arrived");
    store.fetch(&m, &src, &mut |_, _| {}).unwrap();
    store.assemble(&m).unwrap();
    assert_eq!(
        std::fs::read(store.target(&m, 0)).unwrap(),
        p.chat,
        "resumed file is whole"
    );
}

#[test]
fn an_interrupted_assembly_continues_without_receiving_again() {
    let p = pack();
    let m = load(&p);
    let store = Store::new(p.root.join("models"));
    store
        .fetch(&m, &FolderSource(p.stick.clone()), &mut |_, _| {})
        .unwrap();
    // simulate a crash after the first part went into the file and was removed
    let folder = p.root.join("models/llm");
    std::fs::create_dir_all(&folder).unwrap();
    let first = &m.files[0].parts[0];
    let staged = p.root.join("models/.staging/klein-test").join(first);
    std::fs::rename(&staged, folder.join(".Qwen3-1.7B-Q4_K_M.gguf.tmp")).unwrap();
    assert!(
        store.missing(&m).is_empty(),
        "the assembled part is not asked for"
    );
    store.assemble(&m).unwrap();
    assert_eq!(std::fs::read(store.target(&m, 0)).unwrap(), p.chat);
}

#[test]
fn a_damaged_part_is_refused_and_removed() {
    let p = pack();
    let m = load(&p);
    let sha = m.files[1].parts[0].clone();
    std::fs::write(p.stick.join(&sha), data(1000, 9)).unwrap();
    let store = Store::new(p.root.join("models"));
    let r = store.fetch(&m, &FolderSource(p.stick.clone()), &mut |_, _| {});
    assert!(matches!(r, Err(Error::HashMismatch(_))), "{r:?}");
    assert!(!p
        .root
        .join(format!("models/.staging/klein-test/{sha}.partial"))
        .exists());
    assert!(
        store.assemble(&m).is_err(),
        "nothing incomplete is installed"
    );
    assert!(!store.target(&m, 1).exists());
}

#[test]
fn foreign_or_changed_manifests_are_refused() {
    let p = pack();
    // changed body, old signature
    let body = std::fs::read_to_string(&p.manifest).unwrap();
    std::fs::write(&p.manifest, body.replace("ram_mb = 3000", "ram_mb = 300")).unwrap();
    assert_eq!(
        ultar_modelpack::sign::load(&p.manifest, &p.trusted).unwrap_err(),
        Error::UnknownSigner
    );
    // a catalogue signature over the same body is no model pack signature
    std::fs::write(&p.manifest, &body).unwrap();
    let key = SigningKey::from_bytes(&[7u8; 32]);
    std::fs::write(
        format!("{}.sig", p.manifest.display()),
        ultar_catalog::sign::sign_catalog(body.as_bytes(), &key),
    )
    .unwrap();
    assert_eq!(
        ultar_modelpack::sign::load(&p.manifest, &p.trusted).unwrap_err(),
        Error::UnknownSigner
    );
    // another key
    let other = SigningKey::from_bytes(&[8u8; 32]);
    std::fs::write(
        format!("{}.sig", p.manifest.display()),
        ultar_modelpack::sign::sign(body.as_bytes(), &other),
    )
    .unwrap();
    let (found, bad) = find(&p.root.join("media"), &p.trusted);
    assert!(found.is_empty());
    assert_eq!(bad.len(), 1);
}

/// OFFEN-PLAN 5.14a: removing an installed pack takes its files, their marks and its line in
/// the record; files another installed pack lists stay; a pack that is not installed, or a
/// name that is no plain name, removes nothing.
#[test]
fn removing_a_pack_takes_its_own_files_and_leaves_shared_ones() {
    let p = pack();
    let m = load(&p);
    let store = Store::new(p.root.join("models"));
    let src = FolderSource(p.stick.clone());
    store.fetch(&m, &src, &mut |_, _| {}).unwrap();
    store.assemble(&m).unwrap();
    assert!(store.installed(&m));
    let files: Vec<std::path::PathBuf> = (0..m.files.len()).map(|i| store.target(&m, i)).collect();
    assert!(files.iter().all(|f| f.is_file()));
    assert!(store.installed_bytes(&m.id) > 0);
    let kept = store.record().remove(0);
    assert_eq!((&kept.names, kept.size), (&m.name, m.total_size()));
    assert_eq!((kept.tier.as_str(), kept.licence), ("klein", m.licences()));
    assert_eq!(kept.ram_mb, m.needs.ram_mb);
    // a second pack (by hand in the record) that shares the first file
    let record = p.root.join("models/installed.toml");
    let text = std::fs::read_to_string(&record).unwrap();
    let first = format!("{}/{}", m.files[0].role.folder(), m.files[0].name);
    let shared = format!("{text}\n[other]\nversion = \"1\"\nfiles = [\"{first}\"]\n");
    std::fs::write(&record, shared).unwrap();
    assert!(!store.remove("nothing-here").unwrap());
    assert!(!store.remove("../models").unwrap());
    assert!(store.remove(&m.id).unwrap());
    assert!(!store.installed(&m));
    assert!(files[0].is_file(), "shared with the other pack");
    for f in &files[1..] {
        assert!(!f.exists(), "{}", f.display());
    }
    let left = store.record();
    assert_eq!(left.len(), 1);
    assert_eq!((left[0].id.as_str(), left[0].names.len()), ("other", 0));
    // the other pack goes too: now the shared file goes
    assert!(store.remove("other").unwrap());
    assert!(!files[0].exists());
    assert!(store.record().is_empty());
}
