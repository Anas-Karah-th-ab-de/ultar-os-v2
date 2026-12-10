//! S-06 (plan 5.4) end to end with the real log service: the programs `ultar-logd` and `ulog`,
//! started on a folder of their own with a chain key, the helper's socket with `--confirm` as
//! the image starts it (`rootfs/etc/ultar/services/logd.toml`). The helper changes something
//! only after `logd` answered that the record is stored – chained, synced, named by the head
//! file; on a socket that does not confirm it changes nothing. Afterwards `ulog verify` checks
//! the folder with the anchors `ulog head` and the helper were given.
//!
//! The helper's crate may not depend on another service (tools/check-layers.toml): the two
//! programs are built and started like the services of an image (as tools/calls-e2e does).

mod agent_bench;
mod log_sink;

use agent_bench::*;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use ultar_agentd::audit::{Audit, KEY_INTENT, KEY_REQUEST, KEY_STEP};
use ultar_bus::messages::agent::{Brain, StepOutcome};
use ultar_service::log::{Level, Record};
use ultar_svckit::testkit::{wait_until, WAIT};

/// `ultar-logd` and `ulog`, built next to the test's own programs.
fn programs() -> (PathBuf, PathBuf) {
    static BUILT: std::sync::Once = std::sync::Once::new();
    BUILT.call_once(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let status = Command::new(cargo)
            .args(["build", "-q", "-p", "ultar-logd", "--bins"])
            .status()
            .expect("cargo runs");
        assert!(status.success(), "ultar-logd builds");
    });
    let exe = std::env::current_exe().unwrap();
    let debug = exe.parent().and_then(Path::parent).unwrap();
    (debug.join("ultar-logd"), debug.join("ulog"))
}

/// One record of `ulog export`.
struct Line {
    seq: u64,
    service: String,
    key: String,
    fields: String,
}

impl Line {
    fn has(&self, field: &str) -> bool {
        self.fields.split(' ').any(|f| f == field)
    }
}

/// The real log service on `dir/log`, the helper's socket `dir/agentd-log.sock`.
struct Logd {
    dir: PathBuf,
    socket: PathBuf,
    child: Option<Child>,
}

impl Logd {
    fn start(dir: &Path, confirm: bool) -> Self {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        let key = dir.join("chain.key");
        std::fs::write(&key, "the device's own chain key, kept by logd\n").unwrap();
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
        let socket = dir.join("agentd-log.sock");
        let mut command = Command::new(programs().0);
        command
            .args(["--lang", "en", "--dir"])
            .arg(dir.join("log"))
            .arg("--listen")
            .arg(format!("{}=system.agentd", socket.display()))
            .args(confirm.then_some("--confirm"))
            .arg("--chain-key-file")
            .arg(&key)
            .args(["--fsync", "batch"])
            .args((ultar_service::effective_uid() == 0).then_some("--allow-root"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command.spawn().unwrap();
        let mut ready = String::new();
        let out = child.stdout.take().unwrap();
        BufReader::new(out).read_line(&mut ready).unwrap();
        assert_eq!(ready.trim(), "Log service ready");
        Self {
            dir: dir.to_path_buf(),
            socket,
            child: Some(child),
        }
    }

    /// `ulog COMMAND DIR WORDS --key-file KEY`: whether it succeeded, and what it printed.
    fn ulog(&self, command: &str, words: &[&str]) -> (bool, String) {
        let output = Command::new(programs().1)
            .args(["--lang", "en", command])
            .arg(self.dir.join("log"))
            .args(words)
            .arg("--key-file")
            .arg(self.dir.join("chain.key"))
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        (output.status.success(), text)
    }

    /// The records in the folder (written, synced or not), as `ulog export` writes them.
    fn records(&self) -> Vec<Line> {
        let out = self.dir.join("export.txt");
        let (ok, text) = self.ulog("export", &[out.to_str().unwrap()]);
        assert!(ok, "{text}");
        let text = std::fs::read_to_string(&out).unwrap();
        let line = |l: &str| {
            let parts: Vec<&str> = l.split('\t').collect();
            Some(Line {
                seq: parts.first()?.parse().ok()?,
                service: (*parts.get(3)?).to_owned(),
                key: (*parts.get(5)?).to_owned(),
                fields: parts.get(6).copied().unwrap_or_default().to_owned(),
            })
        };
        let lines = text.lines().filter(|l| !l.starts_with('#'));
        lines.filter_map(line).collect()
    }

    fn stop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        let pid = child.id().to_string();
        let _ = Command::new("kill").args(["-TERM", &pid]).status();
        assert!(child.wait().unwrap().success(), "logd did not end cleanly");
    }
}

impl Drop for Logd {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn folder(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("agent-audit-{tag}-{}", std::process::id()))
}

fn find<'a>(records: &'a [Line], key: &str, tool: &str) -> Option<&'a Line> {
    let tool = format!("tool={tool}");
    records.iter().find(|r| r.key == key && r.has(&tool))
}

/// The real helper mutes the sound once the real `logd` stored its record of the change; its
/// request, intent and step are in the log, from the helper's own socket, in this order, and
/// the folder verifies against the head `ulog head` prints.
#[test]
fn the_helper_changes_after_the_real_logd_stored_the_record_and_the_log_verifies() {
    let mut logd = Logd::start(&folder("stored"), true);
    let b = bench_logd("audit-logd", &logd.socket);
    brain(&b, &Brain::Minimal);
    assert_eq!(ask(&b, "mute").steps[0].outcome, StepOutcome::Done);
    assert_eq!(*b.seen.muted.lock().unwrap(), [true]);
    let stepped = || find(&logd.records(), KEY_STEP, "mute").is_some();
    assert!(wait_until(WAIT, stepped), "the step never reached the log");
    let records = logd.records();
    let request = records.iter().find(|r| r.key == KEY_REQUEST).unwrap();
    let intent = find(&records, KEY_INTENT, "mute").unwrap();
    let step = find(&records, KEY_STEP, "mute").unwrap();
    assert!(step.has("outcome=done"));
    assert!(request.seq < intent.seq && intent.seq < step.seq);
    let mine = [request, intent, step];
    assert!(mine.iter().all(|r| r.service == "system.agentd"));
    let intent_seq = intent.seq;
    drop(b);
    logd.stop();
    let (ok, head) = logd.ulog("head", &[]);
    assert!(ok, "{head}");
    let anchor = head
        .lines()
        .find_map(|l| l.strip_prefix("anchor="))
        .unwrap();
    let (at, _) = anchor.split_once(':').unwrap();
    assert!(at.parse::<u64>().unwrap() >= intent_seq, "{head}");
    let (ok, text) = logd.ulog("verify", &["--anchor", anchor]);
    assert!(ok, "{text}");
}

/// The real `logd` on a socket that does not confirm: the record is in its socket, but nobody
/// says it is stored – the helper changes nothing, and the log says why.
#[test]
fn the_helper_changes_nothing_while_the_real_logd_does_not_confirm() {
    let logd = Logd::start(&folder("unconfirmed"), false);
    let b = bench_logd("audit-noconf", &logd.socket);
    brain(&b, &Brain::Minimal);
    assert_eq!(ask(&b, "mute").steps[0].outcome, StepOutcome::Failed);
    assert!(
        b.seen.muted.lock().unwrap().is_empty(),
        "the sound was muted"
    );
    let refused = || {
        let records = logd.records();
        find(&records, KEY_STEP, "mute").is_some_and(|s| s.has("outcome=audit_down"))
    };
    assert!(
        wait_until(WAIT, refused),
        "the refused step is not in the log"
    );
}

/// The helper's audit log against the real `logd`: the answer for a stored record is an
/// anchor that `ulog verify` checks later; one that does not fit shows.
#[test]
fn the_anchor_the_helper_is_given_checks_the_real_log() {
    let mut logd = Logd::start(&folder("anchor"), true);
    let audit = Audit::to_logd_within(&logd.socket, Duration::from_secs(5));
    audit.write(Record::new(Level::Info, KEY_REQUEST).count("request", 1));
    assert!(audit.deliver(Record::new(Level::Notice, KEY_INTENT).count("request", 1)));
    let (seq, link) = audit.last_confirmed().unwrap();
    logd.stop();
    let hex: String = link.iter().map(|b| format!("{b:02x}")).collect();
    let (ok, text) = logd.ulog("verify", &["--anchor", &format!("{seq}:{hex}")]);
    assert!(ok, "{text}");
    let wrong = format!("{seq}:{}", "00".repeat(32));
    let (ok, text) = logd.ulog("verify", &["--anchor", &wrong]);
    assert!(!ok && text.contains("anchor_mismatch"), "{text}");
}
