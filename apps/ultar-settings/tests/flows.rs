//! Settings › Assistant › Routines (board *HelperFlows*, OFFEN-PLAN 5.10) driven by clicks: the
//! page opens from the Assistant page, "New routine" asks for the trigger (a folder is chosen in
//! Files and watched by the folder watch – the helper gets its id, never a path), then for the
//! steps; a routine that starts by itself is kept only after the person's yes (the helper asks the
//! system dialog); a routine switches on and off and is deleted from its own dialog, and its folder
//! is no longer watched then.

mod common;

use common::*;
use ultar_bus::messages::agent_flows::{FlowInfo, FlowStuck, FlowTrigger};
use ultar_bus::messages::filepick::{Choice, Picked, Purpose};
use ultar_bus::Text;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::service::flows::{step, FAKE_FOLDER_ID};
use ultar_settings::service::system::Drive;
use ultar_settings::state::{DialogPurpose, SubPage};
use ultar_settings::App;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::tokens::ThemeKind;

fn open(flows: Vec<FlowInfo>) -> (Shared, App) {
    let world = board_world(1, true);
    world.borrow_mut().system.helper.flows.flows = Some(flows);
    let mut app = app(
        &world,
        Lang::En,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "assistant",
    );
    press(&mut app, Act::FlowsOpen);
    assert_eq!(app.state.sub, SubPage::HelperFlows);
    (world, app)
}

fn press(app: &mut App, act: Act) {
    let node = node(app, act);
    app.actions(vec![Action {
        node,
        kind: ActionKind::Activated,
    }])
    .unwrap();
}

fn send(app: &mut App, act: Act, kind: ActionKind) {
    let node = node(app, act);
    app.actions(vec![Action { node, kind }]).unwrap();
}

fn purpose(app: &App) -> Option<DialogPurpose> {
    app.state.dialog.as_ref().map(|d| d.purpose)
}

fn error(app: &App) -> Option<String> {
    app.state
        .dialog
        .as_ref()
        .and_then(|d| d.error.clone())
        .map(|e| e.key)
}

fn calls(world: &Shared, of: &str) -> Vec<String> {
    log(world)
        .into_iter()
        .filter(|l| l.starts_with(of))
        .collect()
}

fn morning() -> FlowInfo {
    FlowInfo {
        id: "office-morning".into(),
        name: "Office morning".into(),
        trigger: FlowTrigger::Daily { minute: 450 },
        on: true,
        agreed: true,
        steps: vec![step("set_volume percent=20")],
        last: 0,
        stuck: None,
    }
}

/// Presses "Choose…" and lets Files answer with the folder at `path`.
fn choose_folder(app: &mut App, world: &Shared, path: &str, name: &str) {
    press(app, Act::FlowFolder);
    let (p, ticket) = world.borrow().system.picker.asked.last().cloned().unwrap();
    assert_eq!(p, Purpose::Folder);
    world.borrow_mut().system.picker.answers = vec![Picked {
        ticket,
        choice: Some(Choice {
            uri: "files://x".into(),
            path: path.into(),
            name: name.into(),
        }),
        replace: false,
    }];
    app.poll().unwrap();
}

/// Fills the steps dialog (name, [time,] words) and presses Save.
fn steps(app: &mut App, texts: &[&str]) {
    assert_eq!(purpose(app), Some(DialogPurpose::FlowSteps));
    let fields = app.view.dialog_fields.clone();
    assert_eq!(fields.len(), texts.len());
    for (f, t) in fields.iter().zip(texts) {
        app.ui.set_text(*f, t).unwrap();
    }
    press(app, Act::DialogOk);
}

#[test]
fn the_page_lists_routines_and_switches_and_deletes_them() {
    let (world, mut app) = open(vec![morning()]);
    assert!(app.view.node(Act::FlowToggle(0)).is_some());
    send(&mut app, Act::FlowToggle(0), ActionKind::Toggled(false));
    assert_eq!(
        calls(&world, "agent.flow_switch"),
        ["agent.flow_switch office-morning false"]
    );
    press(&mut app, Act::FlowOpen(0));
    assert_eq!(purpose(&app), Some(DialogPurpose::FlowOpen(0)));
    press(&mut app, Act::DialogOk);
    assert_eq!(
        calls(&world, "agent.flow_delete"),
        ["agent.flow_delete office-morning"]
    );
    assert!(app.view.node(Act::FlowToggle(0)).is_none(), "gone");
    // back to the Assistant page
    press(&mut app, Act::FlowsBack);
    assert_eq!(app.state.sub, SubPage::None);
}

#[test]
fn a_folder_routine_watches_the_folder_chosen_in_files_and_asks_for_the_yes() {
    let (world, mut app) = open(Vec::new());
    press(&mut app, Act::FlowNew);
    assert_eq!(purpose(&app), Some(DialogPurpose::FlowTrigger));
    send(&mut app, Act::FlowTrigger, ActionKind::Selected(1));
    // no folder yet: Next says so
    press(&mut app, Act::FlowNext);
    assert_eq!(
        error(&app).as_deref(),
        Some("app.settings.flows.folder.none")
    );
    choose_folder(&mut app, &world, "/run/ultar/media/sdb1/x", "x");
    // counter-check: a folder outside the areas is refused by the watch and nothing is chosen
    assert!(app.state.status.helper.flows.draft.folder.is_none());
    choose_folder(
        &mut app,
        &world,
        "/data/ultar/areas/documents/Invoices",
        "Documents › Invoices",
    );
    assert_eq!(calls(&world, "folders.watch").len(), 2);
    let draft = app.state.status.helper.flows.draft.clone();
    assert_eq!(
        draft.folder,
        Some((FAKE_FOLDER_ID.into(), "Documents › Invoices".into()))
    );
    press(&mut app, Act::FlowNext);
    // no yes in the system dialog: nothing kept, the dialog says so
    steps(&mut app, &["Invoices", "mute on=true"]);
    assert_eq!(
        error(&app).as_deref(),
        Some("app.settings.flows.not_agreed")
    );
    let put = calls(&world, "agent.flow_put");
    assert_eq!(put.len(), 1);
    assert!(
        put[0].contains("Folder") && put[0].contains(FAKE_FOLDER_ID),
        "{put:?}"
    );
    assert!(
        !put[0].contains("/data/ultar/areas"),
        "no path to the helper"
    );
    // the yes: kept and listed
    world.borrow_mut().system.helper.flows.agree = true;
    steps(&mut app, &["Invoices", "mute on=true"]);
    assert!(app.state.dialog.is_none());
    assert!(app.view.node(Act::FlowToggle(0)).is_some());
    // deleted: its folder is no longer watched
    press(&mut app, Act::FlowOpen(0));
    press(&mut app, Act::DialogOk);
    assert_eq!(
        calls(&world, "folders.unwatch"),
        [format!("folders.unwatch {FAKE_FOLDER_ID}")]
    );
}

#[test]
fn a_time_routine_needs_a_time_and_words_the_helper_understands() {
    let (world, mut app) = open(Vec::new());
    world.borrow_mut().system.helper.flows.agree = true;
    press(&mut app, Act::FlowNew);
    press(&mut app, Act::FlowNext);
    steps(&mut app, &["Morning", "25:00", "mute on=true"]);
    assert_eq!(error(&app).as_deref(), Some("app.settings.flows.time.bad"));
    assert!(calls(&world, "agent.flow_put").is_empty(), "nothing sent");
    steps(&mut app, &["Morning", "07:30", "fly to the moon"]);
    assert_eq!(
        error(&app).as_deref(),
        Some("app.settings.flows.not_understood")
    );
    steps(&mut app, &["Morning", "07:30", "mute on=true"]);
    assert!(app.state.dialog.is_none());
    let put = calls(&world, "agent.flow_put");
    assert!(
        put.last().unwrap().contains("Daily { minute: 450 }"),
        "{put:?}"
    );
    // the message trigger shows its warning; Cancel keeps nothing
    press(&mut app, Act::FlowNew);
    send(&mut app, Act::FlowTrigger, ActionKind::Selected(3));
    assert_eq!(
        app.state.status.helper.flows.draft.trigger,
        ultar_settings::state::flows::TriggerKind::Message
    );
    press(&mut app, Act::FlowCancel);
    assert!(app.state.dialog.is_none());
}

/// Every text on the page and in its dialog, without the marks that keep a name's direction.
fn texts(app: &mut App) -> String {
    let tr = app.ui.translator().clone();
    let tree = app.ui.a11y_tree();
    let labels = tree
        .iter()
        .flat_map(|n| [n.name.as_ref(), n.value.as_ref()]);
    let labels = labels.flatten().map(|l| l.resolve(&tr).into_owned());
    let shown = labels.collect::<Vec<_>>().join("\n");
    shown.replace(['\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}'], "")
}

/// What a step does stands there in words, and a routine that came to a stand says where and why
/// (on the device it failed at every run and nothing said so, 25.12.2026).
#[test]
fn a_routine_says_what_it_does_and_where_it_came_to_a_stand() {
    let theme = "setting_set key=appearance.theme value=light panel=appearance";
    let light = FlowInfo {
        steps: vec![step(theme), step("wifi on=false")],
        stuck: Some(FlowStuck {
            at: 1_798_232_900,
            step: 1,
            why: Text::key("agent.flow.why.unconfirmed"),
        }),
        ..morning()
    };
    let (_, mut app) = open(vec![light.clone()]);
    let why = "Nobody agreed to this step.";
    let page = texts(&mut app);
    assert!(
        page.contains("Stopped at step 1") && page.contains(why),
        "{page}"
    );
    press(&mut app, Act::FlowOpen(0));
    let dialog = texts(&mut app);
    for wanted in [
        "1. Set Appearance › Theme to “Light”",
        "2. Switch Wi-Fi off",
        why,
    ] {
        assert!(dialog.contains(wanted), "{wanted}: {dialog}");
    }
    assert!(!dialog.contains("setting_set") && !dialog.contains("key="));
    // counter-check: nothing is wrong with it
    let well = FlowInfo {
        stuck: None,
        ..light
    };
    let (_, mut app) = open(vec![well]);
    assert!(!texts(&mut app).contains("Stopped"));
}

/// A step on a drive names it as every other page does, never by its folder (the kernel's name).
#[test]
fn a_step_on_a_drive_names_the_drive() {
    let place = "files://removable/usb0-2048/plan.pdf";
    let plan = FlowInfo {
        steps: vec![step(&format!("file_open place={place} page="))],
        ..morning()
    };
    let (world, mut app) = open(vec![plan]);
    press(&mut app, Act::FlowOpen(0));
    let dialog = texts(&mut app);
    assert!(dialog.contains("USB drive › plan.pdf"), "{dialog}");
    press(&mut app, Act::DialogCancel);
    world.borrow_mut().system.drives = Some(vec![Drive {
        folder: "usb0-2048".into(),
        name: "FOTOS".into(),
        ..Drive::default()
    }]);
    press(&mut app, Act::FlowOpen(0));
    let dialog = texts(&mut app);
    assert!(dialog.contains("FOTOS › plan.pdf"), "{dialog}");
    assert!(!dialog.contains("usb0"), "{dialog}");
}

/// What the helper tells names this page; it opens by its address, and back leads to the Assistant.
#[test]
fn the_page_has_its_address() {
    let world = board_world(1, true);
    world.borrow_mut().system.helper.flows.flows = Some(vec![morning()]);
    let size = content_size(1440.0, 900.0);
    let mut app = app(&world, Lang::De, ThemeKind::Dark, size, "displays");
    let at = |app: &mut App, uri: &str| {
        app.open_address(Some(uri)).unwrap();
        app.state.sub
    };
    assert_eq!(
        at(&mut app, "settings://assistant/routines"),
        SubPage::HelperFlows
    );
    assert!(app.view.node(Act::FlowToggle(0)).is_some());
    press(&mut app, Act::FlowsBack);
    assert_eq!(app.state.sub, SubPage::None);
    let memory = at(&mut app, "settings://assistant/memory");
    assert_eq!(memory, SubPage::HelperMemory);
    assert_eq!(at(&mut app, "settings://assistant"), SubPage::None);
}
