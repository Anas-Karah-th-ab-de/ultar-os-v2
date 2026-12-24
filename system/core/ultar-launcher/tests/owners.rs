//! Whom an app runs for (OFFEN-PLAN 1.6): the person in front when it was started or opened
//! again; told only for apps without a window on the screen; ended when its person signs out.

mod common;

use common::{wait_state, World};
use ultar_bus::messages::launcher::{InstanceState as S, Role};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::shell::ShellWindows;
use ultar_launcher::Launcher;

fn session(user: Option<&str>, signed_in: &[&str]) -> SessionState {
    SessionState {
        user: user.map(str::to_owned),
        signed_in: signed_in.iter().map(|n| (*n).to_owned()).collect(),
    }
}

/// `app:person` of every app in the background.
fn owners(launcher: &Launcher) -> Vec<String> {
    let owners = launcher.owners().apps.into_iter();
    owners.map(|o| format!("{}:{}", o.app, o.person)).collect()
}

/// An app that runs until it is stopped.
fn runs(world: &World, launcher: &Launcher, id: &str, extra: &str) {
    launcher
        .install(&world.package_args(id, &["run"], extra, true))
        .unwrap();
}

#[test]
fn an_app_runs_for_the_person_who_started_it_and_ends_with_their_session() {
    let mut world = World::new("owners");
    let launcher = world.open_default();
    let service = format!(
        "[permissions]\nbackground = true\n\n[service]\nexec = \"{}\"\nargs = [\"run\"]\n\
         restart = \"on-failure\"\n",
        common::TESTAPP
    );
    runs(&world, &launcher, "notes", "");
    runs(&world, &launcher, "mail", "");
    runs(&world, &launcher, "sync", &service);
    // nobody is signed in: an app started now is nobody's
    launcher.start("mail", Role::Ui, None).unwrap();
    assert!(owners(&launcher).is_empty());

    launcher.on_people(&session(Some("anna"), &["anna"]));
    launcher.start("notes", Role::Ui, None).unwrap();
    launcher.start("sync", Role::Service, None).unwrap();
    assert_eq!(owners(&launcher), ["notes:anna", "sync:anna"]);
    // a window on the screen: the person in front uses it, nothing is told
    launcher.on_shown(ShellWindows::of(["notes"]));
    assert_eq!(owners(&launcher), ["sync:anna"]);
    launcher.on_shown(ShellWindows::default());

    // Bert signs in beside Anna: her apps go on and stay hers, until he opens one himself
    assert_eq!(
        launcher.on_people(&session(Some("bert"), &["anna", "bert"])),
        0
    );
    assert_eq!(owners(&launcher), ["notes:anna", "sync:anna"]);
    assert!(launcher.start("mail", Role::Ui, None).unwrap().already);
    assert_eq!(
        owners(&launcher),
        ["mail:bert", "notes:anna", "sync:anna"],
        "opened again by Bert"
    );

    // Anna signs out: her window ends, the background service goes on for Bert
    assert_eq!(launcher.on_people(&session(Some("bert"), &["bert"])), 1);
    wait_state(&launcher, "notes", Role::Ui, &[S::Stopped]);
    assert_eq!(owners(&launcher), ["mail:bert", "sync:bert"]);
    wait_state(&launcher, "mail", Role::Ui, &[S::Running]);

    // the last one signs out: nothing is left for the next person
    assert_eq!(launcher.on_people(&session(None, &[])), 2);
    wait_state(&launcher, "mail", Role::Ui, &[S::Stopped]);
    wait_state(&launcher, "sync", Role::Service, &[S::Stopped]);
    assert!(owners(&launcher).is_empty());
    world.close();
}

/// Locking and switching to the sign-in screen is no sign-out: everything goes on.
#[test]
fn nobody_in_front_ends_nothing() {
    let mut world = World::new("owners-lock");
    let launcher = world.open_default();
    runs(&world, &launcher, "notes", "");
    launcher.on_people(&session(Some("anna"), &["anna"]));
    launcher.start("notes", Role::Ui, None).unwrap();
    assert_eq!(launcher.on_people(&session(None, &["anna"])), 0);
    wait_state(&launcher, "notes", Role::Ui, &[S::Running]);
    assert_eq!(owners(&launcher), ["notes:anna"]);
    world.close();
}
