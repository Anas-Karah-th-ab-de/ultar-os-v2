//! The task manager window on a stand-in task service: what is shown, that an app is ended only
//! after the question, that a service change goes to the service (which asks in the system
//! dialog) and a protected one offers nothing, and that every button fits a phone in Arabic.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::rc::Rc;
use ultar_bus::messages::tasks::{
    AppService, Disk, Interface, Outcome, Owner, Process, Service, ServiceAction, ServicesReply,
    SnapshotReply, Start,
};
use ultar_bus::messages::volumes::{Space, INTERNAL};
use ultar_i18n::Lang;
use ultar_tasks::app::{Ask, TasksApp};
use ultar_tasks::model::Tab;
use ultar_tasks::port::{Fake, Tasks};
use ultar_tasks::view::Target;
use ultar_ui::event::{Action, ActionKind, Event, PointerButton};
use ultar_ui::geom::Point;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

/// The fake, shared with the test so that it can see what was asked.
struct Shared(Rc<RefCell<Fake>>);

impl Tasks for Shared {
    fn snapshot(&mut self) -> Option<SnapshotReply> {
        self.0.borrow_mut().snapshot()
    }
    fn services(&mut self) -> Option<ServicesReply> {
        self.0.borrow_mut().services()
    }
    fn usage(&mut self) -> Option<Vec<Space>> {
        self.0.borrow_mut().usage()
    }
    fn end(&mut self, pid: u32) -> Outcome {
        self.0.borrow_mut().end(pid)
    }
    fn control(&mut self, action: ServiceAction, name: &str, app: bool) -> Option<Outcome> {
        self.0.borrow_mut().control(action, name, app)
    }
    fn answered(&mut self) -> Option<Outcome> {
        self.0.borrow_mut().answered()
    }
}

fn process(pid: u32, name: &str, owner: Owner, cpu: u32) -> Process {
    Process {
        pid,
        ppid: 1,
        name: name.into(),
        uid: 20001,
        owner,
        cpu_permille: cpu,
        memory_bytes: u64::from(pid) << 20,
        threads: 2,
        read_per_s: u64::from(cpu) * 2000,
        written_per_s: 0,
        main: true,
    }
}

fn snapshot() -> SnapshotReply {
    SnapshotReply {
        uptime_ms: 3 * 3_600_000 + 12 * 60_000,
        processors: 8,
        cpu_permille: Some(237),
        cores: vec![410, 80, 0, 1000, 120, 95, 30, 161],
        memory_total: 16 << 30,
        memory_available: 9 << 30,
        gpu_permille: Some(41),
        gpu_memory_bytes: Some(312 << 20),
        interfaces: vec![Interface {
            name: "eth0".into(),
            rx_per_s: 1_250_000,
            tx_per_s: 20_000,
            rx_total: 1 << 30,
            tx_total: 1 << 20,
        }],
        disks: vec![Disk {
            name: "nvme0n1".into(),
            read_per_s: 48_000_000,
            written_per_s: 6_300_000,
            read_total: 1 << 34,
            written_total: 1 << 33,
            busy_permille: 122,
        }],
        processes: vec![
            process(30, "ultar-web", Owner::App("browser".into()), 180),
            process(12, "ultar-calendard", Owner::Service("calendard".into()), 3),
            process(1, "ultar-init", Owner::System, 1),
        ],
    }
}

fn service(name: &str, state: &str, start: Start, protected: bool) -> Service {
    Service {
        name: name.into(),
        state: state.into(),
        pid: if state == "running" { 12 } else { 0 },
        uid: 822,
        restarts: 0,
        start,
        protected,
    }
}

fn services() -> ServicesReply {
    ServicesReply {
        services: vec![
            service("bus", "running", Start::Boot, true),
            service("calendard", "running", Start::OnDemand, false),
            service("printd", "resting", Start::OnDemand, false),
        ],
        app_services: vec![AppService {
            app: "mail".into(),
            state: "running".into(),
            pid: 40,
        }],
    }
}

fn open(lang: Lang, size: Size) -> (TasksApp, Rc<RefCell<Fake>>) {
    let fake = Rc::new(RefCell::new(Fake::default()));
    fake.borrow_mut().snapshots.push_back(snapshot());
    fake.borrow_mut().services = Some(services());
    fake.borrow_mut().spaces = Some(vec![Space {
        id: INTERNAL.into(),
        total_bytes: 512 << 30,
        free_bytes: 300 << 30,
        ..Space::default()
    }]);
    let ui = Ui::new(
        PaintEnv::new(lang, ThemeKind::Dark),
        InputMode::Pointer,
        size,
        ultar_tasks::i18n::translator(lang),
    )
    .unwrap();
    let app = TasksApp::new(ui, Box::new(Shared(fake.clone()))).unwrap();
    (app, fake)
}

fn act(app: &mut TasksApp, target: Target, kind: ActionKind) {
    let node = app.node(&target).unwrap_or_else(|| panic!("{target:?}"));
    app.actions(vec![Action { node, kind }]).unwrap();
}

fn press(app: &mut TasksApp, target: Target) {
    act(app, target, ActionKind::Activated);
}

fn tab(app: &mut TasksApp, tab: Tab) {
    act(app, Target::Tabs, ActionKind::Selected(tab.index()));
    assert_eq!(app.tab(), tab);
}

fn row_of(app: &TasksApp, pid: u32) -> usize {
    app.shown_processes()
        .iter()
        .position(|p| p.pid == pid)
        .unwrap()
}

const WIDE: Size = Size::new(1000.0, 700.0);

/// With `ULTAR_TASKS_SHOTS=<dir>`: the window as a picture.
fn shot(app: &mut TasksApp, file: &str) {
    if let Ok(dir) = std::env::var("ULTAR_TASKS_SHOTS") {
        let img = ultar_ui::snapshot::Image::from_canvas(
            &ultar_ui::snapshot::render(&mut app.ui).unwrap(),
        );
        let png = img.encode_png().unwrap();
        ultar_ui::snapshot::write_atomic(&std::path::Path::new(&dir).join(file), &png).unwrap();
    }
}

#[test]
fn the_busiest_process_comes_first_and_an_app_is_ended_only_after_the_question() {
    let (mut app, fake) = open(Lang::En, WIDE);
    assert_eq!(app.shown_processes()[0].pid, 30);
    shot(&mut app, "processes-en.png");
    // nothing chosen: "End" does nothing
    press(&mut app, Target::End);
    assert!(app.asking().is_none());
    let row = row_of(&app, 30);
    act(&mut app, Target::Table, ActionKind::Selected(row));
    assert_eq!(app.chosen().pid, Some(30));
    press(&mut app, Target::End);
    assert!(matches!(app.asking(), Some(Ask::End { pid: 30, .. })));
    assert!(fake.borrow().ended.is_empty(), "nothing before the answer");
    press(&mut app, Target::Cancel);
    assert!(app.asking().is_none() && fake.borrow().ended.is_empty());
    press(&mut app, Target::End);
    shot(&mut app, "end-question-en.png");
    press(&mut app, Target::Confirm);
    assert_eq!(fake.borrow().ended, [30]);
    assert_eq!(
        app.notice(),
        Some(&("tasks.notice.done", "ultar-web".to_owned()))
    );
}

/// Every process `n` with processor share `share(n)`, as one reading.
fn reading(pids: &[u32], share: impl Fn(u32) -> u32) -> SnapshotReply {
    let one = |pid: &u32| {
        let name = format!("ultar-app{pid}");
        process(*pid, &name, Owner::App(name.clone()), share(*pid))
    };
    SnapshotReply {
        processes: pids.iter().map(one).collect(),
        ..snapshot()
    }
}

/// The middle of the row that shows `pid`.
fn place_of(app: &mut TasksApp, pid: u32) -> Point {
    app.ui.layout();
    let table = app.ui.rect(app.node(&Target::Table).unwrap()).unwrap();
    let height = table.h / (app.rows().len() + 1) as f32;
    let row = row_of(app, pid) as f32;
    Point::new(table.x + 40.0, table.y + height * (row + 1.5))
}

fn pids(app: &TasksApp) -> Vec<u32> {
    app.rows().iter().map(|r| r.process.pid).collect()
}

fn click(app: &mut TasksApp, pos: Point) -> Vec<Action> {
    let button = PointerButton::Primary;
    let mut actions = app.ui.handle(Event::PointerDown { pos, button }).actions;
    actions.extend(app.ui.handle(Event::PointerUp { pos, button }).actions);
    actions
}

/// Seen on a device (24.12.2026): the list sorted by processor share turned under the pointer,
/// and the click that was meant for one process chose another.
#[test]
fn the_list_stands_still_under_the_pointer_and_the_click_hits_what_it_showed() {
    let (mut app, fake) = open(Lang::En, WIDE);
    let next = |app: &mut TasksApp, reading: SnapshotReply| {
        fake.borrow_mut().snapshots = [reading].into();
        app.refresh().unwrap();
        app.ui.layout();
    };
    next(&mut app, reading(&[1, 2, 3, 4], |pid| 100 - pid));
    assert_eq!(pids(&app), [1, 2, 3, 4], "nobody points at it: sorted");
    let aim = place_of(&mut app, 3);
    app.ui.handle(Event::PointerMove { pos: aim });
    // the shares turn around, 1 ends, 9 begins with the largest share of all
    next(&mut app, reading(&[2, 3, 4, 9], |pid| 100 + pid));
    assert_eq!(pids(&app), [1, 2, 3, 4, 9]);
    assert!(app.rows()[0].ended && !app.rows()[2].ended);
    assert_eq!(app.rows()[2].process.cpu_permille, 103, "the new value");
    shot(&mut app, "held-en.png");
    // the click chooses what stood there, also when a new reading comes in the same turn
    fake.borrow_mut().snapshots = [reading(&[2, 3, 4, 9], |pid| 200 - pid)].into();
    let clicked = click(&mut app, aim);
    app.turn(clicked, true).unwrap();
    assert_eq!(app.chosen().pid, Some(3));
    // the pointer goes: the order still holds for the chosen one, the ended row goes
    app.ui.handle(Event::PointerLeave);
    next(&mut app, reading(&[2, 3, 4, 9], |pid| 100 + pid));
    assert_eq!(pids(&app), [2, 3, 4, 9]);
    // asked for, the list is sorted anew, and the choice stays with its process
    act(&mut app, Target::Table, ActionKind::Sorted(2, false));
    assert_eq!(pids(&app), [9, 4, 3, 2]);
    assert_eq!(app.chosen().pid, Some(3));
    press(&mut app, Target::End);
    let asked = Ask::End {
        pid: 3,
        name: "ultar-app3".into(),
    };
    assert_eq!(app.asking(), Some(&asked));
    press(&mut app, Target::Cancel);
    // it ends: nothing is chosen any more, and the list follows the shares again
    next(&mut app, reading(&[2, 4, 9], |pid| 100 - pid));
    assert_eq!(app.chosen().pid, None);
    next(&mut app, reading(&[2, 4, 9], |pid| 100 - pid));
    assert_eq!(pids(&app), [2, 4, 9]);
}

/// A finger has no hover: the row it tapped is the one that stood there, even when a new
/// reading is due in the same turn of the loop.
#[test]
fn a_tap_chooses_what_was_shown_when_it_came() {
    let (mut app, fake) = open(Lang::En, WIDE);
    fake.borrow_mut().snapshots = [reading(&[1, 2, 3, 4], |pid| 100 - pid)].into();
    app.refresh().unwrap();
    let pos = place_of(&mut app, 2);
    fake.borrow_mut().snapshots = [reading(&[1, 2, 3, 4], |pid| 100 + pid)].into();
    let mut tapped = app.ui.handle(Event::TouchDown { id: 1, pos }).actions;
    tapped.extend(app.ui.handle(Event::TouchUp { id: 1, pos }).actions);
    app.turn(tapped, true).unwrap();
    assert_eq!(app.chosen().pid, Some(2));
}

/// The reading or the answer comes between the press and the release: it waits, so the row that
/// was pressed is the one that is chosen, and then it is shown.
#[test]
fn what_comes_while_a_row_is_held_waits_for_the_release() {
    let (mut app, fake) = open(Lang::En, WIDE);
    fake.borrow_mut().snapshots = [reading(&[1, 2, 3, 4], |pid| 100 - pid)].into();
    app.refresh().unwrap();
    let pos = place_of(&mut app, 2);
    let down = app.ui.handle(Event::TouchDown { id: 1, pos }).actions;
    fake.borrow_mut().snapshots = [reading(&[1, 2, 3, 4], |pid| 100 + pid)].into();
    app.turn(down, true).unwrap();
    assert_eq!(
        pids(&app),
        [1, 2, 3, 4],
        "the list stands still under the finger"
    );
    let up = app.ui.handle(Event::TouchUp { id: 1, pos }).actions;
    app.turn(up, false).unwrap();
    assert_eq!(app.chosen().pid, Some(2));
    assert_eq!(app.rows()[1].process.cpu_permille, 102, "the new values");
    // the answer to a service change builds the page anew
    tab(&mut app, Tab::Services);
    act(&mut app, Target::Table, ActionKind::Selected(1));
    fake.borrow_mut().later = true;
    press(&mut app, Target::Service(ServiceAction::Restart));
    app.ui.layout();
    let table = app.ui.rect(app.node(&Target::Table).unwrap()).unwrap();
    let pos = Point::new(table.x + 40.0, table.y + table.h / 4.0 * 3.5);
    let button = PointerButton::Primary;
    let down = app.ui.handle(Event::PointerDown { pos, button }).actions;
    app.turn(down, false).unwrap();
    assert_eq!(app.notice().map(|n| n.0), Some("tasks.notice.waiting"));
    let up = app.ui.handle(Event::PointerUp { pos, button }).actions;
    app.turn(up, false).unwrap();
    assert_eq!(app.chosen().service, Some(("printd".to_owned(), false)));
    assert_eq!(app.notice().map(|n| n.0), Some("tasks.notice.done"));
}

/// The person thought about the question for long: the process is gone, and its pid belongs to
/// another program now. Nothing is ended.
#[test]
fn a_pid_that_was_given_again_is_not_ended() {
    let (mut app, fake) = open(Lang::En, WIDE);
    let row = row_of(&app, 30);
    act(&mut app, Target::Table, ActionKind::Selected(row));
    press(&mut app, Target::End);
    let mut later = snapshot();
    later.processes[0].name = "ultar-editor".into();
    fake.borrow_mut().snapshots = [later].into();
    press(&mut app, Target::Confirm);
    assert!(fake.borrow().ended.is_empty());
    assert_eq!(
        app.notice(),
        Some(&("tasks.notice.gone", "ultar-web".to_owned()))
    );
    assert_eq!(app.chosen().pid, None);
}

#[test]
fn a_service_process_is_not_ended_and_the_answer_names_the_service() {
    let (mut app, fake) = open(Lang::De, WIDE);
    fake.borrow_mut().outcome = Some(Outcome::IsService("calendard".into()));
    let row = row_of(&app, 12);
    act(&mut app, Target::Table, ActionKind::Selected(row));
    press(&mut app, Target::End);
    press(&mut app, Target::Confirm);
    assert_eq!(
        app.notice(),
        Some(&("tasks.notice.is_service", "calendard".to_owned()))
    );
}

#[test]
fn the_search_and_the_sort_choose_what_is_shown() {
    let (mut app, _) = open(Lang::En, WIDE);
    let search = app.node(&Target::Search).unwrap();
    app.ui.set_text(search, "calend").unwrap();
    act(&mut app, Target::Search, ActionKind::TextChanged);
    assert_eq!(app.shown_processes().len(), 1);
    app.ui.set_text(search, "").unwrap();
    act(&mut app, Target::Search, ActionKind::TextChanged);
    act(&mut app, Target::Table, ActionKind::Sorted(4, true));
    let pids: Vec<u32> = app.shown_processes().iter().map(|p| p.pid).collect();
    assert_eq!(pids, [1, 12, 30]);
}

#[test]
fn a_service_change_goes_to_the_service_and_a_protected_one_offers_nothing() {
    let (mut app, fake) = open(Lang::En, WIDE);
    tab(&mut app, Tab::Services);
    act(&mut app, Target::Table, ActionKind::Selected(0));
    for action in [
        ServiceAction::Start,
        ServiceAction::Stop,
        ServiceAction::Restart,
    ] {
        assert!(
            app.node(&Target::Service(action)).is_none(),
            "bus is protected"
        );
    }
    act(&mut app, Target::Table, ActionKind::Selected(1));
    let start = app.node(&Target::Service(ServiceAction::Start)).unwrap();
    assert!(app.ui.is_disabled(start), "it runs already");
    // the answer comes later (the administrator is asked in the system dialog)
    fake.borrow_mut().later = true;
    press(&mut app, Target::Service(ServiceAction::Restart));
    assert_eq!(
        fake.borrow().controlled,
        [(ServiceAction::Restart, "calendard".to_owned(), false)]
    );
    assert_eq!(app.notice().map(|n| n.0), Some("tasks.notice.waiting"));
    let restart = app.node(&Target::Service(ServiceAction::Restart)).unwrap();
    assert!(app.ui.is_disabled(restart), "one change at a time");
    shot(&mut app, "services-en.png");
    assert!(app.poll().unwrap());
    assert_eq!(app.notice().map(|n| n.0), Some("tasks.notice.done"));
    assert!(!app.poll().unwrap());
}

#[test]
fn an_apps_background_program_is_stopped_after_the_question() {
    let (mut app, fake) = open(Lang::En, WIDE);
    tab(&mut app, Tab::Startup);
    let items = app.shown_startup();
    assert_eq!(
        items.len(),
        2,
        "the bus and the mail app's background program"
    );
    let row = items.iter().position(|i| i.app).unwrap();
    act(&mut app, Target::Table, ActionKind::Selected(row));
    press(&mut app, Target::Service(ServiceAction::Stop));
    assert_eq!(app.asking(), Some(&Ask::StopApp("mail".into())));
    assert!(fake.borrow().controlled.is_empty());
    press(&mut app, Target::Confirm);
    assert_eq!(
        fake.borrow().controlled,
        [(ServiceAction::Stop, "mail".to_owned(), true)]
    );
    shot(&mut app, "startup-en.png");
}

#[test]
fn every_button_fits_a_phone_and_without_a_service_it_says_so() {
    for (lang, size) in [
        (Lang::Ar, Size::new(360.0, 640.0)),
        (Lang::De, Size::new(360.0, 640.0)),
        (Lang::En, WIDE),
    ] {
        let (mut app, _) = open(lang, size);
        let row = row_of(&app, 30);
        act(&mut app, Target::Table, ActionKind::Selected(row));
        press(&mut app, Target::End);
        app.ui.layout();
        for target in [Target::End, Target::Cancel, Target::Confirm, Target::Tabs] {
            let r = app.ui.rect(app.node(&target).unwrap()).unwrap();
            assert!(
                r.x >= 0.0 && r.x + r.w <= size.w + 0.5,
                "{lang:?} {target:?} {r:?}"
            );
        }
        tab(&mut app, Tab::Performance);
        app.refresh().unwrap();
        tab(&mut app, Tab::Services);
        app.refresh().unwrap();
    }
    let fake = Rc::new(RefCell::new(Fake::default()));
    let ui = Ui::new(
        PaintEnv::new(Lang::En, ThemeKind::Dark),
        InputMode::Pointer,
        WIDE,
        ultar_tasks::i18n::translator(Lang::En),
    )
    .unwrap();
    let app = TasksApp::new(ui, Box::new(Shared(fake))).unwrap();
    assert!(
        app.node(&Target::Table).is_none(),
        "the empty state instead"
    );
}

/// Two minutes of a busy device: a program starts, computes, writes a file and ends.
fn two_minutes(app: &mut TasksApp, fake: &Rc<RefCell<Fake>>) {
    for step in 1..=60_u32 {
        let wave = |of: u32| (step * of) % 97;
        let busy = (20..45).contains(&step);
        let mut s = snapshot();
        s.uptime_ms += u64::from(step) * 2000;
        s.cpu_permille = Some(if busy { 610 + wave(7) } else { 60 + wave(5) });
        s.cores = (0..8).map(|c| (wave(11 + c) * 10).min(1000)).collect();
        s.memory_available = (9 << 30) - if busy { 3 << 30 } else { 0 };
        s.gpu_permille = Some(if busy { 300 + 2 * wave(3) } else { wave(2) });
        s.interfaces[0].rx_per_s = u64::from(wave(13)) * 14_000;
        s.interfaces[0].tx_per_s = u64::from(wave(17)) * 3_000;
        s.disks[0].read_per_s = if step == 20 { 480_000_000 } else { 0 };
        s.disks[0].written_per_s = if busy {
            1_500_000 * u64::from(wave(19))
        } else {
            0
        };
        fake.borrow_mut().snapshots = [s].into();
        app.refresh().unwrap();
    }
}

/// Everything a screen reader finds in the tab, translated.
fn read_out(app: &mut TasksApp) -> Vec<String> {
    let tree = app.ui.a11y_tree();
    let tr = app.ui.translator().clone();
    let texts = tree.iter().flat_map(|n| [n.name.clone(), n.value.clone()]);
    let texts = texts.flatten().map(|l| l.resolve(&tr).into_owned());
    let plain = |t: String| t.replace(['\u{2068}', '\u{2069}'], "");
    texts.map(plain).collect()
}

/// The performance tab with its history: a new reading changes the cards that stand (the page
/// stays where the person scrolled it), and what the pictures show is said as well.
#[test]
fn the_performance_tab_shows_two_minutes_and_stays_where_it_was_scrolled() {
    for (lang, size, name) in [
        (Lang::En, WIDE, "performance-en.png"),
        (Lang::De, WIDE, "performance-de.png"),
        (Lang::Ar, WIDE, "performance-ar.png"),
        (
            Lang::Ar,
            Size::new(360.0, 640.0),
            "performance-ar-phone.png",
        ),
    ] {
        let (mut app, fake) = open(lang, size);
        tab(&mut app, Tab::Performance);
        two_minutes(&mut app, &fake);
        shot(&mut app, name);
        let said = read_out(&mut app);
        let has = |what: &str| said.iter().any(|t| t.contains(what));
        if lang == Lang::En {
            assert!(has("at most 70.3% in the last two minutes"), "{said:#?}");
            assert!(has("Received") && has("8: "));
            assert!(said.iter().any(|t| t == "Disk"), "{said:#?}");
            assert!(has("in the graphics buffers of the programs"));
        }
        assert!(!said.iter().any(|t| t.contains("tasks.")), "{said:#?}");
        assert!(!has("nvme"), "the kernel's word: {said:#?}");
        // nothing is wider than the window
        let nodes = app.ui.a11y_tree();
        assert!(nodes.iter().all(|n| n.rect.x >= -0.5));
        assert!(nodes.iter().all(|n| n.rect.right() <= size.w + 0.5));
    }
}

#[test]
fn a_new_reading_keeps_the_page_where_it_was_scrolled() {
    let (mut app, fake) = open(Lang::En, Size::new(360.0, 640.0));
    tab(&mut app, Tab::Performance);
    app.ui.layout();
    let pos = Point::new(180.0, 400.0);
    app.ui.handle(Event::Scroll { pos, lines: 6.0 });
    app.ui.layout();
    let top = |app: &mut TasksApp| {
        let nodes = app.ui.a11y_tree();
        nodes.iter().map(|n| n.rect.y).fold(0.0, f32::min)
    };
    let before = top(&mut app);
    assert!(before < 0.0, "scrolled");
    let mut next = snapshot();
    next.uptime_ms += 2000;
    fake.borrow_mut().snapshots = [next.clone()].into();
    app.refresh().unwrap();
    app.ui.layout();
    assert_eq!(top(&mut app), before);
    // a disk was put in: another card, the tab is built anew
    let mut stick = next.disks[0].clone();
    stick.name = "usb0".into();
    next.disks.push(stick);
    next.uptime_ms += 2000;
    fake.borrow_mut().snapshots = [next].into();
    app.refresh().unwrap();
    let said = read_out(&mut app);
    assert!(said.iter().any(|t| t == "USB drive"), "{said:#?}");
    assert!(!said.iter().any(|t| t.contains("usb0")), "{said:#?}");
}

#[test]
fn every_text_exists_in_every_language() {
    let keys: Vec<String> = include_str!("../locales/en.ftl")
        .lines()
        .filter_map(|l| l.split_once(" = ").map(|(k, _)| k.trim().to_owned()))
        .collect();
    for (lang, file) in [
        ("ar", include_str!("../locales/ar.ftl")),
        ("de", include_str!("../locales/de.ftl")),
    ] {
        for key in &keys {
            assert!(
                file.lines().any(|l| l.starts_with(&format!("{key} ="))),
                "{lang}: {key}"
            );
        }
    }
}
