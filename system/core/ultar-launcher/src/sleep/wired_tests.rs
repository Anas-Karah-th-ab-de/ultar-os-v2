//! Tests of the launcher's side of the light sleep: a launcher without processes, its group
//! tree a directory that looks like one, and one running window put in by hand.

use super::tests::{secs, FakeGroup};
use super::*;
use crate::appid::AppId;
use crate::config::Config;
use crate::instances::Instance;
use crate::launcher::{lock, Launcher};
use crate::platform::Platform;
use crate::store::Entry;
use std::sync::Arc;
use ultar_bus::messages::launcher::InstanceState;
use ultar_service::log::Logger;

pub(super) const CHAT: &str = "foreign.apk-chat";

/// A launcher (no processes) whose light sleep is `enabled`, with its group tree at `fake`
/// and one running window of [`CHAT`] put in by hand.
pub(super) fn open_launcher(fake: &FakeGroup, enabled: bool) -> Arc<Launcher> {
    let d = fake.root().display();
    let text = format!(
        "uid_first = 20000\nuid_last = 20063\n[sleep]\nenabled = {enabled}\ngrace_s = 30\n\
         max_wakes_per_minute = 2\n[paths]\nstate_dir = \"{d}/state\"\ndata_root = \"{d}/data\"\n\
         cell_root = \"{d}/cells\"\ngroup_root = \"{d}\"\nsystem_keys = \"{d}/keys\"\n\
         store_keys = \"{d}/keys\"\n"
    );
    let config = Config::parse(&text).unwrap();
    let platform = Platform::from_probe(None, None, 0, false);
    let launcher =
        Launcher::open(config, platform, PathBuf::from("/x"), Logger::discard()).unwrap();
    let key = (AppId::new(CHAT).unwrap(), Role::Ui);
    let mut core = lock(&launcher.core);
    let mut instance = Instance::new(1, None);
    instance.state = InstanceState::Running;
    instance.group = Some(fake.dir());
    let may = core.sleep.rules.enabled;
    instance.nap = Nap::for_cell(instance.group.as_deref(), may, Instant::now());
    core.instances.insert(key, instance);
    drop(core);
    launcher
}

pub(super) fn tick(launcher: &Launcher, after: u64) {
    let (restarts, _due) = std::sync::mpsc::channel();
    launcher.tick(Instant::now() + secs(after), &restarts);
}

fn apps(list: &[&str]) -> Vec<String> {
    list.iter().map(|app| (*app).to_owned()).collect()
}

/// Reports that put [`CHAT`]'s window away with nothing held.
fn put_chat_away(launcher: &Launcher) {
    launcher.sleep_report(Seen::Sound, &[]);
    launcher.sleep_report(Seen::Windows, &apps(&[CHAT]));
    launcher.sleep_report(Seen::Windows, &[]);
}

#[test]
fn the_launcher_holds_a_put_away_app_and_wakes_it_by_the_kernels_event() {
    let fake = FakeGroup::new("wired");
    let launcher = open_launcher(&fake, true);
    put_chat_away(&launcher);
    tick(&launcher, 29);
    assert_eq!(fake.freeze(), "0");
    tick(&launcher, 31);
    assert_eq!(fake.freeze(), "1");
    // an event without data in the group's own file, and events for other paths: nothing
    launcher.sleep_data("/apps/foreign.apk-chat/ui");
    for path in [
        "/apps/other/ui",
        "/apps/foreign.apk-chat",
        "../../etc",
        "",
        "/",
    ] {
        fake.set("ultar.wake", "1\n");
        launcher.sleep_data(path);
        assert_eq!(fake.freeze(), "1", "{path}");
        fake.set("ultar.wake", "0\n");
    }
    fake.set("ultar.wake", "1\n");
    launcher.sleep_data("/apps/foreign.apk-chat/ui");
    assert_eq!(fake.freeze(), "0");
    // the sound server says it plays now: no sleep, however long
    fake.set("ultar.wake", "0\n");
    launcher.sleep_report(Seen::Sound, &apps(&[CHAT]));
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0");
    launcher.sleep_report(Seen::Sound, &apps(&["other"]));
    tick(&launcher, 31);
    assert_eq!(fake.freeze(), "1");
    // the reporters are gone: awake, and asleep again only after both were heard again
    launcher.sleep_forget();
    assert_eq!(fake.freeze(), "0");
    launcher.sleep_report(Seen::Windows, &apps(&[CHAT]));
    launcher.sleep_report(Seen::Windows, &[]);
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0");
}

#[test]
fn nothing_sleeps_while_a_report_is_missing_or_the_switch_is_off() {
    // the windows are known, the sound is not: a program might be playing
    let fake = FakeGroup::new("unheard");
    let launcher = open_launcher(&fake, true);
    launcher.sleep_report(Seen::Windows, &apps(&[CHAT]));
    launcher.sleep_report(Seen::Windows, &[]);
    launcher.sleep_report(Seen::Transfer, &[]);
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0");
    // the shipped state: off
    let fake = FakeGroup::new("switch");
    let launcher = open_launcher(&fake, false);
    assert!(!launcher.sleep_enabled());
    put_chat_away(&launcher);
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0");
    launcher.run_wake_listener();
}

#[test]
fn who_shows_it_learns_which_app_sleeps_and_which_woke_too_often() {
    use ultar_bus::messages::launcher::{AppRest, Rest, RestsReply};
    let fake = FakeGroup::new("rests");
    let launcher = open_launcher(&fake, true);
    let said = |rest, wakes| RestsReply {
        enabled: true,
        apps: vec![AppRest {
            app: CHAT.into(),
            rest,
            wakes,
        }],
    };
    assert_eq!(launcher.rests(), said(Rest::Awake, 0));
    put_chat_away(&launcher);
    // the launcher of these tests allows two wake-ups a minute
    for n in 1..=3 {
        tick(&launcher, 31);
        assert_eq!(launcher.rests(), said(Rest::Asleep, n - 1));
        fake.set("ultar.wake", "1\n");
        launcher.sleep_data("/apps/foreign.apk-chat/ui");
        fake.set("ultar.wake", "0\n");
        assert_eq!(fake.freeze(), "0");
        let rest = if n < 3 { Rest::Awake } else { Rest::Throttled };
        assert_eq!(launcher.rests(), said(rest, n));
    }
    tick(&launcher, 4000);
    assert_eq!(launcher.rests(), said(Rest::Throttled, 3));
    // the person opens it: nothing to complain about any more
    launcher.sleep_report(Seen::Windows, &apps(&[CHAT]));
    assert_eq!(launcher.rests(), said(Rest::Awake, 3));
    // an app that ended is not named, and where nothing sleeps nobody is
    let key = (AppId::new(CHAT).unwrap(), Role::Ui);
    lock(&launcher.core).instances.get_mut(&key).unwrap().state = InstanceState::Stopped;
    assert_eq!(launcher.rests().apps, []);
    let launcher = open_launcher(&FakeGroup::new("rests-off"), false);
    assert_eq!(launcher.rests(), RestsReply::default());
}

#[test]
fn an_instance_that_is_not_simply_running_does_not_sleep() {
    let key = (AppId::new(CHAT).unwrap(), Role::Ui);
    for state in [InstanceState::Starting, InstanceState::Stopping] {
        let fake = FakeGroup::new("state");
        let launcher = open_launcher(&fake, true);
        lock(&launcher.core).instances.get_mut(&key).unwrap().state = state;
        put_chat_away(&launcher);
        // (a tick far ahead would end a stop; the state alone is what is looked at here)
        let mut core = lock(&launcher.core);
        let (notes, _) = Launcher::sleep_tick(&mut core, Instant::now() + secs(4000));
        assert!(notes.is_empty());
        assert_eq!(fake.freeze(), "0");
    }
    // an app that is being removed
    let fake = FakeGroup::new("removing");
    let launcher = open_launcher(&fake, true);
    lock(&launcher.core).removing.insert(key.0.clone());
    put_chat_away(&launcher);
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0");
}

#[test]
fn a_start_a_stop_the_hard_end_and_the_shutdown_let_a_sleeping_cell_go_first() {
    let key = (AppId::new(CHAT).unwrap(), Role::Ui);
    let asleep = |tag: &str| {
        let fake = FakeGroup::new(tag);
        let launcher = open_launcher(&fake, true);
        put_chat_away(&launcher);
        tick(&launcher, 31);
        assert_eq!(fake.freeze(), "1");
        (fake, launcher)
    };
    // a start of the app that runs (the shell opens it again): awake before the answer, and
    // it stays awake until its window was shown and went away again
    let (fake, launcher) = asleep("start");
    let reply = launcher.start(CHAT, Role::Ui, None).unwrap();
    assert!(reply.already);
    assert_eq!(fake.freeze(), "0");
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0");
    let (fake, launcher) = asleep("stop");
    let now = Instant::now();
    let mut core = lock(&launcher.core);
    assert!(core
        .instances
        .get_mut(&key)
        .unwrap()
        .stop(false, secs(3), now));
    assert_eq!(fake.freeze(), "0");
    drop(core);
    let (fake, launcher) = asleep("hard");
    let mut core = lock(&launcher.core);
    core.instances.get_mut(&key).unwrap().escalate(secs(3), now);
    assert_eq!(fake.freeze(), "0");
    drop(core);
    let (fake, launcher) = asleep("shutdown");
    launcher.shutdown();
    assert_eq!(fake.freeze(), "0");
    // the cell ended while it slept (ended from outside): its group is free for the next start
    let (fake, launcher) = asleep("ended");
    launcher.ended(&key, 1, ultar_bus::messages::launcher::Exit::Signal(9));
    assert_eq!(fake.freeze(), "0");
}

#[test]
fn only_the_window_of_an_app_from_another_system_may_sleep() {
    use crate::profile::ProfileName;
    let fake = FakeGroup::new("who");
    let entry = |profile| Entry {
        uid: 20000,
        profile,
        installed: true,
        version: "1".into(),
        digest: String::new(),
        granted: crate::perm::PermissionSet::EMPTY,
        signer: String::new(),
    };
    let key = |id: &str, role| (AppId::new(id).unwrap(), role);
    for enabled in [true, false] {
        let launcher = open_launcher(&fake, enabled);
        let mut core = lock(&launcher.core);
        core.store
            .state
            .put(key(CHAT, Role::Ui).0, entry(ProfileName::Foreign));
        core.store
            .state
            .put(key("files", Role::Ui).0, entry(ProfileName::System));
        core.store
            .state
            .put(key("store.game", Role::Ui).0, entry(ProfileName::Standard));
        assert_eq!(core.may_sleep(&key(CHAT, Role::Ui)), enabled);
        assert!(!core.may_sleep(&key(CHAT, Role::Service)));
        assert!(!core.may_sleep(&key("files", Role::Ui)));
        assert!(!core.may_sleep(&key("store.game", Role::Ui)));
        assert!(!core.may_sleep(&key("unknown", Role::Ui)));
    }
}
