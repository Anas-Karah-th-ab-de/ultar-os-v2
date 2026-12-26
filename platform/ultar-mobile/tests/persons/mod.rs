//! The lock and the people of the device: nobody has an account, another person comes (OFFEN-PLAN 1.6).

use super::*;

/// A phone without any account (no installer ran): the lock opens by itself.
#[test]
fn a_phone_without_accounts_is_not_locked_out() {
    locked_and_opened(&mut World::new("noaccount"), |_| {});
}

/// The same when the authentication service is still starting while the lock comes up.
#[test]
fn a_phone_without_accounts_opens_once_the_authentication_service_answers() {
    locked_and_opened(&mut World::new("lateauth"), |w| {
        w.until("locked", |w| w.comp.state.locked());
        w.pump(500);
        assert!(w.comp.state.locked(), "no answer keeps it closed");
        auth(&w.bus, &w.stop, &[]);
    });
}

/// Accounts that cannot be read are not "no account" (their file is damaged, or the disk is): the
/// lock stays closed and says why.
#[test]
fn a_phone_whose_accounts_cannot_be_read_stays_locked() {
    let mut w = World::new("unreadable");
    stand_ins::auth_unreadable(&w.bus, &w.stop);
    w.spawn_lock();
    assert_eq!(w.lock(), Some(true));
    w.pump(3000); // (it asks again every two seconds)
    assert!(w.comp.state.locked(), "nobody knows that there is none");
    w.tap(&Click::Unlock, true);
    w.until("it says why", |w| {
        let seen = w.seen.lock().unwrap();
        seen.lock_state.contains("Some(Unavailable)")
    });
}

/// Two people (`docs/archiv/architecture/adr-personen.md`): the lock lifts only when the session service
/// lets the person in; after a session ended the other one is offered at once.
#[test]
fn the_lock_lifts_for_the_next_person_once_their_files_are_in_place() {
    use ultar_bus::messages::session::{SessionOutcome as O, SessionState};
    let mut w = World::new("persons");
    let (sessiond, session) = stand_ins::session(&w.bus, &w.stop);
    *session.answers.lock().unwrap() = vec![O::Files, O::Done, O::Done];
    w.spawn_lock();
    assert_eq!(w.lock(), Some(true));
    w.tap(&Click::Unlock, true);
    w.sign_in(&GEHEIM1);
    w.until("his files are not there", |w| {
        w.seen.lock().unwrap().lock_state.contains("Some(Files)")
    });
    assert!(w.comp.state.locked(), "the password alone lifts nothing");
    w.sign_in(&GEHEIM1);
    w.until("anas is in", |w| !w.comp.state.locked());
    let shell = Client::connect(&w.bus, ClientOptions::named("shell")).unwrap();
    let shows = |user: &str| {
        let user = Some(user.to_owned());
        shell.publish(&ShellPerson { user }).unwrap();
    };
    shows("anas");
    // he signed out: no tap on the cover, the other person's name stands there
    assert_eq!(w.lock(), Some(true));
    sessiond.publish(&SessionState::default()).unwrap();
    w.sign_in(&GEHEIM1);
    w.until("leila's files are there", |_| {
        session.asked.lock().unwrap().len() == 3
    });
    // the shell still shows his home screen: nothing of it is seen before hers is there, however
    // long that takes (longer than the lock waits for a shell that does not come)
    w.pump(4000);
    assert!(w.comp.state.locked(), "her own home screen first");
    shows("leila");
    w.until("leila is in", |w| !w.comp.state.locked());
    assert_eq!(*session.asked.lock().unwrap(), ["anas", "anas", "leila"]);
}
