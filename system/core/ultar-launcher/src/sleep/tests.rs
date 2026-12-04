//! Tests of the light sleep: the decision, the group files (a directory that looks like a
//! group) and the configuration. The launcher's wiring is in `wired_tests.rs`.

use super::decide::{Mind, Signal, Step, WAKE_WINDOW};
use super::*;
use crate::config::Config;

const SHIPPED: &str = include_str!("../../../../../rootfs/etc/ultar/launcher.toml");
pub(super) const RULES: Rules = Rules {
    enabled: true,
    grace: Duration::from_secs(30),
    max_wakes: 2,
};

pub(super) fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// A mind whose window was shown and went away at `t0`.
fn put_away(t0: Instant) -> Mind {
    let mut mind = Mind::new(t0);
    assert_eq!(
        mind.feed(Signal::Windows(true), t0, &RULES, true),
        Step::Keep
    );
    assert_eq!(
        mind.feed(Signal::Windows(false), t0, &RULES, true),
        Step::Keep
    );
    mind
}

/// A mind that sleeps since `t0 + 30 s`.
fn sleeping(t0: Instant) -> Mind {
    let mut mind = put_away(t0);
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(30), &RULES, true),
        Step::Freeze
    );
    mind
}

#[test]
fn a_cell_sleeps_only_after_its_window_went_away_and_the_grace_time_passed() {
    let t0 = Instant::now();
    // never shown a window: nothing is assumed, however long it takes
    let mut unseen = Mind::new(t0);
    assert_eq!(
        unseen.feed(Signal::Windows(false), t0, &RULES, true),
        Step::Keep
    );
    assert_eq!(unseen.due(&RULES), None);
    assert_eq!(
        unseen.feed(Signal::Tick, t0 + secs(3600), &RULES, true),
        Step::Keep
    );
    // a visible window keeps it awake
    let mut shown = Mind::new(t0);
    shown.feed(Signal::Windows(true), t0, &RULES, true);
    assert_eq!(
        shown.feed(Signal::Tick, t0 + secs(3600), &RULES, true),
        Step::Keep
    );
    // put away: awake during the grace time, asleep at its end, once
    let mut mind = put_away(t0);
    assert_eq!(mind.due(&RULES), Some(t0 + secs(30)));
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(29), &RULES, true),
        Step::Keep
    );
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(30), &RULES, true),
        Step::Freeze
    );
    assert!(mind.asleep());
    assert_eq!(mind.due(&RULES), None);
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(31), &RULES, true),
        Step::Keep
    );
}

#[test]
fn what_it_holds_keeps_it_awake_and_the_grace_time_starts_when_the_hold_ends() {
    let t0 = Instant::now();
    for hold in [Hold::Sound, Hold::Transfer] {
        let mut mind = put_away(t0);
        assert_eq!(
            mind.feed(Signal::Hold(hold, true), t0 + secs(1), &RULES, true),
            Step::Keep
        );
        assert_eq!(mind.due(&RULES), None);
        assert_eq!(
            mind.feed(Signal::Tick, t0 + secs(600), &RULES, true),
            Step::Keep
        );
        // the same report again changes nothing
        assert_eq!(
            mind.feed(Signal::Hold(hold, true), t0 + secs(601), &RULES, true),
            Step::Keep
        );
        assert_eq!(
            mind.feed(Signal::Hold(hold, false), t0 + secs(700), &RULES, true),
            Step::Keep
        );
        assert_eq!(mind.due(&RULES), Some(t0 + secs(730)));
        assert_eq!(
            mind.feed(Signal::Tick, t0 + secs(729), &RULES, true),
            Step::Keep
        );
        assert_eq!(
            mind.feed(Signal::Tick, t0 + secs(730), &RULES, true),
            Step::Freeze
        );
        // a hold that begins while it sleeps wakes it
        assert_eq!(
            mind.feed(Signal::Hold(hold, true), t0 + secs(800), &RULES, true),
            Step::Thaw
        );
        assert!(!mind.asleep());
    }
    // two holds: both must end
    let mut both = put_away(t0);
    both.feed(Signal::Hold(Hold::Sound, true), t0, &RULES, true);
    both.feed(Signal::Hold(Hold::Transfer, true), t0, &RULES, true);
    both.feed(Signal::Hold(Hold::Sound, false), t0 + secs(1), &RULES, true);
    assert_eq!(
        both.feed(Signal::Tick, t0 + secs(600), &RULES, true),
        Step::Keep
    );
}

#[test]
fn a_request_and_a_shown_window_wake_at_once_and_disarm() {
    let t0 = Instant::now();
    for signal in [Signal::Request, Signal::Windows(true)] {
        let mut mind = sleeping(t0);
        assert_eq!(mind.feed(signal, t0 + secs(40), &RULES, true), Step::Thaw);
        assert!(!mind.asleep());
        // it is in use: no sleep until its window was shown and went away again
        assert_eq!(mind.due(&RULES), None);
        assert_eq!(
            mind.feed(Signal::Tick, t0 + secs(4000), &RULES, true),
            Step::Keep
        );
        mind.feed(Signal::Windows(true), t0 + secs(4001), &RULES, true);
        mind.feed(Signal::Windows(false), t0 + secs(4002), &RULES, true);
        assert_eq!(
            mind.feed(Signal::Tick, t0 + secs(4032), &RULES, true),
            Step::Freeze
        );
    }
    // a request to an app that is awake still disarms it (it is about to be used)
    let mut awake = put_away(t0);
    assert_eq!(
        awake.feed(Signal::Request, t0 + secs(1), &RULES, true),
        Step::Keep
    );
    assert_eq!(
        awake.feed(Signal::Tick, t0 + secs(100), &RULES, true),
        Step::Keep
    );
}

#[test]
fn data_wakes_and_the_cell_sleeps_again_after_the_grace_time() {
    let t0 = Instant::now();
    let mut mind = sleeping(t0);
    assert_eq!(
        mind.feed(Signal::Data, t0 + secs(100), &RULES, true),
        Step::Thaw
    );
    assert_eq!(mind.due(&RULES), Some(t0 + secs(130)));
    // data for a cell that is awake is nothing to act on, and is not counted
    for n in 0..10 {
        assert_eq!(
            mind.feed(Signal::Data, t0 + secs(101 + n), &RULES, true),
            Step::Keep
        );
    }
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(129), &RULES, true),
        Step::Keep
    );
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(130), &RULES, true),
        Step::Freeze
    );
}

#[test]
fn too_many_wake_ups_leave_the_cell_awake_until_it_is_used_again() {
    let t0 = Instant::now();
    let mut mind = sleeping(t0);
    // RULES allow two wake-ups by data a minute (grace 30 s: the third comes after 60 s, so
    // a shorter grace is used here)
    let quick = Rules {
        grace: secs(5),
        ..RULES
    };
    assert_eq!(
        mind.feed(Signal::Data, t0 + secs(31), &quick, true),
        Step::Thaw
    );
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(36), &quick, true),
        Step::Freeze
    );
    assert_eq!(
        mind.feed(Signal::Data, t0 + secs(37), &quick, true),
        Step::Thaw
    );
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(42), &quick, true),
        Step::Freeze
    );
    // the third within a minute: awake, and it stays awake – nothing it waits for is lost
    assert_eq!(
        mind.feed(Signal::Data, t0 + secs(43), &quick, true),
        Step::Throttled
    );
    assert!(!mind.asleep());
    assert_eq!(mind.due(&quick), None);
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(9000), &quick, true),
        Step::Keep
    );
    // used again (window shown, then put away): it may sleep again, with a clean count
    mind.feed(Signal::Windows(true), t0 + secs(9001), &quick, true);
    mind.feed(Signal::Windows(false), t0 + secs(9002), &quick, true);
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(9007), &quick, true),
        Step::Freeze
    );
    assert_eq!(
        mind.feed(Signal::Data, t0 + secs(9008), &quick, true),
        Step::Thaw
    );
}

#[test]
fn wake_ups_older_than_a_minute_do_not_count() {
    let t0 = Instant::now();
    let mut mind = sleeping(t0);
    let mut at = t0 + secs(30);
    // one wake-up every 40 s for an hour: never more than two within a minute
    for _ in 0..90 {
        at += secs(10);
        assert_eq!(mind.feed(Signal::Data, at, &RULES, true), Step::Thaw);
        at += RULES.grace;
        assert_eq!(mind.feed(Signal::Tick, at, &RULES, true), Step::Freeze);
    }
    assert!(WAKE_WINDOW < secs(80));
}

#[test]
fn a_closed_gate_lets_nothing_sleep_and_wakes_what_sleeps() {
    let t0 = Instant::now();
    let mut mind = put_away(t0);
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(3600), &RULES, false),
        Step::Keep
    );
    assert!(!mind.asleep());
    let mut mind = sleeping(t0);
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(31), &RULES, false),
        Step::Thaw
    );
    // nothing known any more: awake, and not armed
    let mut mind = sleeping(t0);
    assert_eq!(
        mind.feed(Signal::Unknown, t0 + secs(31), &RULES, true),
        Step::Thaw
    );
    assert_eq!(
        mind.feed(Signal::Windows(false), t0 + secs(32), &RULES, true),
        Step::Keep
    );
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(3600), &RULES, true),
        Step::Keep
    );
    // a failed hold: awake for good
    let mut mind = sleeping(t0);
    mind.failed();
    assert!(!mind.asleep());
    assert_eq!(
        mind.feed(Signal::Tick, t0 + secs(3600), &RULES, true),
        Step::Keep
    );
}

/// A directory that looks like the group of a cell on the Ultar kernel.
pub(super) struct FakeGroup(PathBuf);

impl FakeGroup {
    pub(super) fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ulaunch-sleep-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let group = dir.join("apps/foreign.apk-chat/ui");
        std::fs::create_dir_all(&group).unwrap();
        let fake = Self(dir);
        fake.set("cgroup.freeze", "0\n");
        fake.set("cgroup.events", "populated 1\nfrozen 0\n");
        fake.set("ultar.wake", "0\n");
        fake
    }

    pub(super) fn root(&self) -> &Path {
        &self.0
    }

    pub(super) fn dir(&self) -> PathBuf {
        self.0.join("apps/foreign.apk-chat/ui")
    }

    pub(super) fn set(&self, name: &str, text: &str) {
        std::fs::write(self.dir().join(name), text).unwrap();
    }

    /// What `cgroup.freeze` says (a plain file keeps the rest of its line when one byte is
    /// written over it, the kernel's file does not: the first word is what counts).
    pub(super) fn freeze(&self) -> String {
        let text = std::fs::read_to_string(self.dir().join("cgroup.freeze")).unwrap();
        text.trim().to_owned()
    }

    /// A nap for this group whose window was shown and went away at `t0`.
    pub(super) fn nap(&self, t0: Instant) -> Nap {
        let mut nap = Nap::for_cell(Some(&self.dir()), true, t0);
        nap.feed(Signal::Windows(true), t0, &RULES, true);
        nap.feed(Signal::Windows(false), t0, &RULES, true);
        nap
    }
}

impl Drop for FakeGroup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_group_is_held_and_let_go_through_its_own_files() {
    let (fake, t0) = (FakeGroup::new("files"), Instant::now());
    let mut nap = fake.nap(t0);
    assert_eq!(
        nap.feed(Signal::Tick, t0 + secs(29), &RULES, true),
        Outcome::Kept
    );
    assert_eq!(fake.freeze(), "0");
    assert_eq!(
        nap.feed(Signal::Tick, t0 + secs(30), &RULES, true),
        Outcome::Slept
    );
    assert_eq!(fake.freeze(), "1");
    // no data: it sleeps on
    assert_eq!(
        nap.feed(Signal::Tick, t0 + secs(31), &RULES, true),
        Outcome::Kept
    );
    assert_eq!(fake.freeze(), "1");
    // the kernel's file says data waits (the event was missed): the next tick wakes it
    fake.set("ultar.wake", "1\n");
    assert_eq!(
        nap.feed(Signal::Tick, t0 + secs(32), &RULES, true),
        Outcome::Woke
    );
    assert_eq!(fake.freeze(), "0");
    fake.set("ultar.wake", "0\n");
    assert_eq!(
        nap.feed(Signal::Tick, t0 + secs(62), &RULES, true),
        Outcome::Slept
    );
    // a request goes to the app: it runs first, whatever the rules say
    nap.rouse(t0 + secs(63));
    assert_eq!(fake.freeze(), "0");
    assert!(!nap.asleep());
    // the instance ends while its cell sleeps: the group is not left held
    let mut nap = fake.nap(t0);
    assert_eq!(
        nap.feed(Signal::Tick, t0 + secs(30), &RULES, true),
        Outcome::Slept
    );
    nap.ended();
    assert_eq!(fake.freeze(), "0");
    assert_eq!(
        nap.feed(Signal::Tick, t0 + secs(999), &RULES, true),
        Outcome::Kept
    );
}

#[test]
fn without_the_kernels_files_nothing_is_held_and_nothing_is_created() {
    let t0 = Instant::now();
    for missing in ["cgroup.freeze", "cgroup.events", "ultar.wake"] {
        let fake = FakeGroup::new("missing");
        std::fs::remove_file(fake.dir().join(missing)).unwrap();
        assert!(!group::usable(&fake.dir()));
        let mut nap = fake.nap(t0);
        assert_eq!(
            nap.feed(Signal::Tick, t0 + secs(3600), &RULES, true),
            Outcome::Kept
        );
        assert!(!nap.asleep());
        nap.rouse(t0);
        nap.ended();
        assert!(!fake.dir().join(missing).exists(), "{missing} was created");
        if missing != "cgroup.freeze" {
            assert_eq!(fake.freeze(), "0");
        }
    }
    // no group at all (a platform without groups), and a cell that may not sleep
    let mut none = Nap::for_cell(None, true, t0);
    none.feed(Signal::Windows(true), t0, &RULES, true);
    none.feed(Signal::Windows(false), t0, &RULES, true);
    assert_eq!(
        none.feed(Signal::Tick, t0 + secs(3600), &RULES, true),
        Outcome::Kept
    );
    let fake = FakeGroup::new("maynot");
    let mut may_not = Nap::for_cell(Some(&fake.dir()), false, t0);
    may_not.feed(Signal::Windows(true), t0, &RULES, true);
    may_not.feed(Signal::Windows(false), t0, &RULES, true);
    assert_eq!(
        may_not.feed(Signal::Tick, t0 + secs(3600), &RULES, true),
        Outcome::Kept
    );
    assert_eq!(fake.freeze(), "0");
    // the freeze file alone does not write itself: a missing directory is an error, not a file
    assert!(group::freeze(&fake.root().join("nowhere")).is_err());
    assert!(!fake.root().join("nowhere").exists());
}

#[test]
fn a_hold_that_fails_switches_the_sleep_of_that_cell_off() {
    let (fake, t0) = (FakeGroup::new("fails"), Instant::now());
    let mut nap = fake.nap(t0);
    // the file cannot be written any more (also as root: it is a directory now)
    std::fs::remove_file(fake.dir().join("cgroup.freeze")).unwrap();
    std::fs::create_dir(fake.dir().join("cgroup.freeze")).unwrap();
    assert_eq!(
        nap.feed(Signal::Tick, t0 + secs(30), &RULES, true),
        Outcome::Off
    );
    assert!(!nap.asleep());
    // not tried again, whatever happens
    std::fs::remove_dir(fake.dir().join("cgroup.freeze")).unwrap();
    fake.set("cgroup.freeze", "0\n");
    nap.feed(Signal::Windows(true), t0 + secs(40), &RULES, true);
    nap.feed(Signal::Windows(false), t0 + secs(41), &RULES, true);
    assert_eq!(
        nap.feed(Signal::Tick, t0 + secs(999), &RULES, true),
        Outcome::Kept
    );
    assert_eq!(fake.freeze(), "0");
}

#[test]
fn a_cell_that_could_not_be_let_go_is_tried_again() {
    let (fake, t0) = (FakeGroup::new("stuck"), Instant::now());
    let mut nap = fake.nap(t0);
    assert_eq!(
        nap.feed(Signal::Tick, t0 + secs(30), &RULES, true),
        Outcome::Slept
    );
    std::fs::remove_file(fake.dir().join("cgroup.freeze")).unwrap();
    assert_eq!(
        nap.feed(Signal::Request, t0 + secs(31), &RULES, true),
        Outcome::Stuck
    );
    fake.set("cgroup.freeze", "1");
    assert_eq!(
        nap.feed(Signal::Tick, t0 + secs(32), &RULES, true),
        Outcome::Woke
    );
    assert_eq!(fake.freeze(), "0");
}

#[test]
fn a_group_left_held_by_a_run_before_is_let_go_at_every_start() {
    let fake = FakeGroup::new("stale");
    fake.set("cgroup.freeze", "1\n");
    fake.set("cgroup.events", "populated 0\nfrozen 1\n");
    // also for a cell that may not sleep (the switch is off now)
    let _ = Nap::for_cell(Some(&fake.dir()), false, Instant::now());
    assert_eq!(fake.freeze(), "0");
    fake.set("cgroup.events", "populated 0\nfrozen 0\n");
    assert!(!group::waits(&fake.dir()) && !group::frozen(&fake.dir()));
}

#[test]
fn the_shipped_switch_is_off_and_the_bounds_are_checked() {
    let shipped = Config::parse(SHIPPED).unwrap().sleep;
    assert_eq!(
        shipped,
        Rules {
            enabled: false,
            grace: secs(30),
            max_wakes: 6
        }
    );
    let table = "[sleep]\nenabled = false\ngrace_s = 30\nmax_wakes_per_minute = 6\n";
    assert!(SHIPPED.contains(table));
    let with = |text: &str| Config::parse(&SHIPPED.replacen(table, text, 1)).map(|c| c.sleep);
    // no table, an empty table: off
    assert_eq!(with(""), Ok(Rules::OFF));
    assert_eq!(with("[sleep]\n"), Ok(Rules::OFF));
    assert!(with("[sleep]\nenabled = true\n").unwrap().enabled);
    assert_eq!(
        with("[sleep]\ngrace_s = 4\n"),
        Err(ConfigError::Bound("grace_s"))
    );
    assert_eq!(
        with("[sleep]\ngrace_s = 3601\n"),
        Err(ConfigError::Bound("grace_s"))
    );
    for bad in [0, 61] {
        assert_eq!(
            with(&format!("[sleep]\nmax_wakes_per_minute = {bad}\n")),
            Err(ConfigError::Bound("max_wakes_per_minute"))
        );
    }
    assert_eq!(with("[sleep]\nalways = true\n"), Err(ConfigError::Syntax));
    assert_eq!(with("[sleep]\nenabled = 1\n"), Err(ConfigError::Syntax));
}

#[test]
fn only_the_kernels_wake_event_names_a_group() {
    let wake = b"change@/kernel/ultar/group/apps/foreign.apk-chat/ui\0ACTION=change\0\
        SUBSYSTEM=ultar-group\0SEQNUM=7\0GROUP=/apps/foreign.apk-chat/ui\0WAKE=1\0";
    assert_eq!(
        listen::is_wake_event(wake).as_deref(),
        Some("/apps/foreign.apk-chat/ui")
    );
    let other = b"change@/devices/x\0ACTION=change\0SUBSYSTEM=block\0GROUP=/apps/a/ui\0";
    assert_eq!(listen::is_wake_event(other), None);
    let added = b"add@/kernel/ultar/group/a\0ACTION=add\0SUBSYSTEM=ultar-group\0GROUP=/a\0";
    assert_eq!(listen::is_wake_event(added), None);
    assert_eq!(listen::is_wake_event(b"libudev\0junk"), None);
}
