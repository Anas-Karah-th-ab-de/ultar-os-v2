//! The supervisor with real processes, started by a stand-in launcher (a
//! shell script that skips the launcher options): order, readiness,
//! restarts, requests, shutdown. Confinement itself is tested with the
//! real launcher in `tests/`.

use super::control::SWITCH_PAUSE;
use super::*;
use crate::groups::GroupTree;
use nix::sys::wait::{waitpid, WaitPidFlag, WaitStatus};
use std::path::PathBuf;
use ultar_bus::messages::init::{Action, Exit};

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-init-sup-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A launcher that only executes the program after `--`.
///
/// Written by a child process, not by the test: the tests run in parallel, and a write handle
/// held here would be inherited by a child another test forks in that moment; until that child
/// execs, `exec` of the script fails with "text file busy" (the service then counts a failed
/// start: `Backoff`, or a restart without an exit).
fn fake_launcher(dir: &std::path::Path) -> PathBuf {
    let path = dir.join("launcher");
    let script = "#!/bin/sh\nwhile [ \"$1\" != \"--\" ]; do shift; done\nshift\nexec \"$@\"\n";
    let written = std::process::Command::new("/bin/sh")
        .args([
            "-c",
            "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"",
            "sh",
            script,
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(written.success());
    path
}

fn spec(name: &str, body: &str) -> ServiceSpec {
    ServiceSpec::parse(body, name).unwrap()
}

/// A service that sleeps until it is called, and does not stay when nobody needs it.
const SLEEPS: &str = "restart = \"on-failure\"\nwake = [\"call:x\"]\nidle_stop = 60";

fn supervisor(dir: &std::path::Path, specs: Vec<ServiceSpec>) -> Supervisor {
    let env = Environment {
        launcher: fake_launcher(dir),
        groups: GroupTree::none(),
        kernel_rights: false,
        root: false,
        stop_timeout: Duration::from_millis(500),
        edition: "server".into(),
        profile: "system".into(),
        net_allowed: None,
        all_rights_allowed: Vec::new(),
    };
    // init's own lines go to the test output: a failing test then shows why a start was
    // refused (`refused <name> reason=… detail=…`)
    Supervisor::new(
        specs,
        env,
        Forwarder::new(None),
        Box::new(|line| eprintln!("init: {line}")),
    )
}

/// Reaps only this supervisor's children (tests run in parallel).
fn reap_own(sup: &mut Supervisor) {
    for status in sup.status() {
        if status.pid == 0 {
            continue;
        }
        let pid = nix::unistd::Pid::from_raw(status.pid as i32);
        let exit = match waitpid(pid, Some(WaitPidFlag::WNOHANG)) {
            Ok(WaitStatus::Exited(_, code)) => Exit::Code(code),
            Ok(WaitStatus::Signaled(_, signal, _)) => Exit::Signal(signal as i32),
            _ => continue,
        };
        sup.on_exit(status.pid, exit, Instant::now());
    }
}

/// Runs the loop until `done` holds (or 10 s passed).
fn drive(sup: &mut Supervisor, mut done: impl FnMut(&Supervisor) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        sup.tick(Instant::now());
        if done(sup) {
            return true;
        }
        let watches: Vec<Watch> = sup.watched().into_iter().map(|(watch, _)| watch).collect();
        {
            let fds: Vec<_> = sup.watched().into_iter().map(|(_, fd)| fd).collect();
            let ready =
                ultar_sys::poll_readable(&fds, Some(Duration::from_millis(20))).unwrap_or_default();
            drop(fds);
            for (watch, readable) in watches.iter().zip(ready) {
                if readable {
                    sup.on_readable(watch, Instant::now());
                }
            }
        }
        reap_own(sup);
    }
    false
}

const READY: &str = "exec = \"/bin/sh\"\nnotify = true\n\
args = [\"-c\", \"sleep 0.2; echo READY $$ > /proc/self/fd/$ULTAR_READY_FD; exec sleep 30\"]\n";

#[test]
fn a_dependant_starts_only_after_its_dependency_reported_ready() {
    let dir = temp("order");
    let late = "exec = \"/bin/sleep\"\nargs = [\"30\"]\nafter = [\"first\"]";
    let mut sup = supervisor(&dir, vec![spec("first", READY), spec("second", late)]);
    sup.tick(Instant::now());
    assert_eq!(sup.state_of("first"), Some(ServiceState::Starting));
    assert_eq!(sup.state_of("second"), Some(ServiceState::Waiting));
    assert!(drive(&mut sup, |s| s.state_of("second")
        == Some(ServiceState::Running)));
    assert_eq!(sup.state_of("first"), Some(ServiceState::Running));
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
    assert!(sup
        .status()
        .iter()
        .all(|s| s.state == ServiceState::Stopped));
}

#[test]
fn a_service_that_never_reports_ready_is_ended_and_retried() {
    let dir = temp("timeout");
    let silent = "exec = \"/bin/sleep\"\nargs = [\"30\"]\nnotify = true\nstart_timeout_ms = 200";
    let mut sup = supervisor(&dir, vec![spec("silent", silent)]);
    assert!(drive(&mut sup, |s| s.status()[0].restarts >= 1));
    assert_eq!(sup.status()[0].last_exit, Some(Exit::Signal(9)));
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

#[test]
fn a_crashing_service_backs_off_and_is_given_up_after_the_limit() {
    let dir = temp("crash");
    let crash = "exec = \"/bin/sh\"\nargs = [\"-c\", \"exit 3\"]";
    let mut sup = supervisor(&dir, vec![spec("crash", crash)]);
    // The back-off grows to seconds; the limit is reached after a while.
    let mut seen_backoff = false;
    let failed = drive(&mut sup, |s| {
        seen_backoff |= s.state_of("crash") == Some(ServiceState::Backoff);
        s.state_of("crash") == Some(ServiceState::Failed)
    });
    if !failed {
        // Under load the 10 s may not suffice for all back-offs; the
        // growth itself is tested in `unit.rs`.
        assert!(sup.status()[0].restarts >= 3);
    }
    assert!(seen_backoff);
    assert_eq!(sup.status()[0].last_exit, Some(Exit::Code(3)));
}

#[test]
fn requests_stop_start_and_restart_and_refuse_what_makes_no_sense() {
    let dir = temp("control");
    let body = "exec = \"/bin/sleep\"\nargs = [\"30\"]";
    let mut sup = supervisor(&dir, vec![spec("svc", body)]);
    assert!(drive(&mut sup, |s| s.state_of("svc")
        == Some(ServiceState::Running)));
    let now = Instant::now();
    assert_eq!(
        sup.control(Action::Start, "svc", now),
        Err(ControlError::Already)
    );
    assert_eq!(
        sup.control(Action::Stop, "nope", now),
        Err(ControlError::Unknown)
    );
    assert_eq!(
        sup.control(Action::Stop, "svc", now),
        Ok(ServiceState::Stopping)
    );
    assert!(drive(&mut sup, |s| s.state_of("svc")
        == Some(ServiceState::Stopped)));
    assert_eq!(
        sup.control(Action::Stop, "svc", Instant::now()),
        Err(ControlError::Already)
    );
    sup.control(Action::Start, "svc", Instant::now()).unwrap();
    assert!(drive(&mut sup, |s| s.state_of("svc")
        == Some(ServiceState::Running)));
    let first = sup.status()[0].pid;
    sup.control(Action::Restart, "svc", Instant::now()).unwrap();
    assert!(drive(&mut sup, |s| {
        s.state_of("svc") == Some(ServiceState::Running) && s.status()[0].pid != first
    }));
    assert!(sup.status_text().lines().nth(1).unwrap().starts_with("svc"));
    sup.begin_shutdown(Instant::now());
    assert_eq!(
        sup.control(Action::Start, "svc", Instant::now()),
        Err(ControlError::ShuttingDown)
    );
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

#[test]
fn a_service_that_ignores_the_stop_signal_gets_the_hard_end_after_its_deadline() {
    let dir = temp("stubborn");
    let body = "exec = \"/bin/sh\"\nstop_timeout_ms = 300\n\
                args = [\"-c\", \"trap '' TERM; while :; do sleep 1; done\"]";
    let mut sup = supervisor(&dir, vec![spec("stubborn", body)]);
    assert!(drive(&mut sup, |s| s.state_of("stubborn")
        == Some(ServiceState::Running)));
    // Time for the shell to set its trap.
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    sup.begin_shutdown(started);
    assert!(drive(&mut sup, Supervisor::shutdown_done));
    assert!(started.elapsed() >= Duration::from_millis(300));
    assert_eq!(sup.status()[0].last_exit, Some(Exit::Signal(9)));
}

#[test]
fn output_lines_are_collected_under_the_service_name() {
    let dir = temp("output");
    let body =
        "exec = \"/bin/sh\"\nrestart = \"never\"\nargs = [\"-c\", \"echo out; echo err >&2\"]";
    let mut sup = supervisor(&dir, vec![spec("talk", body)]);
    assert!(drive(&mut sup, |s| s.state_of("talk") == Some(ServiceState::Done)));
    // init's own lines and the two of the service wait for the log service.
    assert!(sup.forwarder.waiting() >= 2);
}

#[test]
fn a_dependency_cycle_is_refused_and_the_rest_runs() {
    let dir = temp("cycle");
    let mut sup = supervisor(
        &dir,
        vec![
            spec(
                "a",
                "exec = \"/bin/sleep\"\nargs = [\"30\"]\nafter = [\"b\"]",
            ),
            spec(
                "b",
                "exec = \"/bin/sleep\"\nargs = [\"30\"]\nafter = [\"a\"]",
            ),
            spec("c", "exec = \"/bin/sleep\"\nargs = [\"30\"]"),
        ],
    );
    assert!(drive(&mut sup, |s| s.state_of("c") == Some(ServiceState::Running)));
    assert_eq!(sup.state_of("a"), Some(ServiceState::Failed));
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

#[test]
fn a_service_is_switched_only_by_the_one_its_file_names() {
    let dir = temp("switch");
    let sleep = "exec = \"/bin/sleep\"\nargs = [\"30\"]";
    // its own user: here the one the test runs as (no right to become another)
    let me = ultar_sys::euid();
    let model = format!("{sleep}\nuser = {me}\nmanual = true\nswitch = \"system.llmbus\"");
    let mut sup = supervisor(&dir, vec![spec("model", &model), spec("core", sleep)]);
    assert!(drive(&mut sup, |s| s.state_of("core")
        == Some(ServiceState::Running)));
    assert_ne!(sup.state_of("model"), Some(ServiceState::Running));
    let (keeper, t0) = ("system.llmbus", Instant::now());
    // any other service, and any other caller - an administrator included - gets "unknown"
    assert_eq!(
        sup.switch("core", false, keeper, t0),
        Err(ControlError::Unknown)
    );
    assert_eq!(
        sup.switch("nope", true, keeper, t0),
        Err(ControlError::Unknown)
    );
    for other in ["system.admin", "app.settings", "system.llm", ""] {
        assert_eq!(
            sup.switch("model", true, other, t0),
            Err(ControlError::Unknown)
        );
    }
    assert_eq!(sup.state_of("core"), Some(ServiceState::Running));
    assert_ne!(sup.state_of("model"), Some(ServiceState::Running));

    sup.switch("model", true, keeper, t0).unwrap();
    assert!(drive(&mut sup, |s| s.state_of("model")
        == Some(ServiceState::Running)));
    // on twice is done; off right after on must wait
    assert_eq!(
        sup.switch("model", true, keeper, t0),
        Ok(ServiceState::Running)
    );
    assert_eq!(
        sup.switch("model", false, keeper, t0),
        Err(ControlError::TooSoon)
    );
    let later = t0 + SWITCH_PAUSE;
    sup.switch("model", false, keeper, later).unwrap();
    assert!(drive(&mut sup, |s| s.state_of("model")
        == Some(ServiceState::Stopped)));
    assert_eq!(
        sup.switch("model", false, keeper, later),
        Ok(ServiceState::Stopped)
    );
    sup.begin_shutdown(Instant::now());
    assert_eq!(
        sup.switch("model", true, keeper, later + SWITCH_PAUSE),
        Err(ControlError::ShuttingDown)
    );
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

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

#[test]
fn a_one_time_step_says_so_on_its_exit_line() {
    let dir = temp("oneshot");
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let mut sup = supervisor(
        &dir,
        vec![
            spec(
                "named",
                "exec = \"/bin/true\"\noneshot = true\ndescription = \"a step\"",
            ),
            spec("plain", "exec = \"/bin/true\"\noneshot = true"),
            spec(
                "broken",
                "exec = \"/bin/sh\"\nargs = [\"-c\", \"exit 3\"]\noneshot = true",
            ),
            spec("daemon", "exec = \"/bin/sh\"\nargs = [\"-c\", \"exit 0\"]"),
            spec("sleeper", &format!("exec = \"/bin/true\"\n{SLEEPS}")),
            spec("faulty", &format!("exec = \"/bin/false\"\n{SLEEPS}")),
            spec("ended", &format!("exec = \"/bin/sleep\"\nargs = [\"30\"]\n{SLEEPS}")),
        ],
    );
    let seen = std::rc::Rc::clone(&lines);
    sup.journal = Box::new(move |line| seen.borrow_mut().push(line.to_owned()));
    assert!(drive(&mut sup, |_| {
        let l = lines.borrow();
        ["named", "plain", "broken", "daemon", "sleeper", "faulty"]
            .iter()
            .all(|n| l.iter().any(|x| x.starts_with(&format!("exit {n} "))))
    }));
    let exit_of = |name: &str| {
        let prefix = format!("exit {name} ");
        lines
            .borrow()
            .iter()
            .find(|x| x.starts_with(&prefix))
            .cloned()
            .unwrap_or_default()
    };
    assert!(
        exit_of("named").ends_with(" one-time step done: a step"),
        "{}",
        exit_of("named")
    );
    assert!(
        exit_of("plain").ends_with(" one-time step done"),
        "{}",
        exit_of("plain")
    );
    // a failing step is marked too: the boot checks accept only code=0 with the mark
    assert!(
        exit_of("broken").contains(" code=3 "),
        "{}",
        exit_of("broken")
    );
    assert!(
        !exit_of("daemon").contains("one-time"),
        "{}",
        exit_of("daemon")
    );
    // a service that ends because nobody needs it is at rest; a failure of it is one, and so
    // is not what the service manager itself ended
    assert!(exit_of("sleeper").ends_with(" at rest"), "{}", exit_of("sleeper"));
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
    for name in ["daemon", "faulty", "ended"] {
        assert!(!exit_of(name).contains("rest"), "{}", exit_of(name));
    }
}

#[test]
fn a_failed_step_says_why_and_is_tried_again_when_asked_to() {
    let dir = temp("step-again");
    let mark = dir.join("mark").display().to_string();
    let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    // fails the first time, then goes through
    let args = format!(
        "args = [\"-c\", \"[ -e {mark} ] || {{ : > {mark}; echo no-luck >&2; exit 1; }}\"]"
    );
    let mut sup = supervisor(
        &dir,
        vec![spec(
            "step",
            &format!("exec = \"/bin/sh\"\n{args}\noneshot = true\nrestart = \"on-failure\""),
        )],
    );
    let seen = std::rc::Rc::clone(&lines);
    sup.journal = Box::new(move |line| seen.borrow_mut().push(line.to_owned()));
    let exits = |code: &str| {
        let l = lines.borrow();
        l.iter()
            .filter(|x| x.starts_with("exit step ") && x.contains(code))
            .count()
    };
    assert!(drive(&mut sup, |_| exits(" code=0 ") == 1), "{lines:?}");
    assert_eq!(exits(" code=1 "), 1);
    assert!(lines.borrow().iter().any(|x| x == "output step: no-luck"));
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

#[test]
fn the_ready_deadline_counts_from_the_real_start_not_from_the_tick() {
    // a tick that began long ago (it started a batch of slow starts before this one)
    let dir = temp("late-tick");
    let body = format!("{READY}start_timeout_ms = 1000\n");
    let mut sup = supervisor(&dir, vec![spec("late", &body)]);
    let tick_began = Instant::now()
        .checked_sub(Duration::from_secs(5))
        .expect("an instant five seconds ago");
    sup.tick(tick_began);
    assert!(drive(&mut sup, |s| s.state_of("late")
        == Some(ServiceState::Running)));
    assert_eq!(sup.status()[0].restarts, 0);
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

#[test]
fn a_ready_report_waiting_unread_is_read_before_the_deadline_judges() {
    let dir = temp("unread");
    let body = format!("{READY}start_timeout_ms = 600\n");
    let mut sup = supervisor(&dir, vec![spec("busy", &body)]);
    sup.tick(Instant::now());
    // init busy elsewhere: the report (after 0.2 s) stays in the pipe past the deadline
    std::thread::sleep(Duration::from_millis(900));
    sup.tick(Instant::now());
    assert_eq!(sup.state_of("busy"), Some(ServiceState::Running));
    sup.begin_shutdown(Instant::now());
    assert!(drive(&mut sup, Supervisor::shutdown_done));
}

/// The task service (`init.tasks`) may act on a service of its own user, never on a protected
/// one or one that runs as root.
#[test]
fn the_task_service_may_not_touch_protected_or_root_services() {
    let dir = temp("tasks");
    let specs = vec![
        spec(
            "printd",
            "exec = \"/bin/true\"\nuser = 854\nmanual = true\n",
        ),
        spec("logd", "exec = \"/bin/true\"\nuser = 802\nmanual = true\n"),
        spec("rooted", "exec = \"/bin/true\"\nmanual = true\n"),
    ];
    let sup = supervisor(&dir, specs);
    assert!(crate::control::tasks_may_control(&sup, "printd"));
    assert!(!crate::control::tasks_may_control(&sup, "logd"));
    assert!(!crate::control::tasks_may_control(&sup, "rooted"));
    assert!(!crate::control::tasks_may_control(&sup, "bus"));
    // unknown: left to `control`, which says so
    assert!(crate::control::tasks_may_control(&sup, "nothing"));
}
