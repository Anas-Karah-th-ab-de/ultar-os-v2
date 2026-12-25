//! "Your usual" (OFFEN-PLAN 5.3b) on a real broker with the shipped rules: the places of the
//! windows are kept with the apps and told to the shell before the apps start, the app in front
//! starts last; without a shell that knows places (the phone) the apps open all the same. What
//! the person asked for here opens with the shell's sign, what a flow or another device asked for
//! without it.

mod log_sink;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use ultar_agentd::toolbox::BusTools;
use ultar_agentd::tools::{Call, Limits, Toolbox};
use ultar_bus::messages::agent::StepOutcome;
use ultar_bus::messages::launcher::{
    AppStatus, InstanceState, InstanceStatus, List, ListReply, Role, Start, StartReply,
};
use ultar_bus::messages::shell_places::{
    AppPlace, Arrange, ArrangeReply, Places, PlacesReply, Spot,
};
use ultar_bus::messages::shell_sign::{Sign, SignReply};
use ultar_svckit::testkit::World;

const SHIPPED: &str = include_str!("../../../../rootfs/etc/ultar/bus-policy.toml");

fn app(id: &str) -> AppStatus {
    AppStatus {
        app: id.into(),
        uid: 20_001,
        profile: "app".into(),
        version: "1".into(),
        instances: vec![InstanceStatus {
            role: Role::Ui,
            state: InstanceState::Running,
            pid: 1,
            restarts: 0,
            last_exit: None,
        }],
        size_bytes: None,
    }
}

fn place(app: &str, spot: Spot) -> AppPlace {
    AppPlace {
        app: app.into(),
        spot,
        display: 0,
        workspace: 0,
    }
}

/// What the launcher and the shell were told, in order.
type Told = Arc<Mutex<Vec<String>>>;

fn launcher(world: &World, told: &Told) {
    let told = told.clone();
    world.serve("system.launcher", "launcher", move |request| {
        if request.decode::<List>().is_ok() {
            let apps = ["calc", "editor", "files"].map(app).to_vec();
            let _ = request.reply(&ListReply { apps });
        } else if let Ok(start) = request.decode::<Start>() {
            let sign = start.activation_token.map(|_| " with the sign");
            let line = format!("start {}{}", start.app, sign.unwrap_or_default());
            told.lock().unwrap().push(line);
            let _ = request.reply(&StartReply {
                state: InstanceState::Running,
                pid: 1,
                already: false,
                opened: false,
            });
        }
    });
}

fn shell(world: &World, told: &Told) {
    let told = told.clone();
    world.serve("system.shell", "shell", move |request| {
        if request.decode::<Places>().is_ok() {
            let windows = vec![
                place("files", Spot::Left), // physical
                place("calc", Spot::Full),
            ];
            let _ = request.reply(&PlacesReply { windows });
        } else if request.decode::<Sign>().is_ok() {
            let _ = request.reply(&SignReply { token: Some(7) });
        } else if let Ok(ask) = request.decode::<Arrange>() {
            let line = ask
                .windows
                .iter()
                .map(|w| format!("{} {:?}", w.app, w.spot));
            told.lock().unwrap().extend(line);
            let _ = request.reply(&ArrangeReply { ok: true });
        }
    });
}

/// Keeps what is open as "Work" and starts it; what was told on the way, and the last answer.
fn kept_and_started(tag: &str, desktop: bool, limits: Limits) -> (Vec<String>, String) {
    let who = ["system.agentd", "system.launcher", "system.shell"];
    let world = World::new(tag, SHIPPED, &who);
    let told = Told::default();
    launcher(&world, &told);
    if desktop {
        shell(&world, &told);
    }
    let client = world.client("system.agentd");
    let log = log_sink::LogSink::new(&world.dir);
    let dir = world.subdir("kept");
    let tools = BusTools {
        client: &client,
        reach: String::new(),
        lately: String::new(),
        id: 1,
        shown: String::new(),
        limits,
        flows: Some(ultar_agentd::flows::Store::open(&dir)),
        memory: None,
        stop: Arc::new(AtomicBool::new(false)),
        audit: ultar_agentd::audit::Audit::to_logd(&log.path),
        undo: None,
        vain: Default::default(),
    };
    let work = [("name", "Work")];
    let (outcome, words) = tools.run(&Call::new("usual_save", &work));
    assert_eq!(outcome, StepOutcome::Done, "{words}");
    let (outcome, words) = tools.run(&Call::new("start_usual", &work));
    assert_eq!(outcome, StepOutcome::Done, "{words}");
    let told = told.lock().unwrap().clone();
    (told, words)
}

#[test]
fn the_windows_places_are_told_before_the_apps_start_and_the_one_in_front_starts_last() {
    let (told, _) = kept_and_started("usual-desktop", true, Limits::default());
    let expected = [
        "files Left", // physical
        "calc Full",
        "start editor with the sign",
        "start files with the sign",
        "start calc with the sign",
    ];
    assert_eq!(told, expected);
}

/// Nobody at this device asked for it just now: the windows open behind what somebody works in.
#[test]
fn what_a_flow_or_another_device_starts_has_no_sign() {
    let limits = Limits {
        from_outside: true,
        ..Limits::default()
    };
    let (told, _) = kept_and_started("usual-outside", true, limits);
    assert_eq!(told[2..], ["start editor", "start files", "start calc"]);
}

#[test]
fn without_a_shell_that_knows_places_the_apps_open_as_usual() {
    let (told, words) = kept_and_started("usual-phone", false, Limits::default());
    assert_eq!(told, ["start calc", "start editor", "start files"]);
    assert_eq!(words, "opened: calc, editor, files");
}
