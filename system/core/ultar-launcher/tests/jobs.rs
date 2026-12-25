//! Computing jobs of the device mesh in their cells (`src/jobs.rs`).
//!
//! The cells here are real: namespaces, a user of their own and a group tree **of the
//! kernel** (a group of this test below the machine's own tree) – a job's cell is ended
//! by its group, which a tree of plain files cannot do. So these tests need root and a
//! Linux with the memory and process controllers; elsewhere each says so and passes
//! without having checked anything. Only the refusals at the end run everywhere.
//!
//! On a device with the Ultar kernel the test program is a copy built elsewhere: there
//! `ULTAR_TEST_HELPER=<the launcher, copied beside it>` names the helper (the built path does not
//! exist on the device, and without a helper no cell can be probed or built) and
//! `ULTAR_JOBS_TREE=/sys/fs/cgroup` the kernel's group tree.

mod common;

use common::{root, wait_until_ok, World};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{JobEnd, JobRun, JobRunReply, JobStop, ERROR_NOT_DECLARED};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_launcher::service::{self, Admins};
use ultar_launcher::{LaunchError, Launcher};
use ultar_service::{Lifecycle, StopCause};

const MESH: &str = "system.mesh";

/// A group tree of the kernel for one test. `ULTAR_JOBS_TREE=<root of the tree>` uses a tree that
/// exists (its `cells` group as it is) instead of building one: the Ultar kernel has one fixed
/// tree and lets nobody add a branch next to `cells`.
struct Tree(PathBuf, bool, Option<MutexGuard<'static, ()>>);

/// Whose turn it is on the machine's one tree (OFFEN-PLAN 6.5a): every test here is a launcher of its
/// own, each counts its places from 0, and a launcher that starts ends the cells a previous run left
/// under these places. Two of them on one tree take each other's `cells/job-0` away – `StartFailed`,
/// `Platform(Groups)`, 3 of 10 on the Beelink (05.12.2026). A device has one launcher; that **it**
/// runs two cells at once is what `two_jobs_run_at_once_each_in_a_cell_of_its_own` checks.
static ONE_TREE: Mutex<()> = Mutex::new(());

impl Tree {
    fn make(tag: &str) -> Option<Self> {
        let name = format!("ultar-jobs-{tag}-{}", std::process::id());
        if let Some(given) = std::env::var_os("ULTAR_JOBS_TREE") {
            let turn = ONE_TREE.lock().unwrap_or_else(PoisonError::into_inner);
            let tree = Tree(PathBuf::from(given), true, Some(turn));
            return tree.0.join("cells").is_dir().then_some(tree);
        }
        let tree = Tree(Path::new("/sys/fs/cgroup").join(name), false, None);
        std::fs::create_dir(&tree.0).ok()?;
        for controller in ["+memory", "+pids"] {
            std::fs::write(tree.0.join("cgroup.subtree_control"), controller).ok()?;
        }
        let cells = tree.0.join("cells");
        std::fs::create_dir(&cells).ok()?;
        // no swap below: a job over its memory limit is ended, not slowed down
        let _ = std::fs::write(cells.join("memory.swap.max"), "0");
        cells.join("pids.max").is_file().then_some(tree)
    }

    fn group(&self, place: u32) -> PathBuf {
        self.0.join(format!("cells/job-{place}"))
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        for place in 0..4 {
            let _ = std::fs::remove_dir(self.group(place));
        }
        if self.1 {
            // the next test may use the tree
            drop(self.2.take());
            return;
        }
        let _ = std::fs::remove_dir(self.0.join("cells"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

const PROGRAMS: [(&str, &str); 5] = [
    ("square", "#!/bin/sh\necho $(($1 * $1))\n"),
    (
        "look",
        "#!/bin/sh\necho \"uid=$(id -u) pid=$$\"\n\
         cat \"$1\" 2>/dev/null && echo read=yes || echo read=no\n\
         for dir in /app /data /usr /; do\n\
         touch $dir/x 2>/dev/null && echo \"$dir=open\" || echo \"$dir=closed\"\ndone\n\
         touch /tmp/x && echo /tmp=open\n\
         echo \"net=$(tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' ' | tr '\\n' ',')\"\n\
         echo \"root=$(ls / | tr '\\n' ' ')\"\n\
         echo \"sockets=$(ls /run 2>/dev/null | wc -l)\"\n",
    ),
    ("forever", "#!/bin/sh\necho started\nsleep 600\n"),
    (
        "hog",
        "#!/bin/sh\nx=$(head -c 300000000 /dev/zero | tr '\\0' x)\necho \"held ${#x}\"\n",
    ),
    ("leaver", "#!/bin/sh\n(sleep 600 &)\necho left\n"),
];

fn jobs_folder(world: &World) -> PathBuf {
    let folder = world.path("jobs");
    std::fs::create_dir_all(&folder).unwrap();
    let closed = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&folder, closed.clone()).unwrap();
    for (name, text) in PROGRAMS {
        std::fs::write(folder.join(name), text).unwrap();
        std::fs::set_permissions(folder.join(name), closed.clone()).unwrap();
    }
    folder
}

/// A launcher with real cells and a jobs table (`extra`: more of its keys).
fn real(tag: &str, extra: &str) -> Option<(World, Tree, Arc<Launcher>)> {
    let tree = root().then(|| Tree::make(tag)).flatten();
    let Some(tree) = tree else {
        eprintln!("{tag}: NOT CHECKED – needs root and a group tree of the kernel");
        return None;
    };
    let mut world = World::new(tag);
    let folder = jobs_folder(&world);
    let config = format!(
        "{}[jobs]\nprograms = \"{}\"\nuid_first = 50000\n{extra}",
        world.config_text(&[], Some(&tree.0)),
        folder.display()
    );
    let launcher = world.open(&config);
    Some((world, tree, launcher))
}

fn job(job: u64, program: &str, args: &[&str]) -> JobRun {
    JobRun {
        job,
        program: program.to_owned(),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
    }
}

fn run(launcher: &Arc<Launcher>, program: &str, args: &[&str]) -> JobRunReply {
    launcher.job_run(MESH, &job(1, program, args)).unwrap()
}

#[test]
fn a_job_runs_in_its_cell_and_its_result_comes_back() {
    let Some((_world, tree, launcher)) = real("jobs-result", "") else {
        return;
    };
    let reply = run(&launcher, "square", &["12"]);
    assert_eq!(reply.end, JobEnd::Exited);
    assert_eq!((reply.code, reply.output.as_str()), (Some(0), "144\n"));
    // the cell is gone when the answer is there, and the place is free again
    assert!(!tree.group(0).exists());
    assert_eq!(run(&launcher, "square", &["3"]).output, "9\n");
}

#[test]
fn a_job_reaches_nothing_outside_its_cell() {
    let Some((world, _tree, launcher)) = real("jobs-closed", "") else {
        return;
    };
    let secret = world.path("secret");
    std::fs::write(&secret, "the person's file\n").unwrap();
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o644)).unwrap();
    let reply = run(&launcher, "look", &[secret.to_str().unwrap()]);
    let out = reply.output;
    assert_eq!(reply.code, Some(0), "{out}");
    // a user of its own, the second process of its own process space
    assert!(out.contains("uid=50000 pid=2\n"), "{out}");
    // a file of the host that every user may read is not there
    assert!(
        out.contains("read=no\n") && !out.contains("the person"),
        "{out}"
    );
    // nothing to write but the private /tmp
    for closed in ["/app=closed", "/data=closed", "/usr=closed", "/=closed"] {
        assert!(out.contains(closed), "{closed}: {out}");
    }
    assert!(out.contains("/tmp=open\n"), "{out}");
    assert!(!secret.with_file_name("jobs").join("x").exists());
    // no file areas, no socket directory of the system
    let top = out.lines().find(|l| l.starts_with("root=")).unwrap();
    for absent in ["areas", "run", "home", "publish", "etc"] {
        assert!(
            !top.split(' ').any(|name| name == absent),
            "{absent}: {top}"
        );
    }
    assert!(out.contains("sockets=0\n"), "{out}");
    // its own loopback and no other network device (last: what is above is checked before it)
    assert!(out.contains("net=lo,\n"), "{out}");
}

#[test]
fn the_time_limit_ends_a_job_with_its_cell() {
    let Some((_world, tree, launcher)) = real("jobs-time", "seconds = 1\n") else {
        return;
    };
    let begun = Instant::now();
    let reply = run(&launcher, "forever", &[]);
    assert_eq!((reply.end, reply.code), (JobEnd::TimedOut, None));
    assert_eq!(reply.output, "started\n");
    assert!(begun.elapsed() < Duration::from_secs(15));
    assert!(!tree.group(0).exists());
}

#[test]
fn the_memory_limit_ends_a_job() {
    let Some((_world, tree, launcher)) = real("jobs-memory", "memory_mb = 32\n") else {
        return;
    };
    let reply = run(&launcher, "hog", &[]);
    assert_eq!(
        (reply.end, reply.code),
        (JobEnd::Killed, None),
        "{}",
        reply.output
    );
    assert!(!reply.output.contains("held"));
    assert!(!tree.group(0).exists());
}

#[test]
fn what_a_job_leaves_running_ends_with_its_cell() {
    let Some((_world, tree, launcher)) = real("jobs-leaver", "") else {
        return;
    };
    let reply = run(&launcher, "leaver", &[]);
    assert_eq!(
        (reply.end, reply.output.as_str()),
        (JobEnd::Exited, "left\n")
    );
    // an emptied group only can be removed: nothing of the job is left
    assert!(!tree.group(0).exists());
}

#[test]
fn a_job_is_stopped_for_its_caller_only_and_by_the_shutdown() {
    let Some((_world, tree, launcher)) = real("jobs-stop", "") else {
        return;
    };
    let running = |n: u64| {
        let launcher = Arc::clone(&launcher);
        std::thread::spawn(move || launcher.job_run(MESH, &job(n, "forever", &[])))
    };
    let first = running(7);
    // another caller's number and an unknown number end nothing
    assert!(!launcher.job_stop("system.shell", 7));
    assert!(!launcher.job_stop(MESH, 8));
    assert!(wait_until_ok(|| launcher.job_stop(MESH, 7)));
    assert_eq!(first.join().unwrap().unwrap().end, JobEnd::Stopped);
    assert!(wait_until_ok(|| !tree.group(0).exists()));
    let second = running(9);
    assert!(wait_until_ok(|| tree
        .group(0)
        .join("cgroup.procs")
        .exists()));
    launcher.shutdown();
    assert_eq!(second.join().unwrap().unwrap().end, JobEnd::Stopped);
    let refused = launcher.job_run(MESH, &job(10, "square", &["2"]));
    assert_eq!(refused, Err(LaunchError::ShuttingDown));
}

#[test]
fn places_are_bounded_and_a_number_is_one_job() {
    let Some((_world, _tree, launcher)) = real("jobs-places", "max_running = 2\n") else {
        return;
    };
    let first = launcher
        .job_reserve(MESH, &job(1, "square", &["2"]))
        .unwrap();
    let again = launcher.job_reserve(MESH, &job(1, "square", &["2"]));
    assert_eq!(again.err(), Some(LaunchError::Invalid));
    let second = launcher
        .job_reserve(MESH, &job(2, "square", &["2"]))
        .unwrap();
    let third = launcher.job_reserve(MESH, &job(3, "square", &["2"]));
    assert_eq!(third.err(), Some(LaunchError::Limit));
    drop(first);
    assert_eq!(second.run().unwrap().output, "4\n");
    assert_eq!(run(&launcher, "square", &["5"]).output, "25\n");
}

#[test]
fn two_jobs_run_at_once_each_in_a_cell_of_its_own() {
    let Some((_world, tree, launcher)) = real("jobs-two", "max_running = 2\n") else {
        return;
    };
    let long = {
        let launcher = Arc::clone(&launcher);
        std::thread::spawn(move || launcher.job_run(MESH, &job(1, "forever", &[])))
    };
    let members = |place: u32| {
        let text = std::fs::read_to_string(tree.group(place).join("cgroup.procs"));
        text.unwrap_or_default().lines().count()
    };
    assert!(wait_until_ok(|| members(0) > 0), "the first job runs");
    // the second runs and ends beside it, as the user of the second place
    let beside = launcher.job_run(MESH, &job(2, "look", &["/none"])).unwrap();
    assert_eq!((beside.end, beside.code), (JobEnd::Exited, Some(0)));
    assert!(beside.output.contains("uid=50001 "), "{}", beside.output);
    assert!(members(0) > 0, "the first one was left alone");
    assert!(!tree.group(1).exists());
    assert!(launcher.job_stop(MESH, 1));
    assert_eq!(long.join().unwrap().unwrap().end, JobEnd::Stopped);
}

#[test]
fn what_is_not_a_program_of_the_folder_is_refused() {
    let Some((world, _tree, launcher)) = real("jobs-folder", "") else {
        return;
    };
    let folder = world.path("jobs");
    std::fs::write(folder.join("open"), "#!/bin/sh\necho no\n").unwrap();
    std::fs::set_permissions(folder.join("open"), std::fs::Permissions::from_mode(0o777)).unwrap();
    // The Ultar kernel lets the host make a link only in a tmpfs: where the folder lies
    // elsewhere there is no link to refuse (`sh` is then refused as missing).
    let linked = std::os::unix::fs::symlink("/bin/sh", folder.join("sh"));
    if ultar_sys::ultar_rights().is_ok() && linked.is_err() {
        eprintln!("jobs-folder: link NOT CHECKED – {linked:?}");
    } else {
        linked.unwrap();
    }
    for name in ["open", "sh", "missing"] {
        let refused = launcher.job_run(MESH, &job(1, name, &[]));
        assert_eq!(refused, Err(LaunchError::NotDeclared), "{name}");
    }
    for name in ["../jobs/square", "/bin/sh", "", ".square"] {
        let refused = launcher.job_run(MESH, &job(1, name, &[]));
        assert_eq!(refused, Err(LaunchError::Invalid), "{name}");
    }
    let long = "x".repeat(5000);
    let refused = launcher.job_run(MESH, &job(1, "square", &[&long]));
    assert_eq!(refused, Err(LaunchError::Invalid));
}

/// Runs everywhere: where no cell can be built, the job is refused – with every missing
/// feature accepted for apps, and with no word about jobs in the configuration.
#[test]
fn without_a_cell_a_job_is_refused_and_never_run_bare() {
    let mut world = World::new("jobs-bare");
    let folder = jobs_folder(&world);
    let marker = world.path("ran");
    let bare = format!("#!/bin/sh\ntouch {}\n", marker.display());
    std::fs::write(folder.join("square"), bare).unwrap();
    // no group tree; the operator accepted everything missing – for apps
    let accepted = world.config_text(&["ids", "cell", "groups", "net"], None);
    let config = format!(
        "{accepted}[jobs]\nprograms = \"{}\"\nuid_first = 50000\n",
        folder.display()
    );
    let launcher = world.open(&config);
    let refused = launcher.job_run(MESH, &job(1, "square", &["2"]));
    assert!(
        matches!(refused, Err(LaunchError::Platform(_))),
        "{refused:?}"
    );
    assert!(!marker.exists());
    world.close();
    // no [jobs] table: no job
    let launcher = world.open(&accepted);
    let refused = launcher.job_run(MESH, &job(1, "square", &["2"]));
    assert_eq!(refused, Err(LaunchError::NotDeclared));
    assert!(!marker.exists());
}

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.mesh"
call = ["launcher.job_run", "launcher.job_stop", "launcher.jobs"]

[[rule]]
identity = "system.shell"
call = ["launcher.job_run", "launcher.job_stop"]
"#;

/// Calls until the launcher has joined the bus.
fn call_run(client: &Client, run: &JobRun) -> Result<JobRunReply, BusError> {
    let deadline = Instant::now() + common::WAIT;
    loop {
        match client.call(run, common::WAIT) {
            Err(BusError::Remote(ErrorCode::UnknownService)) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

#[test]
fn over_the_bus_only_the_mesh_runs_and_stops_jobs() {
    let Some((world, tree, launcher)) = real("jobs-bus", "") else {
        return;
    };
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&world.path("bus-launcher.sock"), fixed("system.launcher"))
        .listen(&world.path("mesh.sock"), fixed("system.mesh"))
        .listen(&world.path("shell.sock"), fixed("system.shell"))
        .start()
        .unwrap();
    std::fs::write(world.path("policy.toml"), POLICY).unwrap();
    let admins = Arc::new(Mutex::new(Admins::load(Some(&world.path("policy.toml")))));
    let life = Lifecycle::new();
    let serving = {
        let (launcher, life) = (Arc::clone(&launcher), life.clone());
        let socket = world.path("bus-launcher.sock");
        std::thread::spawn(move || service::serve(socket, launcher, admins, life))
    };
    let connect =
        |socket: &str| Client::connect(&world.path(socket), ClientOptions::named("test")).unwrap();
    let (mesh, shell) = (connect("mesh.sock"), connect("shell.sock"));
    let reply = call_run(&mesh, &job(1, "square", &["7"])).unwrap();
    assert_eq!((reply.end, reply.code), (JobEnd::Exited, Some(0)));
    assert_eq!(reply.output, "49\n");
    // the calls alone, without launcher.jobs, run and stop nothing
    let denied = call_run(&shell, &job(1, "square", &["7"]));
    assert!(
        matches!(denied, Err(BusError::Remote(ErrorCode::PermissionDenied))),
        "{denied:?}"
    );
    // a refusal is an error for the caller: the job did not run
    let unknown = mesh.call(&job(2, "missing", &[]), common::WAIT);
    let not_declared = ErrorCode::Service(ERROR_NOT_DECLARED);
    assert!(
        matches!(unknown, Err(BusError::Remote(code)) if code == not_declared),
        "{unknown:?}"
    );
    // a job that runs is ended by the caller that asked for it, and by nobody else
    let waiting = {
        let mesh = mesh.clone();
        std::thread::spawn(move || mesh.call(&job(3, "forever", &[]), common::WAIT))
    };
    assert!(wait_until_ok(|| tree
        .group(0)
        .join("cgroup.procs")
        .exists()));
    let stop = JobStop { job: 3 };
    assert!(shell.call(&stop, common::WAIT).is_err());
    assert!(wait_until_ok(|| mesh
        .call(&stop, common::WAIT)
        .is_ok_and(|r| r.stopped)));
    assert_eq!(waiting.join().unwrap().unwrap().end, JobEnd::Stopped);
    assert!(wait_until_ok(|| !tree.group(0).exists()));
    life.request_stop(StopCause::Request);
    drop(broker);
    serving.join().unwrap();
}
