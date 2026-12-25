//! "This time only" for the camera lasts until the app's last stream ends – turning to another
//! camera is one stream more for a moment, not the end (the engine starts the new one first).
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use ultar_bus::messages::sysdialog::Decision;
use ultar_camerad::engine::{Engine, Event, Shared};
use ultar_camerad::grants::Grants;
use ultar_camerad::proto::{Mode, Status};
use ultar_camerad::source::{Fault, Opener};
use ultar_camerad::CameraService;

#[test]
fn turning_to_another_camera_does_not_ask_the_person_again() {
    let dir = std::env::temp_dir().join(format!("camerad-this-time-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let shared = Arc::new(Shared::default());
    let closed: Opener = Box::new(|_, _| Err(Fault::Missing));
    let engine = Engine::new(&dir.join("camera.sock"), closed, shared.clone()).unwrap();
    let mut grants = Grants::default();
    grants.decide("camera", Some(Decision::AllowOnce));
    let mut service = CameraService::new(engine, shared, Box::new(|| true)).with_grants(grants);
    let started = |camera| Event::Started {
        app: "camera".into(),
        mode: Mode::Full,
        camera,
    };
    let ended = Event::Ended {
        app: "camera".into(),
        why: Status::Ok,
    };
    service.watch(&started(0));
    service.watch(&started(1));
    service.watch(&ended);
    assert!(service.granted("camera"), "still this time");
    service.watch(&ended);
    assert!(!service.granted("camera"), "over with the last stream");
    let _ = std::fs::remove_dir_all(dir);
}
