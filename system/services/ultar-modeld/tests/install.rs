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
        "format = \"ultar-modelpack-v1\"\nid = \"{id}\"\ntier = \"klein\"\nversion = \"2026.12.15\"\npart_size = {MIN_PART}\n\n[needs]\nram_mb = 3000\n\n[name]\nar = \"m\"\nen = \"Model {id}\"\nde = \"Modell {id}\"\n\n[[file]]\nrole = \"chat\"\nname = \"{id}.gguf\"\nsize = {len}\nsha256 = \"{}\"\nlicence = \"Apache-2.0\"\nparts = [{}]\n",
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

    let first = look(&media, &trusted, &store, &device(), &[]);
    assert_eq!(first.packs.len(), 1);
    assert_eq!(first.packs[0].fit, Fit::Best);
    assert!(!first.packs[0].installed);
    let named = |lang: &str| first.packs[0].name_in(lang).to_owned();
    assert_eq!(named("de"), "Modell klein-a");
    assert_eq!(named("fr"), "Model klein-a");
    assert_eq!(first.packs[0].licence, "Apache-2.0");

    let shared = Shared::default();
    job::install(&first.found[0], &store, &shared).unwrap();
    let p: Progress = *shared.lock().unwrap();
    assert_eq!(p.phase, Phase::Assembling);
    assert_eq!(p.done, p.total);
    let installed = std::fs::read(tmp.path().join("models/llm/klein-a.gguf")).unwrap();
    assert_eq!(installed, chat);

    let after = look(&media, &trusted, &store, &device(), &[]);
    assert!(after.packs[0].installed);

    // the stick is gone: the page still says what is installed
    std::fs::remove_dir_all(&media).unwrap();
    let alone = look(&media, &trusted, &store, &device(), &[]).packs;
    let (was, is) = (&after.packs[0], &alone[0]);
    assert_eq!((is.name_in("de"), is.size), ("Modell klein-a", was.size));
    assert_eq!((&is.licence, &is.tier), (&was.licence, &was.tier));
    assert_eq!(is.place, ultar_bus::messages::model::Place::Installed);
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
    let found = look(&tmp.path().join("media"), &trusted, &store, &device(), &[]).found;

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

/// The question before an installation says where the pack lies: on a drive, by its folder – the
/// system's dialog puts the drive's name there (`ultar-dialog-core`, argument `drive`) –, or on
/// the server, by the server's name.
#[test]
fn the_question_tells_a_drive_from_the_server() {
    use ultar_modeld::service::subject;
    let tmp = tempfile::tempdir().unwrap();
    let key = SigningKey::from_bytes(&[6u8; 32]);
    let trusted = key_dir(tmp.path(), &key);
    stick_pack(tmp.path(), &key, "klein-o", 1000);
    let store = Store::new(tmp.path().join("models"));
    let seen = look(&tmp.path().join("media"), &trusted, &store, &device(), &[]);
    let mut found = seen.found[0].clone();
    let whence = subject(&found, "en").args.pop().unwrap();
    assert_eq!(whence, ("drive".to_owned(), "usb0-2048".to_owned()));
    found.server = Some("https://modelle.example/".to_owned());
    let whence = subject(&found, "en").args.pop().unwrap();
    assert_eq!(whence, ("server".to_owned(), "modelle.example".to_owned()));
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
    let seen = look(&tmp.path().join("media"), &trusted, &store, &device(), &[]);
    assert!(seen.packs.is_empty());
    assert_eq!(seen.refused, 1);
}

const REMOVE_POLICY: &str = r#"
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

type Asked = std::sync::Arc<std::sync::Mutex<Vec<ultar_bus::messages::sysdialog::Authenticate>>>;

/// The system dialog: answers yes while `yes` is set, keeps every question.
fn dialog(
    world: &ultar_svckit::testkit::World,
    yes: &std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Asked {
    use std::sync::atomic::Ordering;
    use ultar_bus::messages::sysdialog::{AuthResult, Authenticate};
    let asked = Asked::default();
    let (answer, seen) = (yes.clone(), asked.clone());
    world.serve("system.stand_in", "sysdialog", move |request| {
        if let Ok(ask) = request.decode::<Authenticate>() {
            seen.lock().unwrap().push(ask.clone());
            let result = if answer.load(Ordering::SeqCst) {
                AuthResult::Authorized
            } else {
                AuthResult::Cancelled
            };
            let reply = ultar_svckit::testkit::dialog_answer(&ask, result);
            let _ = request.reply(&reply);
        }
    });
    asked
}

/// A pack installed below `root` from a stick that is gone again: (key folder, model file).
fn installed_pack(root: &Path) -> (PathBuf, PathBuf) {
    let key = SigningKey::from_bytes(&[5u8; 32]);
    let trusted = key_dir(root, &key);
    let (stick, chat) = stick_pack(root, &key, "klein-r", MIN_PART + 99);
    let store = Store::new(root.join("models"));
    let first = look(&root.join("media"), &trusted, &store, &device(), &[]);
    job::install(&first.found[0], &store, &Shared::default()).unwrap();
    let file = root.join("models/llm/klein-r.gguf");
    assert_eq!(std::fs::read(&file).unwrap(), chat);
    std::fs::remove_dir_all(stick).unwrap();
    (trusted, file)
}

/// `model.remove` from Settings (asked again while the service is not up yet).
fn remove_call(settings: &ultar_bus::Client, id: &str) -> ultar_bus::messages::model::Started {
    use ultar_svckit::testkit::{wait_until, WAIT};
    let mut reply = None;
    let call = ultar_bus::messages::model::Remove {
        id: id.into(),
        lang: "de".into(),
    };
    wait_until(WAIT, || {
        reply = settings.call(&call, WAIT).ok();
        reply.is_some()
    });
    reply.unwrap()
}

/// OFFEN-PLAN 5.14a: the service removes an installed pack only after an administrator said yes
/// in the system dialog (which names the pack in the language of the one who asked, and its
/// size), then shows it as no longer installed; a no removes nothing, an unknown pack is refused
/// without a question.
#[test]
fn an_installed_pack_is_removed_only_after_the_administrator_said_yes() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use ultar_bus::messages::model::{ModelState, Refusal, CONFIRM_REMOVE};
    use ultar_svckit::testkit::{wait_until, World, WAIT};

    let tmp = tempfile::tempdir().unwrap();
    let (trusted, file) = installed_pack(tmp.path());
    let world = World::new(
        "modeld-remove",
        REMOVE_POLICY,
        &["system.modeld", "system.stand_in", "app.settings"],
    );
    let yes = std::sync::Arc::new(AtomicBool::new(false));
    let asked = dialog(&world, &yes);
    let (media, models) = (tmp.path().join("media"), tmp.path().join("models"));
    let path = |p: &Path| p.to_str().unwrap().to_owned();
    let args = [
        "--media",
        &path(&media),
        "--trusted",
        &path(&trusted),
        "--models",
        &path(&models),
    ];
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-modeld"), "system.modeld", &args);
    let settings = world.client("app.settings");
    let states = settings.subscribe::<ModelState>().unwrap();
    let installed = |s: &ModelState| s.packs.iter().any(|p| p.id == "klein-r" && p.installed);
    let mut last = ModelState::default();
    let mut until = |what: &str, wanted: &dyn Fn(&ModelState) -> bool| {
        let reached = wait_until(WAIT, || {
            while let Ok(state) = states.recv_timeout(std::time::Duration::from_millis(50)) {
                last = state;
            }
            wanted(&last)
        });
        assert!(reached, "{what}: {last:?}");
    };
    until("installed", &installed);
    let remove = |id: &str| remove_call(&settings, id);
    let unknown = remove("klein-x");
    assert_eq!((unknown.ok, unknown.refusal), (false, Refusal::Unknown));
    assert!(asked.lock().unwrap().is_empty(), "nobody asked");
    assert!(remove("klein-r").ok);
    until("declined", &|s: &ModelState| s.failure == Failure::Declined);
    assert!(file.exists(), "a no removes nothing");
    let question = asked.lock().unwrap()[0].action.clone();
    assert_eq!(question.key, CONFIRM_REMOVE);
    let words = format!("{:?}", question.args);
    let there = |part: &str| words.contains(part);
    assert!(there("Modell klein-r") && there("GB"), "{words}");
    yes.store(true, Ordering::SeqCst);
    assert!(remove("klein-r").ok);
    until("removed", &|s: &ModelState| {
        !installed(s) && s.phase == Phase::Idle
    });
    assert!(!file.exists());
    assert!(Store::new(&models).record().is_empty());
    assert_eq!(asked.lock().unwrap().len(), 2);
}

/// The installer's choice at the first start (OFFEN-PLAN 5.14c): a pack from the stick is
/// installed when the stick with that signed pack is there, once; "server" and "later" do
/// nothing here; a pack that does not fit is not installed.
#[test]
fn the_installers_choice_installs_the_pack_from_the_stick_once() {
    use ultar_modeld::choice::{next, Step};
    use ultar_modelpack::selection::{Choice, Source};
    let tmp = tempfile::tempdir().unwrap();
    let key = SigningKey::from_bytes(&[5u8; 32]);
    let trusted = key_dir(tmp.path(), &key);
    let store = Store::new(tmp.path().join("models"));
    let media = tmp.path().join("media");
    let choice = |source, pack: &str| Choice {
        pack: pack.to_owned(),
        source,
        voice: true,
    };
    // no stick yet: wait
    let none = look(&media, &trusted, &store, &device(), &[]);
    let stick = choice(Source::Stick, "klein-c");
    assert!(matches!(next(&stick, &none.found, &none.packs), Step::Wait));
    // the stick is there: install exactly that pack
    stick_pack(tmp.path(), &key, "klein-c", 2000);
    let there = look(&media, &trusted, &store, &device(), &[]);
    match next(&stick, &there.found, &there.packs) {
        Step::Install(found) => assert_eq!(found.manifest.id, "klein-c"),
        other => panic!("{other:?}"),
    }
    // a pack another key signed is not found, so never installed
    let foreign = choice(Source::Stick, "fremd");
    assert!(matches!(
        next(&foreign, &there.found, &there.packs),
        Step::Wait
    ));
    // too little memory: not installed
    let mut small = device();
    small.ram_mb = 1000;
    let tight = look(&media, &trusted, &store, &small, &[]);
    assert!(matches!(
        next(&stick, &tight.found, &tight.packs),
        Step::Done("does-not-fit")
    ));
    for source in [Source::Net, Source::Later] {
        assert!(matches!(
            next(&choice(source, "klein-c"), &there.found, &there.packs),
            Step::Done(_)
        ));
    }
    // a server offers it: "from the server" installs it; one it does not offer waits for no one
    let mut online = there.found.clone();
    online[0].server = Some("https://ultar.example/store/v1".into());
    let empty = tmp.path().join("no-media");
    let net = look(&empty, &trusted, &store, &device(), &online);
    assert_eq!(
        net.packs[0].place,
        ultar_bus::messages::model::Place::Server
    );
    let wish = choice(Source::Net, "klein-c");
    assert!(matches!(
        next(&wish, &net.found, &net.packs),
        Step::Install(f) if f.server.is_some()
    ));
}

#[test]
fn the_installers_choice_is_taken_once() {
    use ultar_modeld::choice::{mark, taken};
    let tmp = tempfile::tempdir().unwrap();
    let models = tmp.path().join("models");
    std::fs::create_dir_all(&models).unwrap();
    assert!(!taken(&models));
    assert!(mark(&models, "stick"));
    assert!(taken(&models));
}

/// A stand-in for the store server on this device: serves the files of `dir` below
/// `/store/ultar-models/`.
fn file_server(dir: PathBuf) -> String {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/store", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let head: Vec<String> = lines
                .map_while(Result::ok)
                .take_while(|l| !l.is_empty())
                .collect();
            let path = head.first().and_then(|l| l.split(' ').nth(1));
            let name = path.and_then(|p| p.strip_prefix("/store/ultar-models/"));
            let body = name.and_then(|n| std::fs::read(dir.join(n)).ok());
            let status = if body.is_some() { "200 OK" } else { "404 Gone" };
            let body = body.unwrap_or_default();
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(&body);
        }
    });
    url
}

/// OFFEN-PLAN 5.14a: with a server the service offers its signed packs without any drive, and
/// installs one after the administrator said yes (the question names the server); the shipped
/// service has no `--server` and no network.
#[test]
fn a_pack_of_the_server_is_offered_and_installed_after_a_yes() {
    use ultar_bus::messages::model::{Install, ModelState, Pack, Place, Started};
    use ultar_svckit::testkit::{wait_until, World, WAIT};

    let tmp = tempfile::tempdir().unwrap();
    let key = SigningKey::from_bytes(&[13u8; 32]);
    let trusted = key_dir(tmp.path(), &key);
    let (files, chat) = stick_pack(tmp.path(), &key, "klein-s", 70_000);
    std::fs::write(files.join("packs.txt"), format!("klein-s{SUFFIX}\n")).unwrap();
    let url = file_server(files);
    // the service manager makes the model folder (`public_dirs`); its free space is asked
    std::fs::create_dir_all(tmp.path().join("models")).unwrap();
    let world = World::new(
        "modeld-server",
        &REMOVE_POLICY.replace("\"model.remove\"", "\"model.remove\", \"model.install\""),
        &["system.modeld", "system.stand_in", "app.settings"],
    );
    let yes = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let asked = dialog(&world, &yes);
    let path = |p: &str| tmp.path().join(p).to_str().unwrap().to_owned();
    let args = [
        "--media",
        &path("no-media"),
        "--trusted",
        trusted.to_str().unwrap(),
        "--models",
        &path("models"),
        "--server",
        &url,
    ];
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-modeld"), "system.modeld", &args);
    let settings = world.client("app.settings");
    let states = settings.subscribe::<ModelState>().unwrap();
    let mut last = ModelState::default();
    let mut until = |wanted: &dyn Fn(&ModelState) -> bool| {
        let reached = wait_until(WAIT, || {
            while let Ok(state) = states.recv_timeout(std::time::Duration::from_millis(50)) {
                last = state;
            }
            wanted(&last)
        });
        assert!(reached, "{last:?}");
    };
    let offered = |p: &Pack| p.place == Place::Server && !p.installed;
    until(&|s| s.packs.iter().any(offered));
    let ask = Install {
        id: "klein-s".into(),
        lang: "de".into(),
    };
    let started: Started = settings.call(&ask, WAIT).unwrap();
    assert!(started.ok, "{started:?}");
    until(&|s| s.phase == Phase::Done && s.packs.iter().any(|p| p.installed));
    let words = format!("{:?}", asked.lock().unwrap()[0].action.args);
    let there = |part: &str| words.contains(part);
    assert!(there("127.0.0.1") && there("Modell klein-s"), "{words}");
    let file = tmp.path().join("models/llm/klein-s.gguf");
    assert_eq!(std::fs::read(file).unwrap(), chat);
}
