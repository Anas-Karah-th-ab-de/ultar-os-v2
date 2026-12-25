//! A drive answers slowly – a stick that is written, a disk that sleeps –, and the service that
//! measures it with it: the window goes on with what it knows and takes the answer when it
//! comes. (It waited for it itself: for as long as a slow stick was erased, the question stood
//! there as if "Format" had not been pressed; QEMU, 25.12.2026.)
#![allow(clippy::unwrap_used)]

mod kit;

use kit::*;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::volumes::{UsageReply, INTERNAL};
use ultar_bus::{Broker, Client, ClientOptions, Identity, Policy, TokenIdentity};
use ultar_disks::app::{DisksApp, Target};
use ultar_disks::port::{BusDrives, Drives};
use ultar_i18n::Lang;
use ultar_ui::event::{Event, PointerButton};
use ultar_ui::widgets::Label;
use ultar_ui::Point;

/// The keys of the texts in the window.
fn says(app: &mut DisksApp, wanted: &str) -> bool {
    let tree = app.ui.a11y_tree();
    let mut names = tree.into_iter().filter_map(|n| n.name);
    names.any(|l| matches!(l, Label::Key { key, .. } if key == wanted))
}

#[test]
fn the_window_goes_on_while_the_drives_are_measured() {
    let (mut app, fake) = open(Lang::De, WIDE);
    assert!(!app.waits() && fake.borrow().measured.0 == 1);
    fake.borrow_mut().slow = true;
    app.refresh().unwrap();
    assert!(app.waits());
    press(&mut app, Target::Format("sdb1".into()));
    press(&mut app, Target::Go);
    assert_eq!(fake.borrow().formatted.len(), 1, "the window goes on");
    // asked once however often it looks; what changed meanwhile is asked for after the answer
    for _ in 0..3 {
        app.refresh().unwrap();
    }
    assert_eq!(fake.borrow().measured.0, 2);
    fake.borrow_mut().slow = false;
    fake.borrow_mut().spaces = Some(vec![space(INTERNAL, 256 << 30, 90 << 30)]);
    assert!(app.poll().unwrap(), "the answer is shown");
    assert_eq!(fake.borrow().measured.0, 3);
    app.poll().unwrap();
    assert!(!app.waits() && !app.poll().unwrap(), "and nothing more");
}

/// As after "Mount": the name of the stick comes a moment later, and the person presses
/// "Eject" already. The click counts; the name is shown once the button is let go.
#[test]
fn a_click_counts_although_the_service_tells_something_meanwhile() {
    let (mut app, fake) = open(Lang::En, WIDE);
    app.ui.layout();
    let eject = app.button(&Target::Eject("sdb1".into())).unwrap();
    let r = app.ui.rect(eject).unwrap();
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let button = PointerButton::Primary;
    let does = |app: &mut DisksApp, event| {
        let actions = app.ui.handle(event).actions;
        app.actions(actions).unwrap();
    };
    does(&mut app, Event::PointerMove { pos });
    does(&mut app, Event::PointerDown { pos, button });
    let told = vec![drive("sdb1", "PHOTOS", false)];
    fake.borrow_mut().states.push_back(state(told, vec![]));
    assert!(!app.poll().unwrap(), "not while the button is held");
    app.refresh().unwrap();
    assert_eq!(app.drives()[0].label, "STICK");
    does(&mut app, Event::PointerUp { pos, button });
    assert_eq!(fake.borrow().ejected, ["sdb1"], "the click counts");
    assert!(app.poll().unwrap(), "what was told is not lost");
    assert_eq!(app.drives()[0].label, "PHOTOS");
}

/// Two sticks. A double click on "Eject" of the upper one spares the lower one: each card keeps
/// its place, ejected and mounted again. One that is pulled out lets the next card move up; a
/// click in that moment was not for it.
#[test]
fn a_second_click_on_eject_spares_the_next_drive() {
    let (mut app, fake) = open(Lang::En, WIDE);
    let tell = |app: &mut DisksApp, mounted, ejected| {
        fake.borrow_mut().states.push_back(state(mounted, ejected));
        app.poll().unwrap();
    };
    let (stick, music) = (drive("sdb1", "STICK", false), drive("sdd1", "MUSIC", false));
    // (the service names the new one first: it comes below all the same)
    tell(&mut app, vec![music.clone(), stick.clone()], vec![]);
    let place = |app: &mut DisksApp, target: Target| {
        app.ui.layout();
        app.ui.rect(app.button(&target).unwrap()).unwrap().center()
    };
    let click = |app: &mut DisksApp, pos| {
        let button = PointerButton::Primary;
        for event in [
            Event::PointerMove { pos },
            Event::PointerDown { pos, button },
            Event::PointerUp { pos, button },
        ] {
            let actions = app.ui.handle(event).actions;
            app.actions(actions).unwrap();
        }
    };
    app.rows().set_settle(Duration::from_secs(3600));
    let first = place(&mut app, Target::Eject("sdb1".into()));
    assert!(first.y < place(&mut app, Target::Eject("sdd1".into())).y);
    click(&mut app, first);
    click(&mut app, first);
    assert_eq!(fake.borrow().ejected, ["sdb1"]);
    assert_eq!(fake.borrow().mounted, ["sdb1"], "the same card");
    assert_eq!(place(&mut app, Target::Eject("sdb1".into())), first);
    // it is pulled out while the person clicks
    tell(&mut app, vec![music], vec![]);
    assert_eq!(place(&mut app, Target::Eject("sdd1".into())), first);
    click(&mut app, first);
    assert_eq!(fake.borrow().ejected, ["sdb1"], "not the one that moved up");
    app.rows().set_settle(Duration::ZERO);
    click(&mut app, first);
    assert_eq!(fake.borrow().ejected, ["sdb1", "sdd1"]);
}

#[test]
fn a_window_that_knows_nothing_yet_says_that_it_is_looking() {
    let (mut app, fake) = open_with(Lang::En, WIDE, |f| f.slow = true);
    assert!(app.waits() && says(&mut app, "disks.disks.waiting"));
    app.first_look(Duration::from_millis(30)).unwrap();
    assert!(says(&mut app, "disks.disks.waiting"), "not for longer");
    fake.borrow_mut().slow = false;
    app.first_look(Duration::from_secs(20)).unwrap();
    assert!(says(&mut app, "disks.empty.title"), "no answer: said so");
    assert!(!says(&mut app, "disks.disks.waiting"));
}

/// Over the bus: asking returns at once, the answer comes later.
#[test]
fn a_service_that_takes_its_time_keeps_nobody_waiting() {
    const POLICY: &str = "[[rule]]\nidentity = \"system.volumed\"\nregister = [\"volumes\"]\n\
                          [[rule]]\nidentity = \"app.disks\"\ncall = [\"volumes.*\"]\n\
                          subscribe = [\"volumes.*\"]\n";
    const LATE: Duration = Duration::from_millis(1500);
    let dir = std::env::temp_dir().join(format!("ultar-disks-slow-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let socket = dir.join("bus.sock");
    let known = |auth: TokenIdentity, id: &str| auth.with_token(id, Identity::new(id).unwrap());
    let auth = known(known(TokenIdentity::new(), "system.volumed"), "app.disks");
    let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&socket, Arc::new(auth))
        .start()
        .unwrap();
    let client = |id: &str| {
        let mut options = ClientOptions::named(id);
        options.token = Some(id.into());
        Client::connect(&socket, options).unwrap()
    };
    let service = client("system.volumed");
    let calls = service.register("volumes").unwrap();
    let serves = std::thread::spawn(move || {
        let request = calls.recv().unwrap();
        std::thread::sleep(LATE);
        let places = vec![space(INTERNAL, 256 << 30, 90 << 30)];
        request.reply(&UsageReply { places }).unwrap();
    });
    let mut port = BusDrives::new(client("app.disks"));
    let begin = Instant::now();
    port.ask_usage();
    assert_eq!(port.usage(), None);
    assert!(begin.elapsed() < LATE / 2, "{:?}", begin.elapsed());
    let mut answer = None;
    while answer.is_none() && begin.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
        answer = port.usage();
    }
    assert_eq!(
        answer.unwrap().unwrap(),
        [space(INTERNAL, 256 << 30, 90 << 30)]
    );
    assert!(begin.elapsed() >= LATE);
    assert_eq!(port.usage(), None, "told once");
    serves.join().unwrap();
    drop(broker);
    let _ = std::fs::remove_dir_all(&dir);
}
