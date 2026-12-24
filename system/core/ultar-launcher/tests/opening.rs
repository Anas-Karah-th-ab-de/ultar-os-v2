//! The desktop shell's request: a start may carry a URI (handed to a fresh
//! instance as data) and ask for another window; both are checked strictly.

mod common;

use common::{wait_state, Collector, World};
use ultar_bus::messages::launcher::{InstanceState as S, Role, TakeOpeningReply, MAX_URI};
use ultar_launcher::error::LaunchError;
use ultar_launcher::open::Opening;

const SCHEMES: &str = "[open]\nschemes = [\"trash\", \"settings\"]\n";

fn uri(text: &str) -> Opening {
    Opening {
        token: Some(4),
        uri: Some(text.to_owned()),
        new_window: false,
    }
}

fn new_window() -> Opening {
    Opening {
        new_window: true,
        ..Opening::default()
    }
}

#[test]
fn a_fresh_instance_gets_the_uri_as_data() {
    let mut world = World::new("open-uri");
    let collector = Collector::listen(&world.path("out.sock"));
    let launcher = world.open_default();
    launcher
        .install(&world.package_args("viewer", &["info"], SCHEMES, true))
        .unwrap();
    // spaces, quotes and `$` stay data: no shell, no command line
    let text = "settings://network?name=a b'$(true)";
    let reply = launcher
        .start_opening("viewer", Role::Ui, &uri(text))
        .unwrap();
    assert!(reply.opened && !reply.already, "{reply:?}");
    let line = collector
        .wait_for("app-viewer", "TESTAPP uid=")
        .expect("no output line");
    assert!(line.contains(&format!("uri=[{text}]")), "{line}");
    assert!(line.contains("token=4"), "{line}");
    wait_state(&launcher, "viewer", Role::Ui, &[S::Stopped, S::Crashed]);
    // a start without a URI hands none
    let reply = launcher.start("viewer", Role::Ui, None).unwrap();
    assert!(!reply.opened);
}

/// `[open] page_arg`: the page of the URI also reaches the app as its own argument (the
/// Settings app takes `--area <page>`), only as a checked word.
#[test]
fn a_page_argument_follows_the_uri() {
    let mut world = World::new("open-page");
    let collector = Collector::listen(&world.path("out.sock"));
    let launcher = world.open_default();
    let open = "[open]\nschemes = [\"settings\"]\npage_arg = \"--area\"\n";
    launcher
        .install(&world.package_args("viewer", &["info"], open, true))
        .unwrap();
    let reply = launcher
        .start_opening("viewer", Role::Ui, &uri("settings://network/vpn"))
        .unwrap();
    assert!(reply.opened, "{reply:?}");
    let line = collector
        .wait_for("app-viewer", "TESTAPP uid=")
        .expect("no output line");
    assert!(line.contains("uri=[settings://network/vpn]"), "{line}");
    assert!(line.contains("args=[--area network]"), "{line}");
    wait_state(&launcher, "viewer", Role::Ui, &[S::Stopped, S::Crashed]);
    // a page that is no word becomes no argument
    launcher
        .start_opening("viewer", Role::Ui, &uri("settings://--help"))
        .unwrap();
    let line = collector
        .wait_for("app-viewer", "uri=[settings://--help]")
        .expect("no second line");
    assert!(line.contains("args=[]"), "{line}");
}

#[test]
fn uris_are_checked_before_anything_starts() {
    let mut world = World::new("open-refused");
    let launcher = world.open_default();
    launcher
        .install(&world.package("viewer", "1.0.0", SCHEMES, true))
        .unwrap();
    launcher
        .install(&world.package("plain", "1.0.0", "", true))
        .unwrap();
    let long = format!("trash:///{}", "a".repeat(MAX_URI));
    let refused = [
        ("viewer", Role::Ui, "http://example.org/".to_owned()),
        ("viewer", Role::Ui, "TRASH:///".to_owned()),
        ("viewer", Role::Ui, "trash:///a\nb".to_owned()),
        ("viewer", Role::Ui, "trash:///\u{1b}[2J".to_owned()),
        ("viewer", Role::Ui, "trash:///\0".to_owned()),
        ("viewer", Role::Ui, "trash:///\u{7f}".to_owned()),
        ("viewer", Role::Ui, "trash:///\u{85}".to_owned()),
        ("viewer", Role::Ui, String::new()),
        ("viewer", Role::Ui, "no-scheme".to_owned()),
        ("viewer", Role::Ui, long),
        ("viewer", Role::Service, "trash:///".to_owned()),
        ("plain", Role::Ui, "trash:///".to_owned()),
    ];
    for (app, role, text) in refused {
        assert!(
            matches!(
                launcher.start_opening(app, role, &uri(&text)),
                Err(LaunchError::Invalid)
            ),
            "{app} {text:?}"
        );
    }
    assert!(
        launcher.list().iter().all(|a| a.instances.is_empty()),
        "nothing was started"
    );
    assert!(matches!(
        launcher.start_opening("nothing", Role::Ui, &uri("trash:///")),
        Err(LaunchError::UnknownApp)
    ));
    let longest = format!("trash:///{}", "a".repeat(MAX_URI - "trash:///".len()));
    let reply = launcher
        .start_opening("viewer", Role::Ui, &uri(&longest))
        .unwrap();
    assert!(reply.opened);
    launcher.stop("viewer", Role::Ui).unwrap();
    wait_state(&launcher, "viewer", Role::Ui, &[S::Stopped]);
}

#[test]
fn a_running_instance_is_raised_or_the_open_is_refused() {
    let mut world = World::new("open-running");
    let launcher = world.open_default();
    launcher
        .install(&world.package("single", "1.0.0", SCHEMES, true))
        .unwrap();
    let multi = format!("{SCHEMES}multi_window = true\n");
    launcher
        .install(&world.package("multi", "1.0.0", &multi, true))
        .unwrap();
    for app in ["single", "multi"] {
        let first = launcher.start(app, Role::Ui, None).unwrap();
        assert!(!first.already && !first.opened);
    }
    // one window only: the running one is raised
    let raised = launcher
        .start_opening("single", Role::Ui, &new_window())
        .unwrap();
    assert!(raised.already && !raised.opened, "{raised:?}");
    // a URI or a second window would have to reach the running app
    for (app, opening) in [
        ("single", uri("trash:///")),
        ("multi", uri("settings://x")),
        ("multi", new_window()),
    ] {
        assert!(
            matches!(
                launcher.start_opening(app, Role::Ui, &opening),
                Err(LaunchError::NoOpen)
            ),
            "{app} {opening:?}"
        );
    }
    // the check comes first: an undeclared scheme stays invalid
    assert!(matches!(
        launcher.start_opening("single", Role::Ui, &uri("http://x")),
        Err(LaunchError::Invalid)
    ));
    assert_eq!(LaunchError::NoOpen.code(), 12);
    for app in ["single", "multi"] {
        launcher.stop(app, Role::Ui).unwrap();
        wait_state(&launcher, app, Role::Ui, &[S::Stopped]);
    }
}

/// OFFEN-PLAN 6.13 (b): an app that says so (`[open] running`) gets an address while it runs –
/// it alone, once, with the token of the action; its process stays the same.
#[test]
fn a_running_app_that_takes_addresses_gets_them() {
    let mut world = World::new("open-handed");
    let launcher = world.open_default();
    let open = format!("{SCHEMES}running = true\n");
    launcher
        .install(&world.package("viewer", "1.0.0", &open, true))
        .unwrap();
    let nothing = TakeOpeningReply::default();
    let first = launcher.start("viewer", Role::Ui, None).unwrap();
    assert_eq!(launcher.take_opening("app.viewer"), nothing);
    let reply = launcher
        .start_opening("viewer", Role::Ui, &uri("settings://wifi"))
        .unwrap();
    assert!(reply.opened && reply.already, "{reply:?}");
    assert_eq!(reply.pid, first.pid);
    for stranger in ["app.other", "system.shell", "viewer", "app."] {
        assert_eq!(launcher.take_opening(stranger), nothing, "{stranger}");
    }
    let taken = launcher.take_opening("app.viewer");
    assert_eq!(taken.uri.as_deref(), Some("settings://wifi"));
    assert_eq!(taken.activation_token, Some(4));
    assert_eq!(launcher.take_opening("app.viewer"), nothing, "once");
    // an undeclared scheme stays refused; one window only: a second one is the first one raised
    let refused = launcher.start_opening("viewer", Role::Ui, &uri("http://x"));
    assert!(matches!(refused, Err(LaunchError::Invalid)));
    let raised = launcher
        .start_opening("viewer", Role::Ui, &new_window())
        .unwrap();
    assert!(raised.already && !raised.opened, "{raised:?}");
    assert_eq!(launcher.take_opening("app.viewer"), nothing);
    launcher.stop("viewer", Role::Ui).unwrap();
    wait_state(&launcher, "viewer", Role::Ui, &[S::Stopped]);
}

/// OFFEN-PLAN 2.7: an app of one process (the browser: its profile belongs to one) that has more
/// windows or tabs hears of both, an address and the wish for another window.
#[test]
fn a_running_app_of_one_process_hears_that_another_window_is_wanted() {
    let mut world = World::new("open-one-process");
    let launcher = world.open_default();
    let open = format!("{SCHEMES}multi_window = true\nrunning = true\n");
    launcher
        .install(&world.package("viewer", "1.0.0", &open, true))
        .unwrap();
    let first = launcher.start("viewer", Role::Ui, None).unwrap();
    for (opening, heard) in [
        (new_window(), "trash:"),
        (uri("settings://wifi"), "settings://wifi"),
    ] {
        let reply = launcher
            .start_opening("viewer", Role::Ui, &opening)
            .unwrap();
        assert!(reply.opened && reply.already, "{reply:?}");
        assert_eq!(reply.pid, first.pid);
        let taken = launcher.take_opening("app.viewer");
        assert_eq!(taken.uri.as_deref(), Some(heard));
        assert_eq!(taken.activation_token, opening.token);
    }
    launcher.stop("viewer", Role::Ui).unwrap();
    wait_state(&launcher, "viewer", Role::Ui, &[S::Stopped]);
}

/// `[open] extra_process`: a URI or another window reaches the app that runs, as a further
/// process in its cell; the app runs as long as one of them does and stops as a whole.
#[test]
fn a_running_app_gets_further_windows_in_its_cell() {
    let mut world = World::new("open-more");
    let collector = Collector::listen(&world.path("out.sock"));
    // a long grace: a window the stop does not reach would hold it up for all of it
    let launcher = world.open_default_with_grace(20_000);
    let open = format!("{SCHEMES}multi_window = true\nextra_process = true\n");
    launcher
        .install(&world.package_args("viewer", &["window"], &open, true))
        .unwrap();
    let line = |text: &str| {
        let line = collector.wait_for("app-viewer", text);
        line.unwrap_or_else(|| panic!("no line with {text}"))
    };
    // the first window closes after a second
    let first = launcher.start_opening("viewer", Role::Ui, &uri("trash:///short"));
    assert!(first.is_ok_and(|r| r.opened && !r.already));
    line("uri=[trash:///short]");
    let text = "settings://a b'$(true)";
    let second = launcher
        .start_opening("viewer", Role::Ui, &uri(text))
        .unwrap();
    assert!(second.opened && second.already, "{second:?}");
    let second = line(&format!("uri=[{text}]"));
    assert!(second.contains(" token=4 "), "{second}");
    let third = launcher
        .start_opening("viewer", Role::Ui, &new_window())
        .unwrap();
    assert!(third.opened && third.already, "{third:?}");
    let third = line("uri=[]");
    // neither the URI nor the token of an earlier window
    assert!(third.contains(" token= "), "{third}");
    // checked as before a fresh start
    let undeclared = launcher.start_opening("viewer", Role::Ui, &uri("http://x"));
    assert!(matches!(undeclared, Err(LaunchError::Invalid)));
    std::thread::sleep(std::time::Duration::from_millis(1500));
    wait_state(&launcher, "viewer", Role::Ui, &[S::Running]);
    // raised as ever when nothing is to be opened
    let raised = launcher.start("viewer", Role::Ui, None).unwrap();
    assert!(raised.already && !raised.opened);
    // a plain stop reaches every window at once, not only after the grace time
    let begun = std::time::Instant::now();
    launcher.stop("viewer", Role::Ui).unwrap();
    wait_state(&launcher, "viewer", Role::Ui, &[S::Stopped]);
    assert!(begun.elapsed() < std::time::Duration::from_secs(10));
    // and the next start is a fresh one
    let fresh = launcher.start_opening("viewer", Role::Ui, &uri("trash:///short"));
    assert!(fresh.is_ok_and(|r| r.opened && !r.already));
}
