//! The real programs: `uupdate-sign` builds a release from files, `ultar-updated` (a real
//! process) installs it from an HTTP server over a real bus, `uupdate` drives it.

mod common;
#[path = "common/http.rs"]
mod http;
#[path = "common/program.rs"]
mod program;

use http::{Behaviour, TestServer};
use program::*;
use std::process::Command;
use ultar_update::bootctl::{BootControl, Slot};

#[test]
fn signing_tool_builds_a_bundle_that_verifies_and_keeps_the_secret_private() {
    let dir = tempfile::tempdir().unwrap();
    let publisher = publish(dir.path(), "0.7.1", "2");
    let keys = publisher.key_dir("keys");
    let bundle = publisher.path("release.uup");
    let text = sign_line(&format!(
        "verify --bundle {bundle} --keys {}",
        keys.display()
    ));
    assert!(text.contains("version 0.7.1, rollback index 2"), "{text}");

    // The secret key never appears in any output and is private on disk.
    let secret = std::fs::read_to_string(dir.path().join("release.secret")).unwrap();
    for name in ["manifest.txt", "manifest.sig", "release.uup"] {
        let bytes = std::fs::read(dir.path().join(name)).unwrap();
        let hay = String::from_utf8_lossy(&bytes);
        assert!(
            !hay.contains(secret.trim()),
            "{name} contains the secret key"
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.path().join("release.secret"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    // `uupdate verify` (the device-side command) agrees with the tool.
    let (code, text) = run_line(CLI, &format!("verify {bundle} --keys {}", keys.display()));
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("version 0.7.1"), "{text}");
}

#[test]
fn signing_tool_failures_have_distinct_exit_codes() {
    let dir = tempfile::tempdir().unwrap();
    let publisher = publish(dir.path(), "0.7.1", "2");
    let p = |name: &str| publisher.path(name);
    let (manifest, secret, bundle) = (p("manifest.txt"), p("release.secret"), p("release.uup"));
    // Usage errors: 2.
    assert_eq!(run(SIGN, &[]).0, 2);
    assert_eq!(run_line(SIGN, "frobnicate").0, 2);
    assert_eq!(run_line(SIGN, &format!("sign --manifest {manifest}")).0, 2);
    let with_inline_secret = format!(
        "sign --manifest {manifest} --key {secret} --out {} --secret-key abcd",
        p("x")
    );
    assert_eq!(run_line(SIGN, &with_inline_secret).0, 2);
    // Refused overwrite of a key and wrong inputs: 1.
    let overwrite = format!("keygen --secret {secret} --public {}", p("other.pub"));
    assert_eq!(run_line(SIGN, &overwrite).0, 1);
    let not_a_manifest = format!("sign --manifest {bundle} --key {secret} --out {}", p("x"));
    assert_eq!(run_line(SIGN, &not_a_manifest).0, 1);
    let empty_keys = dir.path().join("no-keys");
    std::fs::create_dir_all(&empty_keys).unwrap();
    let verify = format!("verify --bundle {bundle} --keys {}", empty_keys.display());
    let (code, text) = run_line(SIGN, &verify);
    assert_eq!(code, 1);
    assert!(text.contains("no trusted keys"), "{text}");
}

#[test]
fn signing_tool_rotation_is_accepted_by_a_device() {
    let dir = tempfile::tempdir().unwrap();
    let publisher = publish(dir.path(), "0.7.1", "2");
    let p = |name: &str| publisher.path(name);
    let keys = publisher.key_dir("keys");
    // Rotation to a second key, signed by the first.
    let (next_secret, next_public) = (p("next.secret"), p("next.ed25519"));
    sign_line(&format!(
        "keygen --secret {next_secret} --public {next_public}"
    ));
    sign_line(&format!(
        "rotate --serial 1 --created 1795000001 --key {} --out {} --public {next_public}",
        p("release.secret"),
        p("rotation.sig")
    ));
    let mut trust = ultar_update::keys::TrustStore::open(&keys, &dir.path().join("state")).unwrap();
    assert!(trust
        .accept(&std::fs::read(dir.path().join("rotation.sig")).unwrap())
        .unwrap());
}

#[test]
fn daemon_ends_cleanly_on_a_stop_signal_and_starts_again() {
    use rustix::process::{kill_process, Pid, Signal};
    let dir = tempfile::tempdir().unwrap();
    let publisher = publish(dir.path(), "0.7.1", "2");
    let device = DaemonDevice::new(&publisher, "http://127.0.0.1:9");
    for round in 0..2 {
        let mut daemon = device.start_daemon();
        let (code, text) = device.cli("app.files", "status");
        assert_eq!(code, 0, "round {round}: {text}");
        let pid = Pid::from_child(&daemon.0);
        kill_process(pid, Signal::TERM).unwrap();
        // Waits for the exit on another thread so that a hang fails the test instead.
        let mut child = std::mem::replace(&mut daemon.0, Command::new("true").spawn().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(child.wait().map(|s| s.code())));
        let status = rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
        assert_eq!(status.unwrap(), Some(0), "round {round}");
        // Exited: the lock on the state directory is free, the next round starts.
    }
}

#[test]
fn daemon_process_installs_a_release_from_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let publisher = publish(dir.path(), "0.7.1", "2");
    let bundle = std::fs::read(dir.path().join("release.uup")).unwrap();
    let server = TestServer::start(Behaviour {
        file: bundle.clone(),
        latest: Some(TestServer::latest_json(bundle.len() as u64)),
        ..Behaviour::default()
    });
    let device = DaemonDevice::new(&publisher, &server.base);

    let daemon = device.start_daemon();
    device.download_and_install(&publisher);
    drop(daemon);

    // "Restart": the boot code chooses the new slot; the daemon confirms it after its start.
    assert_eq!(device.boot.simulate_boot().unwrap(), Slot::B);
    let _daemon = device.start_daemon();
    let (code, text) = device.cli("app.files", "status");
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("Running version: 0.7.1 (slot b)"), "{text}");
    assert!(text.contains("Security level: 2"), "{text}");
    let state = device.boot.slot_state(Slot::B).unwrap();
    assert!(state.successful && state.is_default);
    let (_, text) = device.cli("app.files", "history");
    assert!(text.contains("System update completed"), "{text}");
    // The requests the daemon made: no account, header probe, then the body.
    let seen = server.seen();
    assert_eq!(
        seen[0].target,
        "/v1/update/latest?channel=stable&arch=x86_64&edition=desktop"
    );
    assert!(seen.iter().all(|s| s.authorization.is_none()));
}

#[test]
fn daemon_refuses_to_start_on_bad_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("update.conf");
    let (code, text) = run(DAEMON, &[]);
    assert_eq!(code, 2);
    assert!(text.contains("Usage: ultar-updated"), "{text}");
    std::fs::write(&config, "device=vm\narch=x86_64\nprotect=off\n").unwrap();
    let (code, text) = run(
        DAEMON,
        &[
            "--config",
            &config.display().to_string(),
            "--socket",
            "/nonexistent/bus",
        ],
    );
    assert_eq!(code, 1);
    assert!(text.contains("invalid (line 3)"), "{text}");
    // A valid file but no slot table: typed failure, not a guess.
    std::fs::write(
        &config,
        format!("device=vm\narch=x86_64\nedition=desktop\nversion=0.7.0\nroles=kernel\nboot_dir={0}/b\nstate_dir={0}/s\nkeys_dir={0}/k\nhealth_service=none\n", dir.path().display()),
    )
    .unwrap();
    let (code, text) = run(
        DAEMON,
        &[
            "--config",
            &config.display().to_string(),
            "--socket",
            "/nonexistent/bus",
        ],
    );
    assert_eq!(code, 1);
    assert!(text.contains("boot data could not be read"), "{text}");
}
