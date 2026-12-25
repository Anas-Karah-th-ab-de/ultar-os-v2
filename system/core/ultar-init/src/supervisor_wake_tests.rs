//! What wakes a sleeping service, and how its end is told: rest, not failure.

use super::*;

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
    assert_eq!(sup.state_of("reader"), Some(ServiceState::Stopped));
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
    assert!(drive(&mut sup, |s| s
        .status()
        .iter()
        .any(|u| u.name == "reader" && u.restarts == 1)));
    // nobody called during the second run: it rests, not counted as a failure
    assert!(drive(&mut sup, |s| s.state_of("reader")
        == Some(ServiceState::Done)));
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
    assert_eq!(sup.state_of("hears"), Some(ServiceState::Stopped));
    // a topic nobody is woken by; a call of that name is not the topic
    let wake = |sup: &mut Supervisor, name: &str| sup.wake(name, "system.meshd", now);
    assert_eq!(wake(&mut sup, "topic:net.state"), WakeOutcome::Nobody);
    assert_eq!(wake(&mut sup, "mesh.peer"), WakeOutcome::Nobody);
    assert_eq!(wake(&mut sup, "topic:mesh.peer"), WakeOutcome::Coming);
    assert_eq!(sup.state_of("hears"), Some(ServiceState::Running));
    // published again while it runs: it hears that itself, nothing is started twice
    assert_eq!(wake(&mut sup, "topic:mesh.peer"), WakeOutcome::Coming);
    let status = sup.status();
    assert_eq!(
        status.iter().find(|u| u.name == "hears").unwrap().restarts,
        0
    );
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
    let starts = |s: &Supervisor| s.status().iter().map(|u| u.restarts).sum::<u32>();
    sup.tick(start);
    assert_eq!(states(&sup), [Some(ServiceState::Stopped); 2], "another name");
    std::fs::create_dir(media.join("usb0-0")).unwrap();
    sup.tick(after(3));
    assert!(drive(&mut sup, |s| states(s) == [Some(ServiceState::Done); 2]));
    // it is still there: nothing new
    sup.tick(after(600));
    assert_eq!(starts(&sup), 0);
    // a second drive, and the first one put in again
    std::fs::create_dir(media.join("usb1-0")).unwrap();
    sup.tick(after(603));
    assert_eq!(starts(&sup), 2);
    std::fs::remove_dir(media.join("usb0-0")).unwrap();
    sup.tick(after(606));
    std::fs::create_dir(media.join("usb0-0")).unwrap();
    assert!(drive(&mut sup, |s| states(s) == [Some(ServiceState::Done); 2]));
    sup.tick(after(609));
    assert_eq!(starts(&sup), 4);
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
    let restarts = |s: &Supervisor| s.status()[0].restarts;
    let rests = |s: &Supervisor| s.state_of("hears") == Some(ServiceState::Done);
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
    assert_eq!(restarts(&sup), 0);
    // now it runs again, and is wanted in the moment it ends
    sup.wake("topic:mesh.peer", "system.meshd", Instant::now());
    assert_eq!(restarts(&sup), 1);
    sup.wake("topic:mesh.peer", "system.meshd", Instant::now());
    assert!(drive(&mut sup, |s| restarts(s) == 2));
    // … and then rests, because nobody wanted it again
    assert!(drive(&mut sup, rests));
    assert_eq!(restarts(&sup), 2);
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
    assert_eq!(sup.state_of("sees"), Some(ServiceState::Stopped));
    std::fs::write(&device, b"").unwrap();
    sup.tick(after(6));
    assert_eq!(sup.state_of("sees"), Some(ServiceState::Running));
    // the timer fires one interval after the start of the system
    assert_eq!(sup.state_of("ticks"), Some(ServiceState::Stopped));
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
