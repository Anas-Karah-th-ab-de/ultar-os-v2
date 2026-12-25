//! The camera of a running app over the real stream protocol: a code counts when two pictures in a
//! row show it, the camera is let go afterwards, and why there is no picture is told.
#![cfg(feature = "gui")]
#![allow(clippy::unwrap_used)]

mod camera;

use camera::{barcode, other, wall, Camera, EAN};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_appkit::run::CameraFault;
use ultar_appkit::scan::{Scanner, Seen, Shot};
use ultar_camstream::proto::Status;
use ultar_ui::Color;

const LIMIT: Duration = Duration::from_secs(60);

fn dir(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("appkit-scan-{name}-{}", std::process::id()))
}

/// What the scanner tells until a code or a fault; the pictures are counted.
fn end(scanner: &Scanner) -> (usize, Seen) {
    let (start, mut shots) = (Instant::now(), 0);
    loop {
        assert!(start.elapsed() < LIMIT, "neither a code nor a fault");
        for seen in scanner.take() {
            match seen {
                Seen::Shot(shot) => {
                    assert_eq!((shot.w, shot.h), (640, 360), "made smaller");
                    shots += 1;
                }
                last => return (shots, last),
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn free(camera: &Camera) {
    let start = Instant::now();
    while !camera.free() {
        assert!(start.elapsed() < LIMIT, "the camera is still held");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_code_counts_when_two_pictures_in_a_row_show_it() {
    let pictures = vec![wall(), barcode(), wall(), other(), barcode(), barcode()];
    let camera = Camera::new(&dir("twice"), Status::Ok, pictures);
    let woken = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let wake = woken.clone();
    let prepare = move || wake.store(true, Ordering::SeqCst);
    let scanner = Scanner::start(Some(&camera.socket), prepare);
    let (shots, seen) = end(&scanner);
    assert_eq!(seen, Seen::Code(EAN.to_owned()));
    assert!(shots > 0, "the person sees what the camera sees");
    assert!(woken.load(Ordering::SeqCst), "the service is woken first");
    free(&camera);
}

#[test]
fn the_camera_is_let_go_when_nobody_wants_it_any_more() {
    let camera = Camera::new(&dir("over"), Status::Ok, vec![wall()]);
    let scanner = Scanner::start(Some(&camera.socket), || {});
    let start = Instant::now();
    while scanner.take().is_empty() {
        assert!(start.elapsed() < LIMIT, "no picture");
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(scanner);
    free(&camera);
}

#[test]
fn why_there_is_no_picture_is_told() {
    let cases = [
        (Status::Denied, CameraFault::Denied),
        (Status::Busy, CameraFault::Busy),
        (Status::NoCamera, CameraFault::Missing),
        (Status::Failed, CameraFault::Broken),
        // pulled out while it runs
        (Status::Ok, CameraFault::Missing),
    ];
    for (i, (status, fault)) in cases.into_iter().enumerate() {
        let camera = Camera::new(&dir(&format!("fault{i}")), status, Vec::new());
        let scanner = Scanner::start(Some(&camera.socket), || {});
        assert_eq!(end(&scanner).1, Seen::Fault(fault), "{status:?}");
    }
    let nobody = Scanner::start(None, || {});
    assert_eq!(end(&nobody).1, Seen::Fault(CameraFault::Denied));
    let missing = Scanner::start(Some(&dir("none").join("camera.sock")), || {});
    assert_eq!(end(&missing).1, Seen::Fault(CameraFault::Missing));
}

#[test]
fn a_picture_fills_its_place_and_keeps_its_shape() {
    let shot = Shot {
        w: 2,
        h: 1,
        rgb: vec![250, 0, 0, 0, 0, 250],
    };
    let ground = Color::rgb(9, 9, 9);
    let wide = shot.canvas((8, 8), ground).unwrap();
    let at = |x: usize, y: usize| {
        let i = (y * 8 + x) * 4;
        [wide.data()[i + 2], wide.data()[i + 1], wide.data()[i]]
    };
    assert_eq!(at(0, 0), [9, 9, 9], "above the picture");
    assert_eq!((at(0, 3), at(7, 4)), ([250, 0, 0], [0, 0, 250]));
    assert_eq!(at(0, 7), [9, 9, 9]);
    assert!(shot.canvas((1, 1), ground).is_some());
    assert!(Shot::from_jpeg(b"no picture").is_none());
}
