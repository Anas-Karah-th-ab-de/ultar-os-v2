//! Tests of what the person hears about an app that ended by itself: a launcher without
//! processes, the shipped rules of the bus and a stand-in for the notification service.

use super::*;
use crate::instances::tests::ended_as;
use crate::instances::Instance;
use crate::unsaved::tests::{Device, OFFICE};
use ultar_bus::messages::launcher::InstanceState;
use ultar_bus::messages::shell::WindowOf;

/// Longer than the launcher takes to decide.
const LATER: Duration = Duration::from_millis(2500);

fn key(app: &str, role: Role) -> Key {
    (AppId::new(app).unwrap(), role)
}

/// `app` runs, as the launcher keeps it.
fn runs(d: &Device, app: &str, role: Role) -> Key {
    let key = key(app, role);
    let mut instance = Instance::new(1, None);
    instance.state = InstanceState::Running;
    let mut core = lock(&d.launcher.core);
    core.sleep.windows.starts(&key.0);
    core.instances.insert(key.clone(), instance);
    key
}

/// The shell says that these apps have a window, and which it was asked to close.
fn windows(d: &Device, apps: &[(&str, bool)]) {
    let seen = apps.iter().map(|&(app, closing)| WindowOf {
        app,
        minimised: false,
        closing,
    });
    let seen: Vec<WindowOf<'_>> = seen.collect();
    d.launcher.windows_report(&ShellWindows::of_windows(&seen));
}

/// What the person was told until nothing more comes: the app, the title, the body.
fn told(d: &Device) -> Vec<(String, String, String)> {
    let mut all = Vec::new();
    while let Ok(post) = d.posts.recv_timeout(LATER) {
        assert_eq!(post.actions.len(), 1);
        assert_eq!(post.actions[0].id, OPEN_APP, "the button opens this app");
        assert_eq!(post.category, Category::System);
        let Body::Localized(body) = post.body else {
            panic!("no text");
        };
        all.push((post.app_id, post.title.key, body.key));
    }
    all.sort();
    all
}

fn said(app: &str, title: &str, why: &str) -> (String, String, String) {
    let why = format!("launcher.fell.{why}.why");
    (app.to_owned(), format!("launcher.fell.{title}"), why)
}

#[test]
fn every_word_has_its_texts() {
    let texts = ultar_bus::messages::launcher::PART.en;
    let known = |text: &Text| texts.contains(&format!("\n{} = ", text.key));
    for word in [Word::Crashed, Word::Ended, Word::NotStarted, Word::TooMany] {
        let post = word.post(&AppId::new("editor").unwrap(), "Editor".into());
        let Body::Localized(why) = &post.body else {
            panic!("no text");
        };
        for text in [&post.title, why, &post.actions[0].label] {
            assert!(known(text), "{text:?}");
        }
    }
}

#[test]
fn the_person_hears_of_an_end_nobody_wanted_and_of_no_other() {
    let d = Device::new("fell", true);
    let ui = |app| runs(&d, app, Role::Ui);
    let ends = |key: &Key, exit| ended_as(&d.launcher, key, "", exit);
    let shown = ["fault", "panic", "done", "asked", "term", "term.shell"];
    let keys: Vec<Key> = shown.into_iter().map(ui).collect();
    let (closed, never, no_cell) = (ui("closed"), ui("never"), ui("nocell"));
    let refused = ui("refused");
    let service = runs(&d, "service", Role::Service);
    let mut now: Vec<(&str, bool)> = shown.iter().map(|app| (*app, false)).collect();
    now.push(("closed", true));
    windows(&d, &now);
    let grace = Duration::from_secs(3);
    let asked = lock(&d.launcher.core)
        .instances
        .get_mut(&keys[3])
        .is_some_and(|i| i.stop(false, grace, Instant::now()));
    assert!(asked);
    let exits = [
        Exit::Signal(11),
        Exit::Code(101),
        Exit::Code(0),
        Exit::Signal(9),
        Exit::Signal(15),
        Exit::Code(143),
    ];
    for (key, exit) in keys.iter().zip(exits) {
        ends(key, exit);
    }
    ends(&closed, Exit::Signal(11));
    ends(&never, Exit::Code(1));
    // it told the person itself why it did not open the file
    ends(&refused, Exit::Code(EXIT_TOLD.into()));
    ends(&no_cell, Exit::Setup(3));
    ends(&service, Exit::Signal(11));
    let all = [
        said("fault", "crashed", "crashed"),
        said("never", "not_opened", "ended"),
        said("nocell", "not_opened", "not_started"),
        said("panic", "crashed", "crashed"),
    ];
    assert_eq!(told(&d), all);
}

/// A program for Windows ends with any code when the person quits it, an Android app that is done
/// with `SIGKILL`.
#[test]
fn programs_of_other_systems_end_in_their_own_ways() {
    let d = Device::new("foreign", true);
    let shown = [
        ("foreign.exe-quit", 3),
        ("foreign.exe-fault", 139),
        ("foreign.apk-done", 137),
        ("foreign.apk-bad", 1),
        ("foreign.deb-bad", 3),
    ];
    let keys = shown.map(|(app, _)| runs(&d, app, Role::Ui));
    let never = ["foreign.exe-any", "foreign.exe-never"].map(|app| runs(&d, app, Role::Ui));
    windows(&d, &shown.map(|(app, _)| (app, false)));
    for (key, (_, code)) in keys.iter().zip(shown) {
        ended_as(&d.launcher, key, "", Exit::Code(code));
    }
    // (what the number says for an app of the system it does not say here)
    for (key, code) in never.iter().zip([EXIT_TOLD.into(), 3]) {
        ended_as(&d.launcher, key, "", Exit::Code(code));
    }
    let all = [
        said("foreign.apk-bad", "crashed", "crashed"),
        said("foreign.deb-bad", "crashed", "crashed"),
        said("foreign.exe-any", "not_opened", "ended"),
        said("foreign.exe-fault", "crashed", "crashed"),
        said("foreign.exe-never", "not_opened", "ended"),
    ];
    assert_eq!(told(&d), all);
}

#[test]
fn the_app_is_named_and_the_button_opens_it_again() {
    let d = Device::new("again", true);
    let office = runs(&d, OFFICE, Role::Ui);
    windows(&d, &[(OFFICE, false)]);
    ended_as(&d.launcher, &office, "", Exit::Code(1));
    let post = d.posts.recv_timeout(LATER).unwrap();
    let name = vec![TextArg::Verbatim("Büro".to_owned())];
    assert_eq!((&*post.app_id, post.title.args), (OFFICE, name));
    let button = &post.actions[0];
    let label = Text::key("launcher.fell.again");
    assert_eq!((&*button.id, &button.label), (OPEN_APP, &label));
    // it falls again within the minute: they know
    runs(&d, OFFICE, Role::Ui);
    ended_as(&d.launcher, &office, "", Exit::Code(1));
    assert_eq!(told(&d), []);
}

#[test]
fn who_opened_it_again_or_went_away_hears_nothing() {
    let d = Device::new("gone", true);
    let office = runs(&d, OFFICE, Role::Ui);
    ended_as(&d.launcher, &office, "", Exit::Signal(6));
    runs(&d, OFFICE, Role::Ui);
    assert_eq!(told(&d), [], "it runs again");
    ended_as(&d.launcher, &office, "", Exit::Signal(6));
    lock(&d.launcher.core).stopping = true;
    assert_eq!(told(&d), [], "the device goes off");
}

/// `foreign` says itself that the app had no memory left; any other end the launcher says.
#[test]
fn what_another_service_says_is_not_said_twice() {
    let d = Device::new("memory", true);
    let full = "java.lang.OutOfMemoryError: Failed to allocate";
    for (app, line) in [("foreign.apk-full", full), ("foreign.apk-bad", "bad")] {
        let key = runs(&d, app, Role::Ui);
        ended_as(&d.launcher, &key, line, Exit::Signal(6));
    }
    assert_eq!(told(&d), [said("foreign.apk-bad", "not_opened", "ended")]);
}

#[test]
fn a_start_the_launcher_refuses_is_said_where_the_shell_cannot_know_why() {
    let d = Device::new("refused", true);
    let refuses = |app, role, error| d.launcher.start_refused(app, role, error);
    refuses("full", Role::Ui, LaunchError::Limit);
    let disk = LaunchError::Storage(crate::store::StateError::Exhausted);
    refuses("disk", Role::Ui, disk);
    refuses("service", Role::Service, LaunchError::Limit);
    let quiet = [
        LaunchError::StartFailed,
        LaunchError::NoOpen,
        LaunchError::Nobody,
        LaunchError::ShuttingDown,
        LaunchError::Invalid,
    ];
    for error in quiet {
        refuses("quiet", Role::Ui, error);
    }
    let all = [
        said("disk", "not_opened", "not_started"),
        said("full", "not_opened", "too_many"),
    ];
    assert_eq!(told(&d), all);
}
