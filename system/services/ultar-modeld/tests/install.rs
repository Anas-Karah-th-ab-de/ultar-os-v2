//! The service's way end to end on the file system, without the bus: a signed pack on a
//! "stick", the look at the drives (fit, order), the installation job with its progress, the
//! installed pack in the next look, a damaged part that is never installed, a foreign key.

use ed25519_dalek::SigningKey;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use ultar_bus::messages::model::{Failure, Fit, Phase};
use ultar_modeld::job::{self, Progress, Shared};
use ultar_modeld::packs::look;
use ultar_modelpack::manifest::{MIN_PART, SUFFIX};
use ultar_modelpack::store::Store;
use ultar_modelpack::{Device, Gpu};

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

fn data(len: u64, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed) ^ ((i >> 20) as u8))
        .collect()
}

/// A signed pack `id` with one chat model of `len` bytes on the stick below `root`.
fn stick_pack(root: &Path, key: &SigningKey, id: &str, len: u64) -> (PathBuf, Vec<u8>) {
    let stick = root.join("media/usb0-2048/ultar-models");
    std::fs::create_dir_all(&stick).unwrap();
    let chat = data(len, id.len() as u8);
    let mut parts = Vec::new();
    for chunk in chat.chunks(MIN_PART as usize) {
        let sha = hex::encode(Sha256::digest(chunk));
        std::fs::write(stick.join(&sha), chunk).unwrap();
        parts.push(format!("\"{sha}\""));
    }
    let body = format!(
        "format = \"ultar-modelpack-v1\"\nid = \"{id}\"\ntier = \"klein\"\nversion = \"2026.12.15\"\npart_size = {MIN_PART}\n\n[needs]\nram_mb = 3000\n\n[name]\nar = \"m\"\nen = \"Model {id}\"\n\n[[file]]\nrole = \"chat\"\nname = \"{id}.gguf\"\nsize = {len}\nsha256 = \"{}\"\nlicence = \"Apache-2.0\"\nparts = [{}]\n",
        hex::encode(Sha256::digest(&chat)),
        parts.join(", ")
    );
    std::fs::write(stick.join(format!("{id}{SUFFIX}")), &body).unwrap();
    let sig = ultar_modelpack::sign::sign(body.as_bytes(), key);
    std::fs::write(stick.join(format!("{id}{SUFFIX}.sig")), sig).unwrap();
    (stick, chat)
}

fn device() -> Device {
    Device {
        ram_mb: 96_000,
        gpu: Gpu::None,
        free: 1 << 40,
    }
}

#[test]
fn a_signed_pack_on_a_stick_is_offered_installed_and_then_shown_as_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let key = SigningKey::from_bytes(&[7u8; 32]);
    let trusted = key_dir(tmp.path(), &key);
    let (_, chat) = stick_pack(tmp.path(), &key, "klein-a", MIN_PART + 4321);
    let store = Store::new(tmp.path().join("models"));
    let media = tmp.path().join("media");

    let first = look(&media, &trusted, &store, &device());
    assert_eq!(first.packs.len(), 1);
    assert_eq!(first.packs[0].fit, Fit::Best);
    assert!(!first.packs[0].installed);
    assert_eq!(first.packs[0].name, "Model klein-a");
    assert_eq!(first.packs[0].licence, "Apache-2.0");

    let shared = Shared::default();
    job::install(&first.found[0], &store, &shared).unwrap();
    let p: Progress = *shared.lock().unwrap();
    assert_eq!(p.phase, Phase::Assembling);
    assert_eq!(p.done, p.total);
    let installed = std::fs::read(tmp.path().join("models/llm/klein-a.gguf")).unwrap();
    assert_eq!(installed, chat);

    let after = look(&media, &trusted, &store, &device());
    assert!(after.packs[0].installed);
}

#[test]
fn a_damaged_part_is_never_installed_and_the_job_says_why() {
    let tmp = tempfile::tempdir().unwrap();
    let key = SigningKey::from_bytes(&[9u8; 32]);
    let trusted = key_dir(tmp.path(), &key);
    let (stick, _) = stick_pack(tmp.path(), &key, "klein-b", 1000);
    // the part swapped for other bytes under the same name
    let part = std::fs::read_dir(&stick)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.file_name().unwrap().len() == 64)
        .unwrap();
    std::fs::write(&part, data(1000, 99)).unwrap();
    let store = Store::new(tmp.path().join("models"));
    let found = look(&tmp.path().join("media"), &trusted, &store, &device()).found;

    let shared = Shared::default();
    job::start(found[0].clone(), store, shared.clone()).unwrap();
    let mut p = Progress::default();
    for _ in 0..200 {
        p = *shared.lock().unwrap();
        if p.phase == Phase::Failed || p.phase == Phase::Done {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(p.phase, Phase::Failed);
    assert_eq!(p.failure, Failure::Checksum);
    assert!(!tmp.path().join("models/llm/klein-b.gguf").exists());
}

#[test]
fn a_pack_signed_by_another_key_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let trusted = key_dir(tmp.path(), &SigningKey::from_bytes(&[1u8; 32]));
    stick_pack(
        tmp.path(),
        &SigningKey::from_bytes(&[2u8; 32]),
        "klein-c",
        1000,
    );
    let store = Store::new(tmp.path().join("models"));
    let seen = look(&tmp.path().join("media"), &trusted, &store, &device());
    assert!(seen.packs.is_empty());
    assert_eq!(seen.refused, 1);
}

/// OFFEN-PLAN 5.14a: the service removes an installed pack only after an administrator said yes
/// in the system dialog (pack and size named), then shows it as no longer installed; a no
/// removes nothing, an unknown pack is refused without a question.
#[test]
fn an_installed_pack_is_removed_only_after_the_administrator_said_yes() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use ultar_bus::messages::model::{ModelState, Refusal, Remove, CONFIRM_REMOVE};
    use ultar_bus::messages::sysdialog::{AuthResult, Authenticate};
    use ultar_svckit::testkit::{dialog_answer, wait_until, World, WAIT};

    let tmp = tempfile::tempdir().unwrap();
    let key = SigningKey::from_bytes(&[5u8; 32]);
    let trusted = key_dir(tmp.path(), &key);
    let (stick, chat) = stick_pack(tmp.path(), &key, "klein-r", MIN_PART + 99);
    let store = Store::new(tmp.path().join("models"));
    let media = tmp.path().join("media");
    let first = look(&media, &trusted, &store, &device());
    job::install(&first.found[0], &store, &Shared::default()).unwrap();
    let file = tmp.path().join("models/llm/klein-r.gguf");
    assert_eq!(std::fs::read(&file).unwrap(), chat);
    // the stick is gone: the pack is listed as installed only
    std::fs::remove_dir_all(stick).unwrap();

    let policy = r#"
[[rule]]
identity = "system.modeld"
register = ["model"]
publish = ["model.state"]
call = ["sysdialog.authenticate"]

[[rule]]
identity = "system.stand_in"
register = ["sysdialog"]

[[rule]]
identity = "app.settings"
call = ["model.remove", "model.scan"]
subscribe = ["model.state"]
"#;
    let world = World::new(
        "modeld-remove",
        policy,
        &["system.modeld", "system.stand_in", "app.settings"],
    );
    let yes = Arc::new(AtomicBool::new(false));
    let asked: Arc<Mutex<Vec<Authenticate>>> = Arc::default();
    let (answer, seen) = (yes.clone(), asked.clone());
    world.serve("system.stand_in", "sysdialog", move |request| {
        if let Ok(ask) = request.decode::<Authenticate>() {
            seen.lock().unwrap().push(ask.clone());
            let result = if answer.load(Ordering::SeqCst) {
                AuthResult::Authorized
            } else {
                AuthResult::Cancelled
            };
            let _ = request.reply(&dialog_answer(&ask, result));
        }
    });
    let models = tmp.path().join("models");
    let _daemon = world.spawn(
        env!("CARGO_BIN_EXE_ultar-modeld"),
        "system.modeld",
        &[
            "--media",
            media.to_str().unwrap(),
            "--trusted",
            trusted.to_str().unwrap(),
            "--models",
            models.to_str().unwrap(),
        ],
    );
    let settings = world.client("app.settings");
    let states = settings.subscribe::<ModelState>().unwrap();
    let installed =
        |state: &ModelState| state.packs.iter().any(|p| p.id == "klein-r" && p.installed);
    let mut last = ModelState::default();
    let mut until = |what: &str, wanted: &dyn Fn(&ModelState) -> bool| {
        let reached = wait_until(WAIT, || {
            while let Ok(state) = states.recv_timeout(Duration::from_millis(50)) {
                last = state;
            }
            wanted(&last)
        });
        assert!(reached, "{what}: {last:?}");
    };
    until("installed", &installed);
    let remove = |id: &str| {
        let mut reply = None;
        wait_until(WAIT, || {
            reply = settings.call(&Remove { id: id.into() }, WAIT).ok();
            reply.is_some()
        });
        reply.unwrap()
    };
    // unknown: refused, nobody asked
    let unknown = remove("klein-x");
    assert_eq!((unknown.ok, unknown.refusal), (false, Refusal::Unknown));
    assert!(asked.lock().unwrap().is_empty());
    // the administrator says no: nothing goes
    assert!(remove("klein-r").ok);
    until("declined", &|s: &ModelState| s.failure == Failure::Declined);
    assert!(file.exists());
    {
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 1);
        let action = &asked[0].action;
        assert_eq!(action.key, CONFIRM_REMOVE);
        let words = format!("{:?}", action.args);
        assert!(
            words.contains("Model klein-r") || words.contains("klein-r"),
            "{words}"
        );
        assert!(words.contains("GB"), "{words}");
    }
    // yes: the file and its line in the record go, the state says so
    yes.store(true, Ordering::SeqCst);
    assert!(remove("klein-r").ok);
    until("removed", &|s: &ModelState| {
        !installed(s) && s.phase == Phase::Idle
    });
    assert!(!file.exists());
    assert!(store.record().is_empty());
    assert_eq!(asked.lock().unwrap().len(), 2);
}
