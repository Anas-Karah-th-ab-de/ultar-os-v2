//! The installer's choice at the first start (OFFEN-PLAN 5.14c) with the service running: the pack
//! comes from the stick without a question, a device switched off in the middle goes on at its next
//! start, and a damaged pack is tried once.

mod common;

use common::{data, key_dir, stick_pack};
use ed25519_dalek::SigningKey;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::model::{Failure, ModelState, Phase};
use ultar_bus::TypedSubscription;
use ultar_modeld::choice::{taken, DONE, FAILED};
use ultar_modeld::service::{ModelD, Paths};
use ultar_modelpack::manifest::MIN_PART;
use ultar_service::log::Logger;
use ultar_service::{Lifecycle, Secret, StopCause};
use ultar_svckit::testkit::{wait_until, World, WAIT};
use ultar_svckit::{serve, CommonArgs};

const POLICY: &str = r#"
[[rule]]
identity = "system.modeld"
register = ["model"]
publish = ["model.state"]

[[rule]]
identity = "app.settings"
subscribe = ["model.state"]
"#;

/// A stick with the pack "klein-c" of `len` bytes, and the installer's record that asks for it.
struct Installed {
    root: tempfile::TempDir,
    stick: PathBuf,
    model: Vec<u8>,
    paths: Paths,
}

fn installed(len: u64) -> Installed {
    let root = tempfile::tempdir().unwrap();
    let key = SigningKey::from_bytes(&[4u8; 32]);
    let (stick, model) = stick_pack(root.path(), &key, "klein-c", len);
    let selection = root.path().join("selection.toml");
    let record = "[models]\npack = \"klein-c\"\nsource = \"stick\"\n";
    std::fs::write(&selection, record).unwrap();
    let mode = std::fs::Permissions::from_mode(0o644);
    std::fs::set_permissions(&selection, mode).unwrap();
    let paths = Paths {
        media: root.path().join("media"),
        trusted: key_dir(root.path(), &key),
        models: root.path().join("models"),
        selection_owner: std::fs::metadata(&selection).unwrap().uid(),
        selection: Some(selection),
        server: None,
    };
    Installed {
        root,
        stick,
        model,
        paths,
    }
}

/// The service on the bus of `world` until its lifecycle ends.
fn start(world: &World, paths: &Paths) -> (Lifecycle, std::thread::JoinHandle<bool>) {
    let args = CommonArgs {
        bus: world.socket.clone(),
        log_socket: None,
        token_file: None,
        allow_root: true,
        options: BTreeMap::new(),
    };
    let (life, service) = (Lifecycle::new(), ModelD::new(paths.clone()));
    let ends = life.clone();
    let runs = std::thread::spawn(move || {
        let token = Secret::from_bytes(b"system.modeld".to_vec()).ok();
        serve::run(&args, token, &life, &Logger::discard(), &|| {}, service).is_ok()
    });
    (ends, runs)
}

/// A part of 64 MiB is copied and hashed several times, in a debug build on a busy machine.
const LONG: Duration = WAIT.saturating_mul(4);

/// Waits until the state the service tells is the one `wanted`.
fn until(states: &TypedSubscription<ModelState>, wanted: impl Fn(&ModelState) -> bool) {
    let mut last = ModelState::default();
    let reached = wait_until(LONG, || {
        while let Ok(state) = states.recv_timeout(Duration::from_millis(50)) {
            last = state;
        }
        wanted(&last)
    });
    assert!(reached, "{last:?}");
}

/// The word in the mark of the choice, once it is there.
fn mark(models: &Path) -> String {
    assert!(wait_until(WAIT, || taken(models)));
    std::fs::read_to_string(models.join(DONE)).unwrap()
}

#[test]
fn a_device_switched_off_while_copying_goes_on_at_the_next_start() {
    let it = installed(MIN_PART + 4321);
    let (first, second) = it.model.split_at(MIN_PART as usize);
    let named = |part: &[u8]| hex::encode(Sha256::digest(part));
    let staged = it.paths.models.join(".staging/klein-c").join(named(first));
    // the second part comes from a pipe nobody writes into: there the copy stands still
    let (part, kept) = (it.stick.join(named(second)), it.root.path().join("kept"));
    std::fs::rename(&part, &kept).unwrap();
    let mode = rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR;
    rustix::fs::mkfifoat(rustix::fs::CWD, &part, mode).unwrap();
    let who = ["system.modeld", "app.settings"];
    let world = World::new("modeld-choice", POLICY, &who);
    let settings = world.client("app.settings");
    let states = settings.subscribe::<ModelState>().unwrap();
    let (life, runs) = start(&world, &it.paths);
    until(&states, |s| s.phase == Phase::Copying && s.job == "klein-c");
    assert!(wait_until(LONG, || staged.is_file()));
    assert!(!taken(&it.paths.models), "taken before it is there");
    assert!(life.request_stop(StopCause::Request));
    assert!(runs.join().unwrap());
    // (its copy ends with it, as on a device: a pipe cannot be read from the middle)
    drop(std::fs::File::options().write(true).open(&part).unwrap());

    std::fs::rename(&kept, &part).unwrap();
    let (life, runs) = start(&world, &it.paths);
    until(&states, |s| s.packs.iter().any(|p| p.installed));
    assert_eq!(mark(&it.paths.models), "installed");
    let file = it.paths.models.join("llm/klein-c.gguf");
    assert!(std::fs::read(file).unwrap() == it.model);
    assert!(life.request_stop(StopCause::Request));
    assert!(runs.join().unwrap());
}

#[test]
fn a_damaged_pack_is_tried_once_and_the_state_says_why() {
    let it = installed(70_000);
    let part = hex::encode(Sha256::digest(&it.model));
    std::fs::write(it.stick.join(part), data(70_000, 99)).unwrap();
    let who = ["system.modeld", "app.settings"];
    let world = World::new("modeld-damaged", POLICY, &who);
    let settings = world.client("app.settings");
    let states = settings.subscribe::<ModelState>().unwrap();
    let (life, runs) = start(&world, &it.paths);
    until(&states, |s| {
        s.phase == Phase::Failed && s.failure == Failure::Checksum
    });
    assert_eq!(mark(&it.paths.models), FAILED);
    assert!(!it.paths.models.join("llm/klein-c.gguf").exists());
    assert!(life.request_stop(StopCause::Request));
    assert!(runs.join().unwrap());
}
