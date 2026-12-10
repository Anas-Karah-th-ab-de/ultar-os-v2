//! Commands from the company portal and the ticket for the bought helper key, against the fake
//! server of `link_tests.rs` (split off from it).

use super::*;

fn command(id: i64, command: &str, text: &str) -> RemoteCommand {
    RemoteCommand {
        id,
        command: command.into(),
        text: text.into(),
    }
}

fn signed_in_link(t: &T, now: Instant) -> Link<Fake> {
    let mut link = t.link();
    t.fake
        .0
        .borrow_mut()
        .accounts
        .insert("anas".into(), "pw".into());
    link.call(sign_in("anas", "pw"), now).outcome.unwrap();
    link
}

#[test]
fn commands_of_the_portal_are_asked_for_every_minute_and_only_known_ones_run() {
    let t = T::new(Fake::up());
    let now = Instant::now();
    let mut link = t.link();
    // signed out: never asked, no wake
    assert_eq!(link.next_wake(), None);
    assert!(link.due_commands(now).is_empty());
    assert_eq!(t.fake.0.borrow().asked_commands, 0);

    let mut link = signed_in_link(&t, now);
    // signed in and never asked: due at once
    assert!(link.next_wake().is_some_and(|at| at <= Instant::now()));
    let long = "x".repeat(300);
    t.fake.0.borrow_mut().commands = vec![
        command(1, "ring", ""),
        command(2, "wipe", ""),
        command(3, "message", &long),
    ];
    let got = link.due_commands(now);
    assert_eq!(
        got.iter().map(|c| c.command.as_str()).collect::<Vec<_>>(),
        ["ring", "message"]
    );
    assert_eq!(got[1].text.chars().count(), remote::MAX_TEXT);
    // an unknown command is never run and reported failed at once
    assert_eq!(t.fake.0.borrow().reported, vec![(2, false)]);
    link.command_done(1, true);
    assert_eq!(t.fake.0.borrow().reported.last(), Some(&(1, true)));

    // asked again only after a minute
    assert!(link.due_commands(now + Duration::from_secs(30)).is_empty());
    assert_eq!(t.fake.0.borrow().asked_commands, 1);
    assert_eq!(link.next_wake(), Some(now + COMMAND_POLL));
    link.due_commands(now + COMMAND_POLL);
    assert_eq!(t.fake.0.borrow().asked_commands, 2);

    // the server away: nothing, and asked again a minute later (no busy loop)
    t.fake.0.borrow_mut().up = false;
    let later = now + COMMAND_POLL * 2;
    assert!(link.due_commands(later).is_empty());
    assert_eq!(link.next_wake(), Some(later + COMMAND_POLL));
}

#[test]
fn a_ticket_for_the_helper_key_only_while_it_is_bought() {
    let t = T::new(Fake::up());
    let now = Instant::now();
    assert!(!t.link().helper_ticket().ok, "signed out");
    let mut link = signed_in_link(&t, now);
    assert!(!link.helper_ticket().ok, "not bought");
    let far = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3600;
    // bought a moment ago: the ticket call itself asks for the functions again
    t.fake.0.borrow_mut().features = vec![("helper".into(), far)];
    let ticket = link.helper_ticket();
    assert!(ticket.ok);
    assert_eq!(ticket.server, format!("https://{DEFAULT_SERVER}"));
    assert!(ticket.ticket.starts_with("ticket-of-"));
    assert_eq!(ticket.until, far);
    // ran out
    t.fake.0.borrow_mut().features = vec![("helper".into(), 1)];
    link.refresh();
    assert!(!link.helper_ticket().ok);
}
