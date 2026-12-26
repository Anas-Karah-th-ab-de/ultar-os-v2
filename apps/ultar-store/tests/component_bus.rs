//! The Store's part of the service `foreign` over a real bus, under the **shipped** bus
//! policy (`rootfs/etc/ultar/bus-policy.toml`): the identity `app.store` reads the area's
//! state, asks for the update from the file it downloaded and follows the job – and reaches
//! nothing else of the service. The service here is a double that answers like
//! `ultar-foreign`; the real one against a real area is not part of this test.

#![cfg(feature = "bus")]

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::foreign::{
    Failure, InstallOutcome, InstallReply, List, Progress, RuntimeState, RuntimeStateReply,
    RuntimeUpdate, Step,
};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, Identity, Policy, TokenIdentity,
};
use ultar_store::component::install::{Foreign, JobStep, Started};
use ultar_store::component::port::{runtime_area, BusForeign};
use ultar_store::component::ComponentError;

const UAP: &str = "foreign.linux-runtime-26.04-1-windows-amd64.uap";

fn connect(path: &std::path::Path, name: &str) -> Client {
    let options = ClientOptions {
        token: Some(name.to_owned()),
        ..ClientOptions::named(name)
    };
    Client::connect(path, options).unwrap()
}

/// A bus with the shipped policy; peers are who their token says.
fn bus(tag: &str) -> (Broker, PathBuf) {
    let policy =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rootfs/etc/ultar/bus-policy.toml");
    let path = std::env::temp_dir().join(format!("store-bus-{}-{tag}.sock", std::process::id()));
    let mut auth = TokenIdentity::new();
    for name in ["app.store", "system.foreign"] {
        auth = auth.with_token(name, Identity::new(name).unwrap());
    }
    let broker = Broker::builder(Policy::load(&policy).unwrap())
        .listen(&path, Arc::new(auth))
        .start()
        .unwrap();
    (broker, path)
}

/// The service double: the area's state, and for an update the scripted steps of job 7.
/// Sends every package name it was asked for.
fn serve(service: Client, steps: Vec<(Step, u8)>, asked: mpsc::Sender<String>) {
    let endpoint = service.register("foreign").unwrap();
    std::thread::spawn(move || {
        endpoint.run(|request| match request.method() {
            "runtime_state" => {
                let _ = request.respond::<RuntimeState>(|_| {
                    Ok(RuntimeStateReply {
                        installed: true,
                        version: "26.04-1".into(),
                        size_bytes: 900,
                        busy: false,
                        windows: true,
                        android: false,
                    })
                });
            }
            "runtime_update" => {
                let _ = request.respond::<RuntimeUpdate>(|update| {
                    let _ = asked.send(update.package);
                    Ok(InstallReply {
                        outcome: InstallOutcome::Started(7),
                    })
                });
                // a step of another job must not be taken for ours
                let _ = service.publish(&Progress {
                    job: 6,
                    step: Step::Failed(Failure::Internal),
                    percent: 0,
                    apps: Vec::new(),
                });
                for (step, percent) in &steps {
                    let _ = service.publish(&Progress {
                        job: 7,
                        step: *step,
                        percent: *percent,
                        apps: Vec::new(),
                    });
                }
            }
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        });
    });
}

#[test]
fn the_store_asks_for_its_file_and_follows_the_job_to_the_end() {
    let (_broker, path) = bus("job");
    let (asked_tx, asked) = mpsc::channel();
    let steps = vec![
        (Step::Prepare, 2),
        (Step::Confirm, 5),
        (Step::Install, 35),
        (Step::Done, 100),
    ];
    serve(connect(&path, "system.foreign"), steps, asked_tx);
    let store = connect(&path, "app.store");
    // the state the entries are drawn from
    let area = runtime_area(&store).expect("the service answers");
    assert!(area.installed && area.windows && !area.android);
    assert_eq!(area.version, "26.04-1");
    let foreign = BusForeign::new(&store);
    assert_eq!(foreign.start(UAP), Ok(Started::Job(7)));
    assert_eq!(asked.recv_timeout(Duration::from_secs(10)).unwrap(), UAP);
    let mut seen = Vec::new();
    loop {
        let step = foreign.next(7).expect("the job's next step");
        seen.push(step);
        if step == JobStep::Done {
            break;
        }
    }
    assert_eq!(
        seen,
        [
            JobStep::Working(2),
            JobStep::Asking,
            JobStep::Working(35),
            JobStep::Done
        ]
    );
}

#[test]
fn a_refusal_and_a_failure_arrive_as_they_are() {
    for (tag, last, want) in [
        ("declined", Step::Cancelled, JobStep::Declined),
        (
            "refused",
            Step::Failed(Failure::Refused),
            JobStep::Failed(ComponentError::Kept),
        ),
        (
            "damaged",
            Step::Failed(Failure::Damaged),
            JobStep::Failed(ComponentError::Damaged),
        ),
    ] {
        // a bus at an address of its own: the service of the pass before is still there, connects
        // again by itself and would take the name in this one
        let (_broker, path) = bus(tag);
        let (asked_tx, _asked) = mpsc::channel();
        serve(connect(&path, "system.foreign"), vec![(last, 5)], asked_tx);
        let store = connect(&path, "app.store");
        let foreign = BusForeign::new(&store);
        assert_eq!(foreign.start(UAP), Ok(Started::Job(7)));
        assert_eq!(foreign.next(7), Some(want));
    }
}

#[test]
fn without_the_service_nothing_is_claimed() {
    let (_broker, path) = bus("gone");
    let store = connect(&path, "app.store");
    assert_eq!(runtime_area(&store), None);
    assert_eq!(
        BusForeign::new(&store).start(UAP),
        Err(ComponentError::NoService)
    );
}

#[test]
fn the_store_reaches_nothing_else_of_the_service() {
    let (_broker, path) = bus("policy");
    let (asked_tx, _asked) = mpsc::channel();
    serve(connect(&path, "system.foreign"), Vec::new(), asked_tx);
    let store = connect(&path, "app.store");
    let denied = store.call(&List {}, Duration::from_secs(5));
    assert!(
        matches!(denied, Err(BusError::Remote(ErrorCode::PermissionDenied))),
        "{denied:?}"
    );
    assert!(store
        .subscribe::<ultar_bus::messages::foreign::Changed>()
        .is_err());
}
