//! Confirmed records and anchors (SECURITY-AUDIT S-06, plan 5.4): a writer that waits learns
//! the position and link of its record only once it is chained, synced and named by the head
//! file; a position and link kept outside the device show a rewritten or cut back history
//! that the device's own files cannot show.

mod common;

use common::world::{stop, World, ULOG};
use common::{numbered, small_config, Rig, WAIT};
use std::process::Command;
use std::time::Duration;
use ultar_logd::chain::{Chain, Link};
use ultar_logd::core::CoreConfig;
use ultar_logd::store::{head_of, FsyncPolicy};
use ultar_logd::verify::{verify_anchored, Problem};
use ultar_service::log::confirm::{ConfirmLink, Reply};
use ultar_service::log::{Level, RateLimit, Record};

const MAX: u64 = 1 << 20;

fn key() -> Chain {
    Chain::keyed(b"0123456789abcdef0123456789abcdef")
}

/// Small limits, synced only when a segment is full (as `--fsync rotate`).
fn lazy() -> CoreConfig {
    let mut config = small_config();
    config.store.fsync = FsyncPolicy::OnRotate;
    config
}

#[test]
fn a_confirmed_record_is_synced_named_by_the_head_and_anchors_the_log() {
    let mut rig = Rig::new(lazy(), key());
    for n in 0..5 {
        rig.core.ingest("app.a", numbered(n));
    }
    let before = rig.disk.syncs();
    let (seq, link) = rig
        .core
        .ingest_confirmed("system.agentd", numbered(99))
        .unwrap();
    assert_eq!(seq, 6);
    assert!(rig.disk.syncs() > before, "the record waited for no sync");
    assert_eq!(head_of(&rig.disk, &rig.chain), Some((seq, link)));
    let anchored = |rig: &Rig, anchors: &[(u64, Link)]| {
        verify_anchored(&rig.disk, &rig.chain, MAX, anchors).problems
    };
    assert_eq!(anchored(&rig, &[(seq, link)]), []);
    let mut other = link;
    other[0] ^= 1;
    assert_eq!(
        anchored(&rig, &[(seq, other)]),
        [Problem::AnchorMismatch { seq }]
    );
    assert_eq!(
        anchored(&rig, &[(seq + 50, link)]),
        [Problem::AnchorMissing { seq: seq + 50 }]
    );
    // Whoever holds the chain key writes another history, head file and all: the device's
    // own files agree with it – the anchor kept outside does not.
    let mut forged = Rig::new(lazy(), key());
    for n in 0..9 {
        forged.core.ingest("app.a", numbered(n + 1000));
    }
    forged.core.sync();
    assert_eq!(anchored(&forged, &[]), []);
    assert_eq!(
        anchored(&forged, &[(seq, link)]),
        [Problem::AnchorMismatch { seq }]
    );
    // ... or cuts it back below the anchor
    let mut cut = Rig::new(lazy(), key());
    for n in 0..3 {
        cut.core.ingest("app.a", numbered(n));
    }
    cut.core.sync();
    assert_eq!(anchored(&cut, &[]), []);
    assert_eq!(
        anchored(&cut, &[(seq, link)]),
        [Problem::AnchorMissing { seq }]
    );
    // An anchor older than what retention keeps is named, not judged.
    for n in 0..400 {
        rig.core.ingest("app.a", numbered(n));
    }
    rig.core.sync();
    let report = verify_anchored(&rig.disk, &rig.chain, MAX, &[(seq, link)]);
    assert!(report.is_intact(), "{:?}", report.problems);
    assert_eq!(report.anchors_expired, [seq]);
}

#[test]
fn a_record_that_is_refused_or_stays_in_memory_is_not_confirmed() {
    let mut config = lazy();
    config.rate = RateLimit {
        burst: 1,
        per_second: 0,
    };
    let mut rig = Rig::new(config, key());
    assert!(rig
        .core
        .ingest_confirmed("system.agentd", numbered(1))
        .is_some());
    // over the source's rate limit
    assert!(rig
        .core
        .ingest_confirmed("system.agentd", numbered(2))
        .is_none());
    // a disk that takes nothing: the record is kept in memory, but not confirmed
    rig.disk.set_broken(true);
    assert!(rig
        .core
        .ingest_confirmed("system.other", numbered(3))
        .is_none());
    rig.disk.set_broken(false);
}

fn intent(request: u64) -> Record {
    Record::new(Level::Notice, "agent.audit.intent").count("request", request)
}

fn ulog(world: &World, words: &[&str]) -> (bool, String) {
    let output = Command::new(ULOG)
        .args(["--lang", "en"])
        .args(words)
        .arg(world.path("log"))
        .arg("--key-file")
        .arg(world.path("chain.key"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.success(), text)
}

/// The real `ultar-logd` answers a confirm request on the listener started with `--confirm`
/// only; `ulog head` prints the head to keep outside, `ulog verify --anchor` checks it.
#[test]
fn the_real_service_confirms_only_where_it_was_told_and_ulog_checks_the_anchor() {
    let world = World::new("confirm");
    let socket = world.path("agentd.sock");
    let listen = format!("{}=system.agentd", socket.display());
    let child = world.start(&["--listen", &listen, "--confirm"]);
    let mut link = ConfirmLink::to(&socket);
    let Some(Reply::Stored { seq, link: first }) = link.send(&intent(1), WAIT) else {
        panic!("the record was not confirmed");
    };
    let Some(Reply::Stored { seq: next, .. }) = link.send(&intent(2), WAIT) else {
        panic!("the second record was not confirmed");
    };
    assert!(next > seq);
    // a listener without `--confirm` does not answer: the writer gives up after its wait
    let mut plain = ConfirmLink::to(&world.path("two.sock"));
    assert_eq!(plain.send(&intent(3), Duration::from_millis(500)), None);
    let (code, _) = stop(child);
    assert_eq!(code, Some(0));
    let (ok, head) = ulog(&world, &["head"]);
    assert!(ok, "{head}");
    let line = head.lines().find_map(|l| l.strip_prefix("anchor="));
    let (head_seq, _) = line.unwrap().split_once(':').unwrap();
    assert!(head_seq.parse::<u64>().unwrap() >= next, "{head}");
    // the anchor the writer got, and the head, verify; a changed link does not
    let hex: String = first.iter().map(|b| format!("{b:02x}")).collect();
    let anchor = format!("{seq}:{hex}");
    let (ok, text) = ulog(
        &world,
        &["verify", "--anchor", &anchor, "--anchor", line.unwrap()],
    );
    assert!(ok, "{text}");
    let wrong = format!("{seq}:{}", "00".repeat(32));
    let (ok, text) = ulog(&world, &["verify", "--anchor", &wrong]);
    assert!(!ok && text.contains("anchor_mismatch"), "{text}");
}
