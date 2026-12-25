//! End-to-end run of the Settings app against the real settings service under the service
//! manager: `ultar-init` (not PID 1) starts the **shipped** definitions of logd, bus and settingsd
//! (paths moved below a work directory, settingsd with a laptop-with-modem profile), each as its
//! own user. The app runs headless with its real bus ports as `app.settings` and opens every area
//! in Arabic, English and German: no page may say "not available in this version", every
//! settingsd page must show its rows (no "could not be read"), no label may be an untranslated
//! key, the wide sidebar shows the six group headings, the search finds a row of Sharing, a
//! setting nothing follows yet is disabled with its note and stores nothing, and every setting
//! that takes effect is changed through its page and checked where it takes effect
//! (`settingstest/wired.rs`; the volume service runs too). Last line: `SETTINGS: ALLES OK` or
//! `SETTINGS: FEHLER <what>`.
//!
//! ```text
//! settingstest --bin DIR --work DIR [--group-root DIR]
//! ```

#[path = "settingstest/access_visual.rs"]
mod access_visual;
#[path = "settingstest/apps.rs"]
mod apps;
#[path = "settingstest/setup.rs"]
mod setup;
#[path = "settingstest/wired.rs"]
mod wired;
#[path = "settingstest/wired_users.rs"]
mod wired_users;

use setup::Run;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use ultar_bus::messages::init::{Exit, ServiceState, Status};
use ultar_bus::messages::settings::{Get, ListRequest, SettingValue};
use ultar_bus::Client;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::{index_of, PageKind, AREAS, GROUPS};
use ultar_settings::service::bus::{
    BusAccount, BusDevices, BusDisplay, BusSettings, BusStatus, BusUpdate, ClipboardQueue,
    DocumentsFiles,
};
use ultar_settings::service::Ports;
use ultar_settings::App;
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

const WAIT: Duration = Duration::from_secs(120);

fn wait<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> Result<T, String> {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(v) = f() {
            return Ok(v);
        }
        if Instant::now() > deadline {
            return Err(what.to_owned());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The services that run, or ran until nobody needed them any more (`idle_stop`: the volume
/// service without a drive).
fn running(admin: &Client) -> usize {
    let rests = |state, exit| state == ServiceState::Resting && exit == Some(Exit::Code(0));
    admin
        .call(&Status {}, Duration::from_secs(5))
        .map(|r| {
            r.services
                .iter()
                .filter(|s| s.state == ServiceState::Running || rests(s.state, s.last_exit))
                .count()
        })
        .unwrap_or(0)
}

fn ports(bus: &Client, run: &Run) -> Ports {
    Ports {
        os_release: None,
        settings: Box::new(BusSettings::new(bus.clone())),
        display: Box::new(BusDisplay::new(bus.clone())),
        devices: Box::new(BusDevices(bus.clone())),
        update: Box::new(BusUpdate::new(bus.clone())),
        account: Box::new(BusAccount(bus.clone())),
        net: Box::new(ultar_settings::service::net::BusNet::new(bus.clone())),
        mesh: Box::new(ultar_settings::service::mesh::BusMesh::new(bus)),
        foreign: Box::new(ultar_settings::service::foreign::BusForeign::new(bus)),
        assistant: ultar_settings::service::AssistantPorts {
            cloud: Box::new(ultar_settings::service::cloud::BusCloud::new(bus)),
            voice: Box::new(ultar_settings::service::voice::BusVoice::new(bus)),
            models: Box::new(ultar_settings::service::models::BusModels::new(bus)),
            flows: Box::new(ultar_settings::service::flows::BusFlows::new(bus)),
            memory: Box::new(ultar_settings::service::memory::BusMemory::new(bus)),
        },
        status: Box::new(BusStatus::new(bus)),
        system: Box::new(ultar_settings::service::system::BusSystem::new(bus.clone())),
        files: Box::new(DocumentsFiles {
            dir: run.at("documents"),
        }),
        picker: Box::new(ultar_settings::service::picker::BusPicker::new(bus)),
        clipboard: Box::new(ClipboardQueue::default()),
    }
}

fn open(bus: &Client, run: &Run, lang: Lang, size: Size, area: usize) -> Result<App, String> {
    let tr = ultar_settings::i18n::translator(lang, Some(&run.at("catalogs")));
    let env = PaintEnv::new(lang, ThemeKind::Dark);
    let ui = Ui::new(env, InputMode::Pointer, size, tr).map_err(|e| format!("ui {e:?}"))?;
    App::new(ui, ports(bus, run), area).map_err(|e| format!("app {e:?}"))
}

/// Every name, value and description of the screen-reader tree, translated.
fn texts(app: &mut App) -> Vec<String> {
    let tree = app.ui.a11y_tree();
    let tr = app.ui.translator().clone();
    tree.iter()
        .flat_map(|n| [n.name.clone(), n.value.clone(), n.description.clone()])
        .flatten()
        .map(|l| l.resolve(&tr).into_owned())
        .collect()
}

/// The rows of `panel` the page shows are on screen; a panel that shows none (rows that apply
/// to other devices, e.g. mobile data without a modem) says so instead of an empty page.
fn panel_rows(app: &mut App, panel: &str) -> Result<(), String> {
    let first = app.state.shown_rows(panel).first().map(|(i, _)| *i);
    match first {
        Some(i) if app.view.node(Act::PanelItem(i)).is_none() => Err("no rows".into()),
        Some(_) => Ok(()),
        None if ultar_settings::view::has_top(panel) => Ok(()),
        None => {
            let empty = app
                .ui
                .translator()
                .t("app.settings.panel.planned_only")
                .into_owned();
            if texts(app).contains(&empty) {
                Ok(())
            } else {
                Err("no rows and no empty state".into())
            }
        }
    }
}

/// Opens one area in a running app and checks its page.
fn page(app: &mut App, lang: Lang, area: usize) -> Result<(), String> {
    let id = AREAS[area].id;
    let what = |msg: &str| format!("{lang:?} {id}: {msg}");
    app.open_area(area).map_err(|e| what(&format!("{e:?}")))?;
    if app.state.area != area || app.state.page() == PageKind::NoService {
        return Err(what("not opened or no service"));
    }
    let tr = app.ui.translator().clone();
    let mut banned = vec![
        tr.t("app.settings.no_service").into_owned(),
        tr.t("app.settings.no_service.sub").into_owned(),
    ];
    if let PageKind::Panel(panel) = app.state.page() {
        banned.push(tr.t("app.settings.panel.unavailable").into_owned());
        panel_rows(app, panel).map_err(|e| what(&e))?;
    }
    for text in texts(app) {
        if banned.contains(&text) {
            return Err(what(&format!("shows {text:?}")));
        }
        if text.starts_with("settings.") || text.starts_with("app.settings.") {
            return Err(what(&format!("untranslated {text}")));
        }
    }
    Ok(())
}

/// Every area in every language: on a wide window, the mobile network on a phone-sized one.
fn every_page(bus: &Client, run: &Run) -> Result<(), String> {
    let cellular = index_of("cellular").ok_or("cellular")?;
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let mut wide = open(bus, run, lang, Size::new(1280.0, 800.0), 0)?;
        let mut phone = open(bus, run, lang, Size::new(360.0, 712.0), 0)?;
        for area in 0..AREAS.len() {
            let app = if area == cellular {
                &mut phone
            } else {
                &mut wide
            };
            page(app, lang, area)?;
        }
        println!(
            "SETTINGS: {lang:?}: all {} pages open, none unavailable",
            AREAS.len()
        );
    }
    Ok(())
}

fn press(app: &mut App, key: Key) -> Result<(), String> {
    let event = Event::Key {
        key,
        modifiers: Modifiers::NONE,
    };
    app.handle(event).map(|_| ()).map_err(|e| format!("{e:?}"))
}

fn click(app: &mut App, node: ultar_ui::ui::NodeId) -> Result<(), String> {
    app.ui.layout();
    let pos = app.ui.rect(node).ok_or("no rect")?.center();
    for event in [
        Event::PointerMove { pos },
        Event::PointerDown {
            pos,
            button: PointerButton::Primary,
        },
        Event::PointerUp {
            pos,
            button: PointerButton::Primary,
        },
    ] {
        app.handle(event).map_err(|e| format!("{e:?}"))?;
    }
    Ok(())
}

/// The grouped sidebar, the search and a switch nothing follows yet.
fn sidebar(bus: &Client, admin: &Client, run: &Run) -> Result<(), String> {
    let displays = index_of("displays").ok_or("displays")?;
    let mut app = open(bus, run, Lang::En, Size::new(1280.0, 800.0), displays)?;
    let nav = app.view.nav.ok_or("no sidebar")?;
    let children = app.ui.children(nav).len();
    if children != app.view.nav_areas.len() + GROUPS.len() {
        return Err(format!("sidebar: {children} rows"));
    }
    let search = app.view.search.ok_or("no search")?;
    click(&mut app, search)?;
    for c in "ssh".chars() {
        press(&mut app, Key::Char(c))?;
    }
    let sharing = index_of("sharing").ok_or("sharing")?;
    if app.view.nav_areas != [sharing] {
        let found: Vec<&str> = app.view.nav_areas.iter().map(|&i| AREAS[i].id).collect();
        return Err(format!("search {:?}: {found:?}", app.state.query));
    }
    press(&mut app, Key::Enter)?;
    let panel = app.state.panel("sharing").ok_or("sharing panel")?.clone();
    let row = panel
        .items
        .iter()
        .position(|i| i.key == "sharing.screen")
        .ok_or("sharing.screen row")?;
    // Nothing shares the screen in this version: its row is not offered (only the developer
    // option „show planned settings" lists it, disabled), and nothing is stored.
    if app
        .state
        .shown_rows("sharing")
        .iter()
        .any(|(i, _)| *i == row)
    {
        return Err("screen sharing is offered although nothing follows it".into());
    }
    let get = Get {
        key: "sharing.screen".into(),
    };
    let value = admin
        .call(&get, Duration::from_secs(5))
        .map_err(|e| format!("get {e}"))?;
    if value.value != Some(SettingValue::Flag(false)) {
        return Err(format!("sharing.screen is {:?}", value.value));
    }
    println!("SETTINGS: grouped sidebar, search \"ssh\" -> Sharing, screen sharing not offered");
    Ok(())
}

/// Values per person (OFFEN-PLAN 1.6): the session service says who is in front; each person
/// reads only their own theme, the default file stays as it was.
fn persons(bus: &Client, run: &Run) -> Result<(), String> {
    use ultar_bus::messages::session::SessionState;
    use ultar_bus::messages::settings::Set;
    let sessiond = run.client_at("sessiond")?;
    let front = |user: Option<&str>| {
        let state = SessionState {
            user: user.map(str::to_owned),
            signed_in: user.into_iter().map(str::to_owned).collect(),
        };
        sessiond
            .publish(&state)
            .map_err(|e| format!("session.state {e}"))
    };
    let theme = || -> Option<String> {
        let get = Get {
            key: "appearance.theme".into(),
        };
        match bus.call(&get, Duration::from_secs(5)).ok()?.value? {
            SettingValue::Text(t) => Some(t),
            _ => None,
        }
    };
    let start = theme().ok_or("appearance.theme")?;
    let own = if start == "light" { "auto" } else { "light" };
    front(Some("anna"))?;
    let file = run.at("data/settings/person-anna.toml");
    wait("person-anna.toml", || file.exists().then_some(()))?;
    let set = Set {
        key: "appearance.theme".into(),
        value: SettingValue::Text(own.into()),
    };
    bus.call(&set, Duration::from_secs(5))
        .map_err(|e| format!("set {e}"))?;
    front(Some("bert"))?;
    wait("Bert has his own theme", || {
        (theme()? == start).then_some(())
    })?;
    front(Some("anna"))?;
    wait("Anna's theme again", || (theme()? == own).then_some(()))?;
    front(None)?;
    wait("the default theme", || (theme()? == start).then_some(()))?;
    // Bert's file is written within the write delay after he left the front
    let bert = run.at("data/settings/person-bert.toml");
    wait("person-bert.toml", || bert.exists().then_some(()))?;
    println!("SETTINGS: values per person (anna {own}, bert and nobody {start})");
    Ok(())
}

fn stop(init: &Child) -> Result<(), String> {
    let pid = rustix::process::Pid::from_raw(init.id() as i32).ok_or("pid")?;
    rustix::process::kill_process(pid, rustix::process::Signal::TERM).map_err(|e| e.to_string())
}

fn test(run: &Run, group_root: Option<&str>) -> Result<(), String> {
    let config = run.layout(group_root).map_err(|e| format!("layout {e}"))?;
    let mut init = Command::new(run.bin.join("ultar-init"))
        .arg("--config")
        .arg(config)
        .spawn()
        .map_err(|e| format!("init {e}"))?;
    let checked = (|| {
        let admin = run.client("system.admin")?;
        wait("services running", || {
            (running(&admin) == setup::SERVICES.len()).then_some(())
        })?;
        let bus = run.client(setup::APP)?;
        let panels = wait("settings.list", || {
            bus.call(&ListRequest::default(), Duration::from_secs(5))
                .ok()
        })?;
        println!("SETTINGS: settingsd lists {} panels", panels.panels.len());
        every_page(&bus, run)?;
        sidebar(&bus, &admin, run)?;
        wired::wired(&bus, &admin, run)?;
        persons(&bus, run)
    })();
    let stopped = stop(&init);
    let ended = wait("init ended", || init.try_wait().ok().flatten());
    checked
        .and(stopped)
        .and(ended.and_then(|s| s.success().then_some(()).ok_or(format!("init ended {s}"))))
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| {
        let index = words.iter().position(|word| word == name)?;
        words.get(index + 1).map(std::path::PathBuf::from)
    };
    let (Some(bin), Some(work)) = (value("--bin"), value("--work")) else {
        println!("SETTINGS: FEHLER usage: settingstest --bin DIR --work DIR [--group-root DIR]");
        return;
    };
    let group_root = value("--group-root").map(|p| p.display().to_string());
    match test(&Run { bin, work }, group_root.as_deref()) {
        Ok(()) => println!("SETTINGS: ALLES OK"),
        Err(what) => println!("SETTINGS: FEHLER {what}"),
    }
}
