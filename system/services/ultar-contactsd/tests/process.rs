//! The real `ultar-contactsd` behind the real broker: contacts per person, following who
//! is in front; who may read and who may write; what is answered "done" survives a kill.

use std::time::Duration;
use ultar_bus::messages::contacts::{
    Add, Changed, ContactsOutcome, Get, List, ListReply, Remove, Status, Update, MAX_PAGE,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

/// The rights as the shipped policy gives them: the phone app everything, the service for
/// apps from other systems the list only, every other identity nothing.
const POLICY: &str = r#"
[[rule]]
identity = "system.contactsd"
register = ["contacts"]
publish = ["contacts.changed"]
subscribe = ["session.state", "account.removed"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]

[[rule]]
identity = "app.phone"
call = ["contacts.*"]
subscribe = ["contacts.changed"]

[[rule]]
identity = "system.foreign"
call = ["contacts.list"]

[[rule]]
identity = "app.other"
call = []

[[rule]]
identity = "system.accountd"
publish = ["account.removed"]
"#;

const IDS: [&str; 5] = [
    "system.contactsd",
    "system.sessiond",
    "app.phone",
    "system.foreign",
    "app.other",
];

fn start(world: &World) -> Daemon {
    let dir = world.subdir("books");
    world.spawn(
        env!("CARGO_BIN_EXE_ultar-contactsd"),
        "system.contactsd",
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

fn add(name: &str, number: &str) -> Add {
    Add {
        name: name.into(),
        number: number.into(),
    }
}

fn list(client: &Client) -> ListReply {
    call(client, &List { offset: 0 }).unwrap()
}

fn names(client: &Client) -> Vec<String> {
    list(client).contacts.into_iter().map(|c| c.name).collect()
}

fn denied<T>(result: Result<T, BusError>) -> bool {
    matches!(result, Err(BusError::Remote(ErrorCode::PermissionDenied)))
}

#[test]
fn contacts_belong_to_the_person_in_front() {
    let world = World::new("contacts", POLICY, &IDS);
    let daemon = start(&world);
    let phone = world.client("app.phone");
    let changed = phone.subscribe::<Changed>().unwrap();
    // nobody in front: nothing is listed, nothing is stored
    assert_eq!(list(&phone).status, Status::NoUser);
    assert_eq!(
        call(&phone, &add("x", "1")).unwrap().outcome,
        ContactsOutcome::NoUser
    );
    front(&world, Some("amal"));
    changed.recv_timeout(WAIT).unwrap();
    assert_eq!(
        call(&phone, &add("منى", "+963 944 000 111"))
            .unwrap()
            .outcome,
        ContactsOutcome::Done(1)
    );
    changed.recv_timeout(WAIT).unwrap();
    assert_eq!(
        call(&phone, &add("Badr", "UOS-1234-5678")).unwrap().outcome,
        ContactsOutcome::Done(2)
    );
    for (name, number) in [("", "1"), ("x", "not a number"), ("a\nb", "1")] {
        assert_eq!(
            call(&phone, &add(name, number)).unwrap().outcome,
            ContactsOutcome::Invalid
        );
    }
    let all = list(&phone);
    assert_eq!((all.status, all.total, all.next), (Status::Ready, 2, None));
    assert_eq!(names(&phone), ["Badr", "منى"]);
    let update = Update {
        id: 2,
        name: "Badr Ali".into(),
        number: "011 222 333".into(),
    };
    assert_eq!(
        call(&phone, &update).unwrap().outcome,
        ContactsOutcome::Done(2)
    );
    let got = call(&phone, &Get { id: 2 }).unwrap().contact.unwrap();
    assert_eq!(
        (got.name.as_str(), got.number.as_str()),
        ("Badr Ali", "011 222 333")
    );
    assert!(call(&phone, &Get { id: 9 }).unwrap().contact.is_none());
    who_may_do_what(&world, &phone);
    other_people(&world, &phone);
    restart_and_damage(&world, daemon, &phone);
}

/// The service for apps from other systems reads the list and nothing else; an app
/// without a rule reaches nothing.
fn who_may_do_what(world: &World, phone: &Client) {
    let foreign = world.client("system.foreign");
    assert_eq!(names(&foreign), names(phone));
    assert!(denied(foreign.call(&add("x", "1"), WAIT)));
    assert!(denied(foreign.call(&Remove { id: 1 }, WAIT)));
    assert!(denied(foreign.call(&Get { id: 1 }, WAIT)));
    let update = Update {
        id: 1,
        name: "x".into(),
        number: "1".into(),
    };
    assert!(denied(foreign.call(&update, WAIT)));
    assert!(foreign.subscribe::<Changed>().is_err());
    let other = world.client("app.other");
    assert!(denied(other.call(&List { offset: 0 }, WAIT)));
    assert!(denied(other.call(&Get { id: 1 }, WAIT)));
    assert!(denied(other.call(&add("x", "1"), WAIT)));
    assert_eq!(names(phone).len(), 2, "nothing of this changed the book");
}

/// Another person sees their own (empty) contacts, never the first person's; with nobody
/// in front nothing is listed.
fn other_people(world: &World, phone: &Client) {
    front(world, Some("badr"));
    assert!(wait_until(WAIT, || list(phone).total == 0
        && list(phone).status == Status::Ready));
    assert!(call(phone, &Get { id: 1 }).unwrap().contact.is_none());
    assert_eq!(
        call(phone, &add("only badr's", "5")).unwrap().outcome,
        ContactsOutcome::Done(1)
    );
    front(world, None);
    assert!(wait_until(WAIT, || list(phone).status == Status::NoUser));
    assert!(list(phone).contacts.is_empty());
    // a name that is no file name is nobody (nothing outside the directory is ever read)
    front(world, Some("../amal"));
    assert!(wait_until(WAIT, || list(phone).status == Status::NoUser));
    front(world, Some("amal"));
    assert!(wait_until(WAIT, || names(phone) == ["Badr Ali", "منى"]));
    assert_eq!(
        call(phone, &Remove { id: 1 }).unwrap().outcome,
        ContactsOutcome::Done(1)
    );
    assert_eq!(
        call(phone, &Remove { id: 1 }).unwrap().outcome,
        ContactsOutcome::Unknown
    );
}

fn restart_and_damage(world: &World, mut daemon: Daemon, phone: &Client) {
    // Stored: what was answered "done" is there after the service was killed.
    daemon.crash();
    let mut again = start(world);
    front(world, Some("amal"));
    assert!(wait_until(WAIT, || names(phone) == ["Badr Ali"]));
    // the files are the service's alone
    let file = world.dir.join("books/amal.contacts");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(again.terminate(), Some(0));
    // A damaged book is reported, never listed and never overwritten.
    std::fs::write(&file, b"ULTARSTATE1\nbroken").unwrap();
    let mut third = start(world);
    front(world, Some("amal"));
    assert!(wait_until(WAIT, || list(phone).status == Status::Unavailable));
    assert!(list(phone).contacts.is_empty());
    assert_eq!(
        call(phone, &add("x", "1")).unwrap().outcome,
        ContactsOutcome::Unavailable
    );
    assert_eq!(std::fs::read(&file).unwrap(), b"ULTARSTATE1\nbroken");
    // the other person's book is untouched by it
    front(world, Some("badr"));
    assert!(wait_until(WAIT, || names(phone) == ["only badr's"]));
    assert_eq!(third.terminate(), Some(0));
}

#[test]
fn a_long_list_comes_in_pages() {
    let world = World::new("contacts-pages", POLICY, &IDS);
    let _daemon = start(&world);
    let phone = world.client("app.phone");
    front(&world, Some("amal"));
    assert!(wait_until(WAIT, || list(&phone).status == Status::Ready));
    let count = MAX_PAGE + 20;
    for i in 0..count {
        let outcome = call(&phone, &add(&format!("n{i:04}"), &format!("{i}")))
            .unwrap()
            .outcome;
        assert!(
            matches!(outcome, ContactsOutcome::Done(_)),
            "{i}: {outcome:?}"
        );
    }
    let first = list(&phone);
    assert_eq!(first.contacts.len(), MAX_PAGE);
    assert_eq!(first.total as usize, count);
    let next = first.next.expect("a second page");
    let second = call(&phone, &List { offset: next }).unwrap();
    assert_eq!((second.contacts.len(), second.next), (20, None));
    assert_eq!(second.contacts[19].name, format!("n{:04}", count - 1));
    let past = call(&phone, &List { offset: u32::MAX }).unwrap();
    assert!(past.contacts.is_empty() && past.next.is_none());
}

/// Nothing of a removed account stays (OFFEN-PLAN 1.6), also when the service hears of it only at
/// its next start; the books of the others are not touched.
#[test]
fn the_book_of_a_removed_account_is_deleted() {
    let world = World::new("contacts-removed", POLICY, &IDS);
    let books = world.subdir("books");
    let book = |name: &str| books.join(format!("{name}.contacts"));
    for name in ["anna", "bert", "clara"] {
        std::fs::write(book(name), "x").unwrap();
    }
    world.accounts_removed(&["anna", "../books/clara"]);
    let _daemon = start(&world);
    assert!(wait_until(WAIT, || !book("anna").exists()));
    assert!(book("bert").exists());
    world.accounts_removed(&["anna", "bert"]);
    assert!(wait_until(WAIT, || !book("bert").exists()));
    assert!(book("clara").exists());
}
