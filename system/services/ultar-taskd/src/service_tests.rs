use super::*;
use ultar_bus::messages::init::ServiceState;
use ultar_bus::messages::launcher::{InstanceState, InstanceStatus};

fn status(name: &str, pid: u32, uid: u32) -> ServiceStatus {
    ServiceStatus {
        name: name.into(),
        state: ServiceState::Running,
        pid,
        uid,
        restarts: 0,
        last_exit: None,
    }
}

fn app(id: &str, uid: u32, role: Role, pid: u32) -> AppStatus {
    AppStatus {
        app: id.into(),
        uid,
        profile: "app.system".into(),
        version: "1".into(),
        instances: vec![InstanceStatus {
            role,
            state: InstanceState::Running,
            pid,
            restarts: 0,
            last_exit: None,
        }],
        size_bytes: None,
    }
}

#[test]
fn the_service_list_marks_protected_and_root_services() {
    let mut starts = BTreeMap::new();
    starts.insert("calendard".to_owned(), Start::OnDemand);
    starts.insert("bus".to_owned(), Start::Boot);
    let list = service_list(
        &[
            status("bus", 3, 801),
            status("calendard", 9, 822),
            status("netztreiber", 4, 0),
        ],
        &starts,
        &[
            app("files", 20001, Role::Ui, 30),
            app("mail", 20002, Role::Service, 31),
        ],
    );
    let by = |n: &str| list.services.iter().find(|s| s.name == n).unwrap().clone();
    assert!(by("bus").protected && by("netztreiber").protected);
    assert!(!by("calendard").protected);
    assert_eq!(by("calendard").start, Start::OnDemand);
    assert_eq!(by("netztreiber").start, Start::Unknown);
    assert_eq!(by("bus").state, "running");
    // only apps with a background program are listed with it
    assert_eq!(list.app_services.len(), 1);
    assert_eq!(list.app_services[0].app, "mail");
}

#[test]
fn a_snapshot_of_this_machine_names_owners_and_measures_shares() {
    if !std::path::Path::new("/proc/self/status").exists() {
        return;
    }
    let tree = Tree::new("/proc");
    let last = Mutex::new(None);
    let me = std::process::id();
    // this test process stands for an app's window
    let k = known(&[app("tests", 1, Role::Ui, me)], &[status("init", 1, 0)]);
    let first = snapshot(&tree, &last, &k);
    assert_eq!(first.cpu_permille, None);
    // some work between the readings
    let mut x = 0u64;
    for i in 0..3_000_000u64 {
        x = x.wrapping_add(i * i);
    }
    assert!(x > 0);
    std::thread::sleep(Duration::from_millis(20));
    let second = snapshot(&tree, &last, &k);
    assert!(second.cpu_permille.is_some());
    let own = second.processes.iter().find(|p| p.pid == me).unwrap();
    assert_eq!(own.owner, Owner::App("tests".into()));
    assert!(own.main && own.memory_bytes > 0);
    // the busiest first
    let shares: Vec<u32> = second.processes.iter().map(|p| p.cpu_permille).collect();
    assert!(shares.windows(2).all(|w| w[0] >= w[1]));
}

#[test]
fn control_answers_mean_what_init_says() {
    let svc = |code| Err(BusError::Remote(ErrorCode::Service(code)));
    assert_eq!(control_outcome(svc(ERROR_ALREADY)), Outcome::Done);
    assert_eq!(control_outcome(svc(ERROR_PROTECTED)), Outcome::Protected);
    assert_eq!(control_outcome(svc(ERROR_UNKNOWN_SERVICE)), Outcome::Gone);
    assert_eq!(control_outcome(Err(BusError::Timeout)), Outcome::Failed);
    let ok = Ok(init::ControlReply {
        state: ServiceState::Stopping,
    });
    assert_eq!(control_outcome(ok), Outcome::Done);
}

#[test]
fn only_a_fresh_grant_for_this_action_counts() {
    let subject = ServiceAction::Stop.subject("printd");
    let now = 1_000_000_u64;
    let grant = |digest, issued_ms| Grant {
        digest,
        nonce: [7; 16],
        issued_ms,
    };
    assert!(grant_fits(
        &grant(subject.digest(), now - 1_000),
        &subject,
        now
    ));
    // for another service, too old, or from the future: no
    let other = ServiceAction::Stop.subject("netd");
    assert!(!grant_fits(&grant(other.digest(), now), &subject, now));
    let old = now - sysdialog::GRANT_LIFETIME_MS - 1;
    assert!(!grant_fits(&grant(subject.digest(), old), &subject, now));
    assert!(!grant_fits(
        &grant(subject.digest(), now + 1),
        &subject,
        now
    ));
}

#[test]
fn two_snapshots_at_once_measure_against_the_same_reading() {
    let dir = std::env::temp_dir().join(format!("taskd-twice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("stat"), "cpu  10 0 10 80 0 0 0 0 0 0\n").unwrap();
    let tree = Tree::new(&dir);
    let last = Mutex::new(None);
    let _ = snapshot(&tree, &last, &Known::default());
    let first = last.lock().unwrap().as_ref().map(|(at, _)| *at);
    let _ = snapshot(&tree, &last, &Known::default());
    let second = last.lock().unwrap().as_ref().map(|(at, _)| *at);
    assert_eq!(first, second, "the base reading is kept");
    let _ = std::fs::remove_dir_all(&dir);
}
