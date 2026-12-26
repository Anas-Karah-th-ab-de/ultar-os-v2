//! What wakes a sleeping service, and how its end is told: rest, not failure.

use super::*;

const RESTING: Option<ServiceState> = Some(ServiceState::Resting);

/// How often a service was started.
fn starts(sup: &Supervisor, name: &str) -> u32 {
    sup.units[name].starts()
}

/// A service that sleeps until it is called, and does not stay when nobody needs it.
const SLEEPS: &str = "restart = \"on-failure\"\nwake = [\"call:x\"]\nidle_stop = 60";

#[test]
fn a_call_wakes_the_one_service_that_names_it_and_a_leaving_one_comes_back() {
    use ultar_bus::messages::init::WakeOutcome;
    let dir = temp("wake");
    // leaves by itself after a moment, like a service nobody needs
    let brief = "exec = \"/bin/sh\"\nargs = [\"-c\", \"sleep 0.3\"]\nmanual = true\n\
                 restart = \"on-failure\"\nwake = [\"call:ocr\"]\nidle_stop = 60";
    let other = "exec = \"/bin/sleep\"\nargs = [\"30\"]\nmanual = true";
    let mut sup = supervisor(&dir, vec![spec("reader", brief), spec("other", other)]);
    sup.tick(Instant::now());
    assert_eq!(sup.state_of("reader"), RESTING);
    // a name nobody is woken by, even the name of a service: nobody
    for name in ["llm", "other", "reader"] {
        assert_eq!(
            sup.wake(name, "system.x", Instant::now()),
            WakeOutcome::Nobody
        );
    }
    assert_eq!(sup.state_of("other"), Some(ServiceState::Stopped));
    assert_eq!(
        sup.wake("ocr", "system.captured", Instant::now()),
        WakeOutcome::Coming
    );
    assert_eq!(sup.state_of("reader"), Some(ServiceState::Running));
    // a call while it runs without offering its name: it starts again once it has ended
    assert_eq!(
        sup.wake("ocr", "system.captured", Instant::now()),
        WakeOutcome::Coming
    );
    assert!(drive(&mut sup, |s| starts(s, "reader") == 2));
    // nobody called during the second run: it rests, not counted as a failure
    assert!(drive(&mut sup, |s| s.state_of("reader") == RESTING));
    assert_eq!(sup.status()[1].restarts, 0);
    assert_eq!(
        sup.wake("ocr", "system.captured", Instant::now()),
        WakeOutcome::Coming
    );
    sup.begin_shutdown(Instant::now());
    assert_eq!(
        sup.wake("ocr", "system.captured", Instant::now()),
        WakeOutcome::Unable
    );
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

/// Waits until nothing of `sup` runs any more; for it that was at `now`.
fn all_end(sup: &mut Supervisor, now: Instant) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while sup.status().iter().any(|s| s.pid != 0) {
        assert!(Instant::now() < deadline, "{}", sup.status_text());
        std::thread::sleep(Duration::from_millis(5));
        reap_own(sup, now);
    }
}

/// A service on demand that crashes again and again (its reader dies of a picture) is not off
/// until the device starts anew: after a rest the next call gives it one more try, and one good
/// run ends the row. A call never waits for a start that comes too late for it.
#[test]
fn a_call_gives_a_service_that_crashed_one_more_try_after_its_rest() {
    use ultar_bus::messages::init::WakeOutcome::{Coming, Unable};
    let dir = temp("crashrest");
    let good = dir.join("good");
    let file = format!(
        "exec = \"/bin/sh\"\nargs = [\"-c\", \"test -e {}\"]\nmanual = true\n{SLEEPS}",
        good.display()
    );
    let mut sup = supervisor(&dir, vec![spec("reader", &file)]);
    let call = |sup: &mut Supervisor, now| sup.wake("x", "app.images", now);
    let seen = |sup: &Supervisor| (sup.state_of("reader"), starts(sup, "reader"));
    let (failed, backoff) = (Some(ServiceState::Failed), Some(ServiceState::Backoff));
    let mut now = Instant::now();
    assert_eq!(call(&mut sup, now), Coming);
    all_end(&mut sup, now);
    while sup.state_of("reader") == backoff {
        let next = sup.next_deadline().unwrap();
        let soon = next.duration_since(now) < Duration::from_secs(20);
        assert_eq!(call(&mut sup, now) == Coming, soon, "{:?}", next - now);
        now = next;
        sup.tick(now);
        all_end(&mut sup, now);
    }
    assert_eq!(seen(&sup), (failed, 10));
    // its rest: whoever calls hears it at once
    let rest = crate::unit::CRASH_REST;
    assert_eq!(call(&mut sup, now + rest / 2), Unable);
    assert_eq!(seen(&sup), (failed, 10));
    // then one more try, not ten
    now += rest;
    assert_eq!(call(&mut sup, now), Coming);
    all_end(&mut sup, now);
    assert_eq!(seen(&sup), (failed, 11));
    assert_eq!(call(&mut sup, now + Duration::from_secs(1)), Unable);
    // the next one works, and the row is over: what fails now is the first of a new one
    std::fs::write(&good, b"").unwrap();
    now += rest;
    assert_eq!(call(&mut sup, now), Coming);
    all_end(&mut sup, now);
    assert_eq!(seen(&sup), (RESTING, 12));
    std::fs::remove_file(&good).unwrap();
    assert_eq!(call(&mut sup, now), Coming);
    all_end(&mut sup, now);
    assert_eq!(seen(&sup), (backoff, 13));
}

/// Three services that sleep: one woken by a topic, one by `device` appearing, one by a timer.
fn sleepers(dir: &std::path::Path, device: &std::path::Path) -> Supervisor {
    let life = "manual = true\nrestart = \"on-failure\"\nidle_stop = 60";
    let run = "exec = \"/bin/sleep\"\nargs = [\"30\"]";
    let file = |wake: &str| format!("{run}\n{life}\nwake = [\"{wake}\"]");
    let specs = vec![
        spec("hears", &file("topic:mesh.peer")),
        spec("sees", &file(&format!("path:{}", device.display()))),
        spec("ticks", &file("timer:10s")),
    ];
    supervisor(dir, specs)
}

#[test]
fn a_topic_wakes_its_service_once() {
    use ultar_bus::messages::init::WakeOutcome;
    let dir = temp("topic");
    let mut sup = sleepers(&dir, &dir.join("device"));
    let now = Instant::now();
    sup.tick(now);
    assert_eq!(sup.state_of("hears"), RESTING);
    // a topic nobody is woken by; a call of that name is not the topic
    let wake = |sup: &mut Supervisor, name: &str| sup.wake(name, "system.meshd", now);
    assert_eq!(wake(&mut sup, "topic:net.state"), WakeOutcome::Nobody);
    assert_eq!(wake(&mut sup, "mesh.peer"), WakeOutcome::Nobody);
    assert_eq!(wake(&mut sup, "topic:mesh.peer"), WakeOutcome::Coming);
    assert_eq!(sup.state_of("hears"), Some(ServiceState::Running));
    // published again while it runs: it hears that itself, nothing is started twice
    assert_eq!(wake(&mut sup, "topic:mesh.peer"), WakeOutcome::Coming);
    assert_eq!(starts(&sup, "hears"), 1);
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

/// A drive has no fixed name: a trigger that ends in `*` wakes its service for every new entry
/// of the folder, not for one that is still there; two services of one path are both woken.
#[test]
fn every_new_entry_of_a_folder_wakes_its_services() {
    let dir = temp("entries");
    let media = dir.join("media");
    std::fs::create_dir_all(media.join("disk-0")).unwrap();
    let file = format!(
        "exec = \"/bin/true\"\nmanual = true\nrestart = \"on-failure\"\nidle_stop = 60\n\
         wake = [\"path:{}/usb*\"]",
        media.display()
    );
    let mut sup = supervisor(&dir, vec![spec("one", &file), spec("two", &file)]);
    let start = Instant::now();
    let after = |s: u64| start + Duration::from_secs(s);
    let states = |s: &Supervisor| [s.state_of("one"), s.state_of("two")];
    let both = |s: &Supervisor| [starts(s, "one"), starts(s, "two")];
    sup.tick(start);
    assert_eq!(both(&sup), [0; 2], "another name");
    std::fs::create_dir(media.join("usb0-0")).unwrap();
    sup.tick(after(3));
    assert!(drive(&mut sup, |s| states(s) == [RESTING; 2]));
    // it is still there: nothing new
    sup.tick(after(600));
    assert_eq!(both(&sup), [1; 2]);
    // a second drive, and the first one put in again
    std::fs::create_dir(media.join("usb1-0")).unwrap();
    sup.tick(after(603));
    assert_eq!(both(&sup), [2; 2]);
    std::fs::remove_dir(media.join("usb0-0")).unwrap();
    sup.tick(after(606));
    std::fs::create_dir(media.join("usb0-0")).unwrap();
    assert!(drive(&mut sup, |s| states(s) == [RESTING; 2]));
    sup.tick(after(609));
    assert_eq!(both(&sup), [3; 2]);
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

/// A topic that is published while its service is just ending is not lost: the service is
/// started once more. One that heard it and went on for a while is not.
#[test]
fn a_topic_in_the_last_moment_of_its_service_starts_it_again() {
    let dir = temp("lastmoment");
    let brief = "exec = \"/bin/sh\"\nargs = [\"-c\", \"sleep 0.4\"]\nmanual = true\n\
                 restart = \"on-failure\"\nwake = [\"topic:mesh.peer\"]\nidle_stop = 60";
    let mut sup = supervisor(&dir, vec![spec("hears", brief)]);
    let count = |s: &Supervisor| starts(s, "hears");
    let rests = |s: &Supervisor| s.state_of("hears") == RESTING;
    let now = Instant::now();
    sup.tick(now);
    sup.wake("topic:mesh.peer", "system.meshd", now);
    assert_eq!(sup.state_of("hears"), Some(ServiceState::Running));
    // long ago when it ends: it has heard it
    let Some(long_ago) = now.checked_sub(Duration::from_secs(10)) else {
        return;
    };
    sup.wake("topic:mesh.peer", "system.meshd", long_ago);
    assert!(drive(&mut sup, rests));
    assert_eq!(count(&sup), 1);
    // now it runs again, and is wanted in the moment it ends
    sup.wake("topic:mesh.peer", "system.meshd", Instant::now());
    assert_eq!(count(&sup), 2);
    sup.wake("topic:mesh.peer", "system.meshd", Instant::now());
    assert!(drive(&mut sup, |s| count(s) == 3));
    // … and then rests, because nobody wanted it again; none of it was a restart
    assert!(drive(&mut sup, rests));
    assert_eq!((count(&sup), sup.status()[0].restarts), (3, 0));
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

#[test]
fn a_path_that_appears_and_a_timer_wake_their_services() {
    let dir = temp("pathtimer");
    let device = dir.join("device");
    let mut sup = sleepers(&dir, &device);
    let start = Instant::now();
    let after = |s: u64| start + Duration::from_secs(s);
    sup.tick(start);
    // the path is looked at every 2 s; it wakes when it appears
    sup.tick(after(3));
    assert_eq!(sup.state_of("sees"), RESTING);
    std::fs::write(&device, b"").unwrap();
    sup.tick(after(6));
    assert_eq!(sup.state_of("sees"), Some(ServiceState::Running));
    // the timer fires one interval after the start of the system
    assert_eq!(sup.state_of("ticks"), RESTING);
    sup.tick(after(11));
    assert_eq!(sup.state_of("ticks"), Some(ServiceState::Running));
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

/// A service that ends because nobody needs it is at rest; a failure of it is one, and so is
/// not what the service manager itself ended.
#[test]
fn a_service_that_nobody_needs_ends_at_rest() {
    let dir = temp("atrest");
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let file = |exec: &str| format!("exec = \"{exec}\"\n{SLEEPS}");
    let specs = vec![
        spec("sleeper", &file("/bin/true")),
        spec("faulty", &file("/bin/false")),
        spec("ended", &format!("{}\nargs = [\"30\"]", file("/bin/sleep"))),
        spec("daemon", "exec = \"/bin/true\""),
    ];
    let mut sup = supervisor(&dir, specs);
    let seen = std::rc::Rc::clone(&lines);
    sup.journal = Box::new(move |line| seen.borrow_mut().push(line.to_owned()));
    let exit_of = |name: &str| {
        let prefix = format!("exit {name} ");
        let lines = lines.borrow();
        lines.iter().find(|x| x.starts_with(&prefix)).cloned()
    };
    let all = |names: &[&str]| names.iter().all(|n| exit_of(n).is_some());
    assert!(drive(&mut sup, |_| all(&["sleeper", "faulty", "daemon"])));
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
    let rested = exit_of("sleeper").unwrap();
    assert!(rested.ends_with(" at rest"), "{rested}");
    for name in ["daemon", "faulty", "ended"] {
        let end = exit_of(name).unwrap();
        assert!(!end.contains("rest"), "{end}");
    }
}
