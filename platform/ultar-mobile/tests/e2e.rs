//! End to end on Linux with the real pieces in one test process: the compositor (headless
//! phone-sized output), the bus broker, a launcher and an authentication service standing in
//! for the real ones, and the phone's two programs as clients on their own threads over
//! real sockets. The pointer and real fingers (injected into the compositor) tap the status
//! bar, the quick settings, the navigation bar and an app; the lock screen lifts the lock
//! only for the right password.

mod e2e_world;
mod stand_ins;

use e2e_world::{World, FALSCH, GEHEIM1};
use stand_ins::{auth, services};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::messages::shell::ShellPerson;
use ultar_bus::{Client, ClientOptions};
use ultar_mobile::click::Click;
use ultar_mobile::model::quick::Toggle;
use ultar_mobile::model::Screen;
use ultar_surface::proto::Role;

#[test]
fn the_shell_shows_its_bars_and_home_and_every_tap_works() {
    let mut w = World::new("shell");
    w.spawn_shell();
    w.until("bars and home", |w| {
        let r = w.roles();
        r.iter().filter(|r| matches!(r, Role::Panel { .. })).count() == 2
            && r.contains(&Role::Background)
    });
    w.until("home", |w| w.screen() == Some(Screen::Home));
    // their answers move what is on the screen: no tap before
    w.until_the_services_are_known();
    // Status bar → quick settings as a sheet between the bars.
    w.tap(&Click::Status, false);
    w.until("quick settings", |w| w.screen() == Some(Screen::Quick));
    w.until("the sheet", |w| {
        w.roles().iter().any(|r| matches!(r, Role::Popup { .. }))
    });
    w.tap(&Click::Toggle(Toggle::Dnd), false);
    w.until("do not disturb on", |w| w.seen.lock().unwrap().dnd);
    // Torch (power service) and mobile data (radio service), as on the first Ultar phone.
    w.tap(&Click::Toggle(Toggle::Torch), false);
    w.until("torch on", |w| {
        w.starts.lock().unwrap().contains(&"torch=true".to_owned())
    });
    w.tap(&Click::Toggle(Toggle::MobileData), false);
    w.until("mobile data on", |w| {
        w.starts.lock().unwrap().contains(&"data=true".to_owned())
    });
    // Navigation bar: home closes the sheet.
    w.tap(&Click::Home, false);
    w.until("home again", |w| w.screen() == Some(Screen::Home));
    w.until("the sheet closed", |w| {
        !w.roles().iter().any(|r| matches!(r, Role::Popup { .. }))
    });
    // Recent apps and back.
    w.tap(&Click::Recents, false);
    w.until("recents", |w| w.screen() == Some(Screen::Recents));
    w.tap(&Click::Back, false);
    w.until("home after back", |w| w.screen() == Some(Screen::Home));
    an_apps_window_follows_the_shell(&mut w);
}

/// A phone has no pointer: a tap presses where the finger goes up, and a finger that moves
/// over nothing operable swipes, on the home screen and on the lock.
#[test]
fn fingers_alone_tap_and_swipe() {
    let mut w = World::new("fingers");
    w.spawn_shell();
    w.until("home", |w| w.screen() == Some(Screen::Home));
    w.until_the_services_are_known();
    w.finger_on(&Click::Status, false);
    w.until("quick settings", |w| w.screen() == Some(Screen::Quick));
    w.finger_on(&Click::Home, false);
    w.until("home again", |w| w.screen() == Some(Screen::Home));
    w.until("the sheet closed", |w| {
        !w.roles().iter().any(|r| matches!(r, Role::Popup { .. }))
    });
    // up over the free part of the home screen: the search
    w.finger((180.0, 520.0), (180.0, 300.0));
    w.until("the search", |w| w.screen() == Some(Screen::Search));

    let mut w = World::new("fingerlock");
    w.spawn_lock();
    assert_eq!(w.lock(), Some(true));
    w.until("locked", |w| w.comp.state.locked());
    w.until("the cover", |w| w.rect(&Click::Unlock, true).is_some());
    w.finger((180.0, 420.0), (180.0, 200.0));
    w.until("the sign-in", |w| w.seen.lock().unwrap().field.is_some());
}

/// The shell and the services start together: what a late service has to say is asked again.
#[test]
fn services_that_start_after_the_shell_are_asked_again() {
    let mut w = World::new("lateservices");
    w.spawn_shell();
    w.until("home", |w| w.screen() == Some(Screen::Home));
    assert!(!w.seen.lock().unwrap().torch);
    services(&w.bus, &w.stop, &w.starts);
    w.until_the_services_are_known();
}

/// An app's window: it shows in the recent apps; home puts it away; its icon brings it back.
fn an_apps_window_follows_the_shell(w: &mut World) {
    let socket = w.socket.clone();
    let stop = w.stop.clone();
    w.threads.push(std::thread::spawn(move || {
        let mut c = ultar_surface::client::Client::connect(&socket, "org.ultar.files").unwrap();
        let config = ultar_surface::client::WindowConfig::toplevel("notes.txt");
        let mut win = ultar_surface::client::Window::create(&mut c, &config).unwrap();
        while !stop.load(Ordering::SeqCst) {
            if let Ok(Some(e)) = c.next_event(Some(Duration::from_millis(20))) {
                if win.handle(&e) {
                    if let (ultar_surface::proto::Event::Configure(cf), true) = (&e, win.can_draw())
                    {
                        let px = vec![0x80u8; (cf.width * cf.height * 4) as usize];
                        let _ = win.present(&mut c, &px, (cf.width, cf.height), &[]);
                    }
                }
            }
        }
    }));
    w.until("the window in the recent apps", |w| {
        w.seen.lock().unwrap().recents.first().map(String::as_str) == Some("org.ultar.files")
    });
    w.tap(&Click::Home, false);
    w.until("the window put away", |w| {
        w.comp
            .state
            .windows
            .iter()
            .all(|x| x.state == ultar_surface::proto::WindowState::Minimized)
    });
    // Its icon brings the window back instead of starting the app again.
    w.tap(&Click::App("org.ultar.files".into()), false);
    w.until("the window in front again", |w| {
        w.comp
            .state
            .windows
            .iter()
            .any(|x| x.state != ultar_surface::proto::WindowState::Minimized)
    });
    assert!(!w.starts.lock().unwrap().contains(&"files".to_owned()));
    // An app without a window starts through the launcher (its one-part id).
    w.tap(&Click::Home, false);
    w.tap(&Click::App("org.ultar.settings".into()), false);
    w.until("settings started", |w| {
        w.starts.lock().unwrap().contains(&"settings".to_owned())
    });
}

#[test]
fn the_lock_screen_lifts_the_lock_only_for_the_right_password() {
    let mut w = World::new("lock");
    // the helper and voice control follow `lock.state` (SECURITY-AUDIT S-05)
    let follower = Client::connect(&w.bus, ClientOptions::named("helper")).unwrap();
    let said = follower.subscribe::<LockStatus>().unwrap();
    let mut heard = Vec::new();
    w.spawn_lock();
    assert_eq!(w.lock(), Some(true));
    w.until("locked", |w| w.comp.state.locked());
    w.until("lock.state locked", |_| {
        heard.extend(std::iter::from_fn(|| said.try_recv().ok().flatten()));
        heard.last() == Some(&LockStatus { locked: true })
    });
    w.tap(&Click::Unlock, true);
    w.until("the sign-in", |w| w.seen.lock().unwrap().field.is_some());
    // Wrong: still locked.
    w.sign_in(&FALSCH);
    w.until("the wrong password refused", |w| {
        w.seen.lock().unwrap().lock_state.contains("Some(Wrong)")
    });
    assert!(w.comp.state.locked(), "a wrong password does not unlock");
    // Right, after the wait.
    w.sign_in(&GEHEIM1);
    let start = Instant::now();
    while w.comp.state.locked() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "not unlocked: {}",
            w.seen.lock().unwrap().lock_state
        );
        w.pump(20);
    }
    w.until("lock.state unlocked", |_| {
        heard.extend(std::iter::from_fn(|| said.try_recv().ok().flatten()));
        heard.last() == Some(&LockStatus { locked: false })
    });
}

/// Locks and waits until the lock was there and opened by itself.
fn locked_and_opened(w: &mut World, then: impl FnOnce(&mut World)) {
    let follower = Client::connect(&w.bus, ClientOptions::named("helper")).unwrap();
    let said = follower.subscribe::<LockStatus>().unwrap();
    let mut heard = Vec::new();
    w.spawn_lock();
    assert!(w.lock().is_some(), "the lock program answers");
    then(w);
    w.until("locked and open again", |w| {
        heard.extend(std::iter::from_fn(|| said.try_recv().ok().flatten()));
        heard.contains(&LockStatus { locked: true }) && !w.comp.state.locked()
    });
}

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

/// Two people (`docs/architecture/adr-personen.md`): the lock lifts only when the session service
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
    // he signed out: no tap on the cover, the other person's name stands there
    assert_eq!(w.lock(), Some(true));
    sessiond.publish(&SessionState::default()).unwrap();
    w.sign_in(&GEHEIM1);
    w.until("leila's files are there", |_| {
        session.asked.lock().unwrap().len() == 3
    });
    // the shell still shows his home screen: nothing of it is seen before hers is there
    let start = Instant::now();
    w.pump(600);
    let early = start.elapsed() < Duration::from_secs(2);
    assert!(w.comp.state.locked() || !early, "her own home screen first");
    let shell = Client::connect(&w.bus, ClientOptions::named("shell")).unwrap();
    let user = Some("leila".to_owned());
    shell.publish(&ShellPerson { user }).unwrap();
    w.until("leila is in", |w| !w.comp.state.locked());
    assert_eq!(*session.asked.lock().unwrap(), ["anas", "anas", "leila"]);
}
