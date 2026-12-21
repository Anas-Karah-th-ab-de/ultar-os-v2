use super::rules::MAX_CELLS;
use super::*;
use crate::config::ConfigError;
use crate::platform::{PROBE_BASE, PROBE_CELL, PROBE_NET};
use crate::store::UidRange;
use std::os::unix::fs::PermissionsExt;

const APPS: UidRange = UidRange {
    first: 20000,
    last: 49999,
};

fn check(text: &str) -> Result<Option<Rules>, ConfigError> {
    let raw: RawJobs = toml::from_str(text).unwrap();
    Rules::check(Some(raw), APPS)
}

#[test]
fn the_table_is_checked_and_its_users_lie_outside_the_apps_range() {
    assert_eq!(Rules::check(None, APPS), Ok(None));
    let rules = check("programs = \"/data/ultar/jobs\"\nuid_first = 50000\n")
        .unwrap()
        .unwrap();
    assert_eq!(rules.cells(), 2);
    assert_eq!((rules.uids.first, rules.uids.last), (50000, 50001));
    assert_eq!(rules.time, Duration::from_secs(60));
    assert_eq!((rules.memory_bytes, rules.pids), (256 << 20, 32));
    let with = |line: &str| check(&format!("programs = \"/j\"\nuid_first = 50000\n{line}\n"));
    for (line, key) in [
        ("max_running = 0", "jobs.max_running"),
        ("max_running = 17", "jobs.max_running"),
        ("memory_mb = 1", "jobs.memory_mb"),
        ("pids = 1", "jobs.pids"),
        ("tmp_mb = 0", "jobs.tmp_mb"),
        ("seconds = 0", "jobs.seconds"),
        ("seconds = 601", "jobs.seconds"),
    ] {
        assert_eq!(with(line), Err(ConfigError::Bound(key)), "{line}");
    }
    assert_eq!(
        check("programs = \"jobs\"\nuid_first = 50000\n"),
        Err(ConfigError::Path("jobs.programs"))
    );
    // root, the unknown id, an app's id – also for the last place only
    for first in [0, 65533, 20000, 49999, 19999] {
        let text = format!("programs = \"/j\"\nuid_first = {first}\n");
        assert_eq!(check(&text), Err(ConfigError::Range), "{first}");
    }
    assert!(check("programs = \"/j\"\nuid_first = 19998\n").is_ok());
    // no key lets a job ask for a network or an area
    let more = "programs = \"/j\"\nuid_first = 50000\nnetwork = true\n";
    assert!(toml::from_str::<RawJobs>(more).is_err());
}

#[test]
fn the_answer_tells_how_the_cell_ended() {
    let watched = |stop| Watched {
        stop,
        output: "out\n".into(),
        ..Watched::default()
    };
    let reply = |end, code| {
        Ok(JobRunReply {
            end,
            code,
            output: "out\n".into(),
        })
    };
    let exited = answer(Some(Exit::Code(3)), false, watched(false));
    assert_eq!(exited, reply(JobEnd::Exited, Some(3)));
    let killed = answer(Some(Exit::Signal(9)), false, watched(false));
    assert_eq!(killed, reply(JobEnd::Killed, None));
    assert_eq!(
        answer(None, false, watched(false)),
        reply(JobEnd::Killed, None)
    );
    let late = answer(Some(Exit::Signal(9)), true, watched(false));
    assert_eq!(late, reply(JobEnd::TimedOut, None));
    let stopped = answer(Some(Exit::Code(0)), true, watched(true));
    assert_eq!(stopped, reply(JobEnd::Stopped, None));
    let unbuilt = answer(Some(Exit::Setup(113)), false, watched(false));
    assert_eq!(unbuilt, Err(LaunchError::StartFailed));
}

#[test]
fn a_job_that_did_not_start_names_the_step() {
    let helper = NotStarted::Helper(2);
    assert_eq!((helper.step(), helper.errno()), ("helper_start", Some(2)));
    assert_eq!(not_started(&Err(helper)), Some(helper));
    let stage = NotStarted::Stage(CellFailure::Group);
    assert_eq!((stage.step(), stage.errno()), ("cell_group", None));
    // a stage that failed after the handshake is named as well
    assert_eq!(
        not_started(&Ok((Some(Exit::Setup(111)), false))),
        Some(stage)
    );
    assert_eq!(NotStarted::Lost.step(), "helper_lost");
    for ran in [Some(Exit::Code(1)), Some(Exit::Signal(9)), None] {
        assert_eq!(not_started(&Ok((ran, false))), None);
    }
}

#[test]
fn only_a_closed_regular_file_of_a_closed_folder_is_a_program() {
    let dir = std::env::temp_dir().join(format!("ulaunch-jobs-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let folder = dir.join("jobs");
    std::fs::create_dir_all(folder.join("sub")).unwrap();
    let mode = |path: &Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    std::fs::write(folder.join("square"), b"#!/bin/sh\n").unwrap();
    std::fs::write(folder.join("open"), b"#!/bin/sh\n").unwrap();
    std::os::unix::fs::symlink("/bin/sh", folder.join("link")).unwrap();
    mode(&folder, 0o755);
    mode(&folder.join("square"), 0o755);
    mode(&folder.join("open"), 0o775);
    assert!(in_folder(&folder, "square"));
    for name in ["open", "link", "sub", "missing"] {
        assert!(!in_folder(&folder, name), "{name}");
    }
    // a folder others may change, a link to the folder
    mode(&folder, 0o777);
    assert!(!in_folder(&folder, "square"));
    mode(&folder, 0o755);
    std::os::unix::fs::symlink(&folder, dir.join("alias")).unwrap();
    assert!(!in_folder(&dir.join("alias"), "square"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn output_is_kept_line_by_line_up_to_the_bound_and_errors_are_not() {
    let watch = Arc::new(Watch::default());
    let (ended, end) = mpsc::channel();
    let collector = Collector {
        watch: Arc::clone(&watch),
        ended: Mutex::new(ended),
    };
    collector.line(Stream::Out, "a");
    collector.line(Stream::Err, "not kept");
    assert_eq!(lock(&watch.0).output, "a\n");
    collector.line(Stream::Out, &"é".repeat(MAX_JOB_OUTPUT));
    collector.line(Stream::Out, "b");
    {
        let watched = lock(&watch.0);
        assert!(watched.full && watched.output.len() <= MAX_JOB_OUTPUT);
        assert!(watched.output.len() > MAX_JOB_OUTPUT - 2);
        assert!(!watched.output.ends_with('b'));
    }
    collector.ended(Exit::Code(0));
    assert_eq!(end.recv(), Ok(Exit::Code(0)));
    assert_eq!(lock(&watch.0).helper, None);
}

#[test]
fn a_platform_that_lacks_one_isolation_feature_runs_no_job() {
    let all = PROBE_BASE + PROBE_CELL + PROBE_NET;
    let whole = Platform::from_probe(Some(all), None, 0, true);
    assert_eq!(isolation(&whole), Ok(()));
    let missing = [
        (
            Platform::from_probe(Some(all), None, 1000, true),
            Feature::Ids,
        ),
        (
            Platform::from_probe(Some(PROBE_BASE + PROBE_NET), None, 0, true),
            Feature::Cell,
        ),
        (
            Platform::from_probe(Some(all), None, 0, false),
            Feature::Groups,
        ),
        (
            Platform::from_probe(Some(PROBE_BASE + PROBE_CELL), None, 0, true),
            Feature::Net,
        ),
        (Platform::from_probe(None, None, 0, true), Feature::Cell),
    ];
    for (platform, feature) in missing {
        assert_eq!(isolation(&platform), Err(LaunchError::Platform(feature)));
    }
}

#[test]
fn the_shipped_table_is_valid_and_only_the_mesh_may_ask() {
    let shipped = include_str!("../../../../rootfs/etc/ultar/launcher.toml");
    let rules = Config::parse(shipped).unwrap().jobs.unwrap();
    // its users are reserved in ids.toml: room for the most cells, no fixed id among them
    let ids: toml::Table = include_str!("../../../../rootfs/etc/ultar/ids.toml")
        .parse()
        .unwrap();
    let (first, last) = ids["ranges"]["jobs"]
        .as_str()
        .and_then(|range| range.split_once('-'))
        .unwrap();
    let reserved = UidRange {
        first: first.parse().unwrap(),
        last: last.parse().unwrap(),
    };
    assert_eq!(rules.uids.first, reserved.first);
    assert_eq!(reserved.last - reserved.first + 1, MAX_CELLS);
    for section in ["users", "groups"] {
        for (name, id) in ids[section].as_table().unwrap() {
            let id = u32::try_from(id.as_integer().unwrap()).unwrap();
            assert!(
                !reserved.contains(id),
                "{name} = {id} lies in the jobs range"
            );
        }
    }
    // by the shipped policy the mesh runs jobs, and no app or surface does
    let policy = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../rootfs/etc/ultar/bus-policy.toml"
    );
    let admins = crate::service::Admins::load(Some(Path::new(policy)));
    assert!(admins.allows_jobs("system.mesh"));
    for other in ["system.shell", "app.store", "app.files", "system.foreign"] {
        assert!(!admins.allows_jobs(other), "{other}");
    }
}

/// A job is foreign input: on the Ultar kernel it runs under the system call filter `app` like
/// every app, with every kernel right dropped (OFFEN-PLAN 7.13 (2), SEC-7 21.12.2026: before, its
/// cell had no filter). Without the Ultar kernel nothing is set (Linux has no such profile).
#[test]
fn a_job_runs_under_the_app_filter_and_without_rights_on_the_ultar_kernel() {
    let rules = check("programs = \"/data/jobs\"\nuid_first = 60000\n")
        .unwrap()
        .unwrap();
    let ultar = Platform {
        ultar: true,
        ..Platform::default()
    };
    let l = limits(&rules, &ultar);
    assert_eq!(l.syscalls, Some(ultar_sys::sysfilter::Profil::App));
    assert_eq!(l.drop_rights, Some(u64::MAX));
    assert_eq!(l.nproc, Some(u64::from(rules.pids)));
    let linux = limits(&rules, &Platform::default());
    assert_eq!(linux.syscalls, None);
    assert_eq!(linux.drop_rights, None);
}
