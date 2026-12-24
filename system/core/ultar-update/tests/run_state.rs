//! A service that ended and was started again since the system started knows what it knew
//! (OFFEN-PLAN 3.6): the network, the release found, the news told, the share of requests.

#[path = "common/mod.rs"]
mod common;
#[path = "common/rig.rs"]
mod rig;

use common::release;
use rig::{Published, ADMIN, NET, USER};
use std::path::Path;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::notify::Post;
use ultar_update::contract::{Phase, Progress};
use ultar_update::engine::{Engine, Environment};
use ultar_update::error::UpdateError;
use ultar_update::fault::CancelFlag;
use ultar_update::filectl::FileBootControl;
use ultar_update::health::FixedSpace;
use ultar_update::notify::{NotifyingPublisher, PostNote};
use ultar_update::runstate::RunState;
use ultar_update::service::{Access, Core, Job, Publish, UNPRIVILEGED_JOBS};
use ultar_update::settings::UpdateSettings;

#[derive(Default)]
struct Notes(Mutex<Vec<String>>);

impl PostNote for Notes {
    fn post(&self, post: &Post) {
        self.0.lock().unwrap().push(post.title.key.clone());
    }
}

struct Nobody;

impl Publish for Nobody {
    fn publish(&self, _progress: &Progress) {}
}

/// One run of the service on `device`, as `daemon.rs` puts it together.
fn run(
    device: &common::Device,
    bundle: &Arc<Mutex<Option<Vec<u8>>>>,
    notes: &Arc<Notes>,
    dir: &Path,
) -> Core<FileBootControl> {
    let cancel = Arc::new(CancelFlag::new());
    let env = Environment {
        clock: device.clock.clone(),
        space: Arc::new(FixedSpace(u64::MAX)),
        control: cancel.clone(),
    };
    let engine = Engine::open(device.config.clone(), env, device.boot.clone()).unwrap();
    let state = Arc::new(RunState::open(dir));
    let settings = Arc::new(Mutex::new(UpdateSettings::default()));
    let publisher =
        NotifyingPublisher::new(Nobody, notes.clone(), settings).with_run_state(state.clone());
    let access = Access {
        admins: vec![ADMIN.to_string()],
        network_identity: Some(NET.to_string()),
        offline_roots: Vec::new(),
    };
    let sources = Arc::new(Published(bundle.clone()));
    Core::new(engine, cancel, sources, Arc::new(publisher), access).with_run_state(state)
}

#[test]
fn the_next_run_goes_on_where_the_last_one_ended() {
    let device = common::Device::new();
    let bundle = Arc::new(Mutex::new(Some(release((0, 7, 1), 2).bundle)));
    let notes = Arc::new(Notes::default());
    let dir = tempfile::tempdir().unwrap();

    let first = run(&device, &bundle, &notes, dir.path());
    assert_eq!(first.status().unwrap().metered, None);
    first.network(NET, false).unwrap();
    first.accept(ADMIN, &Job::Check).unwrap();
    first.run(Job::Check).unwrap();
    let told = notes.0.lock().unwrap().len();
    assert_eq!(told, 1, "the release is news once");
    drop(first);

    let second = run(&device, &bundle, &notes, dir.path());
    let status = second.status().unwrap();
    assert_eq!(status.metered, Some(false));
    assert_eq!(status.progress.phase, Phase::Available);
    assert_eq!(status.progress.version.as_deref(), Some("0.7.1"));
    assert_eq!(notes.0.lock().unwrap().len(), told, "not told again");
    // the network is known: a person without rights may download without being asked
    second
        .accept(
            USER,
            &Job::Download {
                allow_metered: false,
            },
        )
        .unwrap();
    second
        .run(Job::Download {
            allow_metered: false,
        })
        .unwrap();
    drop(second);

    // after a start of the system (another directory) nothing is taken for granted
    let other = tempfile::tempdir().unwrap();
    let fresh = run(&device, &bundle, &notes, other.path());
    assert_eq!(fresh.status().unwrap().metered, None);
}

#[test]
fn the_share_of_requests_is_not_renewed_by_a_new_run() {
    let device = common::Device::new();
    let bundle = Arc::new(Mutex::new(None));
    let notes = Arc::new(Notes::default());
    let dir = tempfile::tempdir().unwrap();
    for _ in 0..UNPRIVILEGED_JOBS {
        let core = run(&device, &bundle, &notes, dir.path());
        core.accept(USER, &Job::Check).unwrap();
        core.release();
    }
    let core = run(&device, &bundle, &notes, dir.path());
    assert!(matches!(
        core.accept(USER, &Job::Check),
        Err(UpdateError::RateLimited)
    ));
    core.accept(ADMIN, &Job::Check).unwrap();
}
