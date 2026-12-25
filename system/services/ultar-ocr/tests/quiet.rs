//! "A call wakes the service, quiet ends it" with the real broker and the real service
//! program; a stand-in service manager starts the program when the broker asks.

use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::init::{Wake, WakeOutcome, WakeReply, BROKER_IDENTITY};
use ultar_bus::messages::ocr::{Coding, Read, ReadOutcome};
use ultar_svckit::testkit::{is_root, wait_until, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.init"
register = ["init"]

[[rule]]
identity = "system.ocrd"
register = ["ocr"]

[[rule]]
identity = "system.captured"
call = ["ocr.read"]
"#;

fn start_reader(world: &World) -> Child {
    let token = world.subdir("t").join("ocrd.token");
    std::fs::write(&token, "system.ocrd").unwrap();
    std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ultar-ocrd"));
    cmd.arg("--bus")
        .arg(&world.socket)
        .arg("--token-file")
        .arg(&token)
        .args(["--models", "/nonexistent/ocr"])
        .env("ULTAR_IDLE_STOP", "5")
        .stdin(Stdio::null());
    if is_root() {
        cmd.arg("--allow-root");
    }
    cmd.spawn().unwrap()
}

#[test]
fn the_reader_is_started_by_a_call_leaves_when_quiet_and_comes_back() {
    let world = Arc::new(World::new(
        "ocr-quiet",
        POLICY,
        &["system.init", "system.ocrd", "system.captured"],
    ));
    let runs: Arc<Mutex<Vec<Child>>> = Arc::default();
    let (w, r) = (world.clone(), runs.clone());
    world.serve("system.init", "init", move |request| {
        assert_eq!(request.caller(), BROKER_IDENTITY);
        let _ = request.respond::<Wake>(|wake| {
            assert_eq!(
                (wake.service.as_str(), wake.caller.as_str()),
                ("ocr", "system.captured")
            );
            r.lock().unwrap().push(start_reader(&w));
            Ok(WakeReply {
                outcome: WakeOutcome::Coming,
            })
        });
    });
    let client = world.client("system.captured");
    let read = Read {
        coding: Coding::Jpeg,
        data: vec![1, 2, 3],
        screen: false,
    };
    for round in 1..=2 {
        // nobody offers `ocr`: the call itself brings the service up and is answered by it
        let reply = client
            .call(&read, WAIT)
            .expect("the call waited for the service");
        assert_eq!(reply.outcome, ReadOutcome::BadPicture);
        assert_eq!(runs.lock().unwrap().len(), round);
        // a second call right after needs no new start
        assert!(client.call(&read, WAIT).is_ok());
        assert_eq!(runs.lock().unwrap().len(), round);
        // quiet: it leaves by itself, with success
        let begun = Instant::now();
        let mut code = None;
        assert!(wait_until(Duration::from_secs(15), || {
            code = runs.lock().unwrap()[round - 1].try_wait().unwrap();
            code.is_some()
        }));
        assert!(code.unwrap().success(), "left with {code:?}");
        assert!(begun.elapsed() >= Duration::from_secs(4), "left too early");
    }
}
