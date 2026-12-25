//! Woken by a call: the first call is answered with everything the followed topics already
//! said (who is in front) – with the real broker, the real `ultar-calendard` and a stand-in
//! service manager that starts it when the broker asks.

use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::calendar::{Add, CalendarOutcome, Date, Day};
use ultar_bus::messages::init::{Wake, WakeOutcome, WakeReply};
use ultar_bus::messages::settings;
use ultar_svckit::testkit::{is_root, wait_until, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.init"
register = ["init"]

[[rule]]
identity = "system.calendard"
register = ["calendar"]
publish = ["calendar.changed"]
subscribe = ["session.state", "settings.changed", "account.removed"]
call = ["settings.get", "notify.post"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]

[[rule]]
identity = "app.calendar"
call = ["calendar.day", "calendar.add"]
"#;

const TODAY: Date = Date {
    year: 2026,
    month: 12,
    day: 2,
};

fn start(world: &World) -> Child {
    let token = world.subdir("t").join("calendard.token");
    std::fs::write(&token, "system.calendard").unwrap();
    std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ultar-calendard"));
    cmd.arg("--bus")
        .arg(&world.socket)
        .arg("--token-file")
        .arg(&token)
        .arg("--dir")
        .arg(world.subdir("books"))
        .env("ULTAR_IDLE_STOP", "5")
        .stdin(Stdio::null());
    if is_root() {
        cmd.arg("--allow-root");
    }
    cmd.spawn().unwrap()
}

/// The broker also asks about published topics ("topic:<name>"): here it is woken by its own
/// call only.
fn by_call(service: &str) -> bool {
    service == "calendar"
}

/// The settings service: without its answer the calendar asks again for a while and stays.
fn settings(world: &World) {
    world.serve("system.settingsd", "settings", |request| {
        let _ = request.respond::<settings::Get>(|_| Ok(settings::GetReply { value: None }));
    });
}

/// A service manager that starts the calendar when the broker asks for it; the runs so far.
fn manager(world: &Arc<World>) -> Arc<Mutex<Vec<Child>>> {
    let runs: Arc<Mutex<Vec<Child>>> = Arc::default();
    let (w, r) = (world.clone(), runs.clone());
    world.serve("system.init", "init", move |request| {
        let _ = request.respond::<Wake>(|wake| {
            let outcome = if by_call(&wake.service) {
                r.lock().unwrap().push(start(&w));
                WakeOutcome::Coming
            } else {
                WakeOutcome::Nobody
            };
            Ok(WakeReply { outcome })
        });
    });
    runs
}

#[test]
fn the_call_that_wakes_it_is_answered_for_the_person_in_front() {
    let ids = [
        "system.init",
        "system.calendard",
        "system.settingsd",
        "app.calendar",
    ];
    let world = Arc::new(World::new("cal-woken", POLICY, &ids));
    settings(&world);
    let runs = manager(&world);
    // said before the service ever ran: it must know it when the first call arrives
    world.person_in_front(Some("mona"));
    let app = world.client("app.calendar");
    for round in 1..=3usize {
        let add = Add {
            date: TODAY,
            start_minute: 600 + round as u16,
            duration_minutes: 30,
            title: format!("Termin {round}"),
        };
        // one call, no second try: it wakes the service and is answered by it
        let reply = app
            .call(&add, WAIT)
            .expect("the call waited for the service");
        assert!(
            matches!(reply.outcome, CalendarOutcome::Done(_)),
            "round {round}: {:?}",
            reply.outcome
        );
        assert_eq!(runs.lock().unwrap().len(), round);
        let day = app.call(&Day { date: TODAY }, WAIT).unwrap();
        assert_eq!(
            day.events.len(),
            round,
            "what was added before is still there"
        );
        // quiet: it leaves with success; the next round wakes it again
        let mut code = None;
        assert!(wait_until(Duration::from_secs(15), || {
            code = runs.lock().unwrap()[round - 1].try_wait().unwrap();
            code.is_some()
        }));
        assert!(code.unwrap().success());
    }
}
