//! The real `ultar-calendard`: events per person, following who is in front; whole events for
//! the calendar app in the person's time zone; the reminder of one; the file of the version before.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ultar_bus::messages::calendar::{
    Add, All, CalendarOutcome, Changed, Date, Day, Edit, Entry, Get, Import, Put, Range, Remove,
    Skip,
};
use ultar_bus::messages::notify::{Post, PostReply};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{self, SettingValue};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_ical::zone::Zone;
use ultar_svckit::store;
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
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
identity = "system.shell"
call = ["calendar.day"]
subscribe = ["calendar.changed"]

[[rule]]
identity = "app.calendar"
call = ["calendar.day", "calendar.add", "calendar.edit", "calendar.remove", "calendar.range", "calendar.get", "calendar.put", "calendar.skip", "calendar.import", "calendar.all"]
subscribe = ["calendar.changed"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]
publish = ["settings.changed"]

[[rule]]
identity = "system.notifyd"
register = ["notify"]

[[rule]]
identity = "app.other"
call = []

[[rule]]
identity = "system.accountd"
publish = ["account.removed"]
"#;

const TODAY: Date = Date {
    year: 2026,
    month: 11,
    day: 24,
};

fn start(world: &World) -> Daemon {
    let dir = world.subdir("books");
    world.spawn(
        env!("CARGO_BIN_EXE_ultar-calendard"),
        "system.calendard",
        &["--dir", dir.to_str().unwrap()],
    )
}

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(10));
        // Right after kill -9 the broker may still route to the dead
        // connection (ServiceGone) until it sees it closed: ask again.
        !matches!(
            last,
            Err(BusError::Remote(
                ErrorCode::UnknownService | ErrorCode::ServiceGone
            ))
        )
    });
    last
}

fn front(world: &World, user: Option<&str>) {
    world
        .client("system.sessiond")
        .publish(&SessionState {
            user: user.map(str::to_owned),
            signed_in: user.iter().map(|u| (*u).to_owned()).collect(),
        })
        .unwrap();
}

fn add(title: &str, start: u16) -> Add {
    Add {
        date: TODAY,
        start_minute: start,
        duration_minutes: 45,
        title: title.into(),
    }
}

#[test]
fn events_belong_to_the_person_in_front() {
    let ids = [
        "system.calendard",
        "system.sessiond",
        "system.shell",
        "app.calendar",
        "app.other",
    ];
    let world = World::new("cal", POLICY, &ids);
    let daemon = start(&world);
    let app = world.client("app.calendar");
    let shell = world.client("system.shell");
    let changed = shell.subscribe::<Changed>().unwrap();
    assert_eq!(
        call(&app, &add("x", 1)).unwrap().outcome,
        CalendarOutcome::NoUser
    );
    front(&world, Some("amal"));
    changed.recv_timeout(WAIT).unwrap();
    assert_eq!(
        call(&app, &add("طبيب", 600)).unwrap().outcome,
        CalendarOutcome::Done(1)
    );
    assert_eq!(
        call(&app, &add("standup", 540)).unwrap().outcome,
        CalendarOutcome::Done(2)
    );
    assert_eq!(
        call(&app, &add("", 540)).unwrap().outcome,
        CalendarOutcome::Invalid
    );
    let day = call(&shell, &Day { date: TODAY }).unwrap();
    assert_eq!(
        day.events
            .iter()
            .map(|e| e.title.as_str())
            .collect::<Vec<_>>(),
        ["standup", "طبيب"]
    );
    switch_people_and_refusals(&world, &app, &shell);
    restart_and_damage(&world, daemon, &app, &shell);
}

fn restart_and_damage(world: &World, mut daemon: Daemon, app: &Client, shell: &Client) {
    // Stored: a restarted service has the same events.
    daemon.crash();
    let mut again = start(world);
    front(world, Some("amal"));
    assert!(wait_until(WAIT, || call(shell, &Day { date: TODAY })
        .unwrap()
        .events
        .len()
        == 1));
    assert_eq!(again.terminate(), Some(0));
    // A damaged book is reported, never overwritten.
    let file = world.dir.join("books/amal.events");
    std::fs::write(&file, b"ULTARSTATE1\nbroken").unwrap();
    let mut third = start(world);
    front(world, Some("amal"));
    assert!(wait_until(WAIT, || call(app, &add("x", 1))
        .unwrap()
        .outcome
        == CalendarOutcome::Unavailable));
    assert_eq!(std::fs::read(&file).unwrap(), b"ULTARSTATE1\nbroken");
    assert_eq!(third.terminate(), Some(0));
}

fn switch_people_and_refusals(world: &World, app: &Client, shell: &Client) {
    // Another person sees an empty calendar; amal's comes back with her.
    front(world, Some("badr"));
    assert!(wait_until(WAIT, || call(shell, &Day { date: TODAY })
        .unwrap()
        .events
        .is_empty()));
    front(world, Some("amal"));
    assert!(wait_until(WAIT, || call(shell, &Day { date: TODAY })
        .unwrap()
        .events
        .len()
        == 2));
    // changed under its id, and only by the calendar app
    let edit = Edit {
        id: 2,
        event: add("نادي", 660),
    };
    assert!(matches!(
        shell.call(&edit, WAIT),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
    let done = call(app, &edit).unwrap().outcome;
    assert_eq!(done, CalendarOutcome::Done(2));
    let day = call(shell, &Day { date: TODAY }).unwrap();
    assert_eq!((day.events[1].id, day.events[1].start_minute), (2, 660));
    assert_eq!(
        call(app, &Remove { id: 1 }).unwrap().outcome,
        CalendarOutcome::Done(1)
    );
    assert_eq!(
        call(app, &Remove { id: 1 }).unwrap().outcome,
        CalendarOutcome::Unknown
    );
    // The shell may only read; other apps nothing.
    assert!(matches!(
        shell.call(&add("x", 0), WAIT),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
    let other = world.client("app.other");
    assert!(matches!(
        other.call(&Day { date: TODAY }, WAIT),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
}

/// A settings service that knows the time zone, and a notification service that keeps the posts.
fn neighbours(world: &World, zone: &'static str) -> Arc<Mutex<Vec<Post>>> {
    world.serve("system.settingsd", "settings", move |request| {
        let _ = request.respond::<settings::Get>(|get| {
            assert_eq!(get.key, "datetime.timezone.name");
            Ok(settings::GetReply {
                value: Some(SettingValue::Text(zone.into())),
            })
        });
    });
    let posts: Arc<Mutex<Vec<Post>>> = Arc::default();
    let kept = posts.clone();
    world.serve("system.notifyd", "notify", move |request| {
        let _ = request.respond::<Post>(|post| {
            kept.lock().unwrap().push(post);
            Ok(PostReply { id: 1 })
        });
    });
    posts
}

const IDS: [&str; 5] = [
    "system.calendard",
    "system.sessiond",
    "app.calendar",
    "system.settingsd",
    "system.notifyd",
];

#[test]
fn whole_events_are_kept_and_listed_in_the_time_zone_of_the_person() {
    let world = World::new("cal-whole", POLICY, &IDS);
    neighbours(&world, "Europe/Berlin");
    let _daemon = start(&world);
    let app = world.client("app.calendar");
    let changed = app.subscribe::<Changed>().unwrap();
    front(&world, Some("amal"));
    changed.recv_timeout(WAIT).unwrap();
    let course = Entry {
        title: "Kurs".into(),
        date: TODAY,
        start_minute: 600,
        duration_minutes: 60,
        zone: "America/New_York".into(),
        rule: "FREQ=WEEKLY".into(),
        ..Entry::default()
    };
    let put = |event: &Entry| Put {
        id: None,
        instead_of: None,
        event: event.clone(),
    };
    assert_eq!(
        call(&app, &put(&course)).unwrap().outcome,
        CalendarOutcome::Done(1)
    );
    let range = Range {
        from: TODAY,
        days: 14,
    };
    let listed = || call(&app, &range).unwrap().events;
    // ten in New York is four in the afternoon in Berlin
    let days: Vec<_> = listed()
        .iter()
        .map(|o| (o.date.day, o.start_minute))
        .collect();
    assert_eq!(days, [(24, 960), (1, 960)]);
    // the person travels: the same moments at other times of the day
    let there = SettingValue::Text("Asia/Tokyo".into());
    let moved = settings::Changed {
        key: "datetime.timezone.name".into(),
        value: there,
    };
    world.client("system.settingsd").publish(&moved).unwrap();
    assert!(wait_until(WAIT, || listed()[0].start_minute == 0
        && listed()[0].date.day == 25));
    let skip = Skip { id: 1, own: TODAY };
    assert_eq!(call(&app, &skip).unwrap().outcome, CalendarOutcome::Done(1));
    assert_eq!(listed().len(), 1);
    others_come_and_all_go_out(&app, course);
}

/// Others' events: a known one is changed, a wrong one counted; all read out with their ids.
fn others_come_and_all_go_out(app: &Client, course: Entry) {
    let own = call(app, &Get { id: 1 }).unwrap().event.unwrap();
    assert!(own.uid.ends_with("@ultar") && own.skipped == [TODAY]);
    let mut wrong = course.clone();
    wrong.date.month = 13;
    let import = Import {
        events: vec![
            Entry {
                title: "Kurs 2".into(),
                ..own
            },
            course,
            wrong,
        ],
    };
    let reply = call(app, &import).unwrap();
    assert_eq!(
        (reply.added, reply.changed, reply.refused, reply.unavailable),
        (1, 1, 1, false)
    );
    let all = call(app, &All { after: 0 }).unwrap();
    let ids: Vec<_> = all
        .events
        .iter()
        .map(|(id, e)| (*id, e.title.as_str()))
        .collect();
    assert_eq!((ids, all.more), (vec![(1, "Kurs 2"), (2, "Kurs")], false));
}

#[test]
fn a_reminder_missed_while_the_device_was_off_comes_at_the_sign_in_and_only_once() {
    let world = World::new("cal-remind", POLICY, &IDS);
    let posts = neighbours(&world, "Europe/Berlin");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let here = Zone::named("Europe/Berlin").unwrap();
    // begins in ten minutes, the reminder was due twenty minutes ago
    let (day, minute) = here.wall(now + 600);
    let event = Entry {
        title: "Arzt".into(),
        date: ultar_ical::date_of(day).unwrap(),
        start_minute: minute,
        duration_minutes: 30,
        zone: "Europe/Berlin".into(),
        place: "Praxis".into(),
        reminder: Some(30),
        ..Entry::default()
    };
    let books = world.subdir("books");
    store::save(&books.join("amal.events"), &(1u64, vec![(1u64, event)])).unwrap();
    store::save(&books.join("amal.given"), &(now - 3600)).unwrap();
    for round in 0..2 {
        let mut daemon = start(&world);
        front(&world, Some("amal"));
        assert!(wait_until(WAIT, || !posts.lock().unwrap().is_empty()));
        let app = world.client("app.calendar");
        assert_eq!(call(&app, &All { after: 0 }).unwrap().events.len(), 1);
        std::thread::sleep(Duration::from_millis(500));
        let all = posts.lock().unwrap();
        assert_eq!(
            (all.len(), all[0].app_id.as_str()),
            (1, "calendar"),
            "round {round}"
        );
        assert_eq!(
            all[0].title.args,
            [ultar_bus::TextArg::Verbatim("Arzt · Praxis".into())]
        );
        drop(all);
        assert_eq!(daemon.terminate(), Some(0));
    }
}

#[test]
fn the_file_of_the_version_before_is_read_and_stays_for_a_way_back() {
    let world = World::new("cal-old", POLICY, &IDS);
    neighbours(&world, "Asia/Damascus");
    let books = world.subdir("books");
    let old = ultar_calendard::old::Book {
        next_id: 4,
        events: vec![ultar_calendard::old::Event {
            id: 4,
            date: TODAY,
            start_minute: 600,
            duration_minutes: 30,
            title: "طبيب".into(),
        }],
    };
    store::save(&books.join("amal.cal"), &old).unwrap();
    let before = std::fs::read(books.join("amal.cal")).unwrap();
    let _daemon = start(&world);
    front(&world, Some("amal"));
    let app = world.client("app.calendar");
    assert!(wait_until(WAIT, || !call(&app, &Day { date: TODAY })
        .unwrap()
        .events
        .is_empty()));
    assert_eq!(
        call(&app, &add("neu", 700)).unwrap().outcome,
        CalendarOutcome::Done(5)
    );
    assert_eq!(std::fs::read(books.join("amal.cal")).unwrap(), before);
    let kept: (u64, Vec<(u64, Entry)>) = store::load(&books.join("amal.events")).unwrap();
    assert_eq!((kept.0, kept.1.len()), (5, 2));
}

/// Nothing of a removed account stays (OFFEN-PLAN 1.6); the others keep their events.
#[test]
fn the_events_of_a_removed_account_are_deleted() {
    let world = World::new("calendar-removed", POLICY, &IDS);
    let books = world.subdir("books");
    let of =
        |name: &str| ["events", "given", "cal"].map(|kind| books.join(format!("{name}.{kind}")));
    for file in ["anna", "bert"].iter().flat_map(|name| of(name)) {
        std::fs::write(file, "x").unwrap();
    }
    let _daemon = start(&world);
    world.accounts_removed(&["anna"]);
    assert!(wait_until(WAIT, || of("anna").iter().all(|f| !f.exists())));
    assert!(of("bert").iter().all(|f| f.exists()));
}
