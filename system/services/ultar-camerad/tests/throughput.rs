//! The way through the camera service is as fast as the camera node (S23, measured on the
//! build server): a stand-in camera makes full pictures (1280×720 MJPEG, 180 KB) at 30 a
//! second; the camera app's reader (`ultar-camstream`) must get every one of them, quickly,
//! and the service must keep up far beyond that. `cargo test -p ultar-camerad --test
//! throughput -- --nocapture` prints the numbers.

use std::os::unix::fs::MetadataExt;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_camerad::engine::{self, Engine, Shared};
use ultar_camerad::proto::Mode;
use ultar_camerad::source::{Fault, Opener, Source, Taken};
use ultar_camstream::client::Stream;

/// A full picture as a USB camera sends it at 1280×720.
const PICTURE: usize = 180 * 1024;

/// A camera that makes a picture every `every` on its own clock, as a real camera does
/// (zero: as fast as it is asked), each carrying the time it was made.
struct Stand {
    every: Duration,
    next: Option<Instant>,
    epoch: Instant,
}

impl Source for Stand {
    fn take(&mut self) -> Taken {
        let now = Instant::now();
        if self.next.is_some_and(|n| now < n) {
            return Taken::Nothing;
        }
        // the next picture is due one period after this one was due (no drift)
        self.next = Some(self.next.unwrap_or(now) + self.every);
        let mut p = vec![0x5A; PICTURE];
        p[..2].copy_from_slice(&[0xFF, 0xD8]);
        let made = now.duration_since(self.epoch).as_nanos() as u64;
        p[2..10].copy_from_slice(&made.to_le_bytes());
        Taken::Picture(p)
    }
}

fn uid() -> u32 {
    std::fs::metadata("/proc/self").unwrap().uid()
}

/// Runs the service's stream side with a stand-in camera and reads for `run`; returns the
/// pictures, the bytes and the delays from making to taking (µs, sorted).
fn measure(tag: &str, every: Duration, run: Duration) -> (usize, usize, Vec<u64>) {
    let dir = std::env::temp_dir().join(format!("camerad-speed-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("camera.sock");
    let epoch = Instant::now();
    let opener: Opener = Box::new(move |_, _| {
        Ok::<Box<dyn Source>, Fault>(Box::new(Stand {
            every,
            next: None,
            epoch,
        }))
    });
    let shared = Arc::new(Shared::with_services(vec![(uid(), "phone".into())]));
    let engine = Engine::new(&socket, opener, shared.clone()).unwrap();
    let service = std::thread::spawn(move || engine::run(engine, |_| true));
    let stream = Stream::open(&socket, Mode::Full).expect("allowed");
    let (mut pictures, mut bytes, mut delays) = (0, 0, Vec::new());
    let until = Instant::now() + run;
    while Instant::now() < until {
        if let Some(p) = stream.wait(Duration::from_millis(200)) {
            let made = u64::from_le_bytes(p[2..10].try_into().unwrap());
            let now = Instant::now().duration_since(epoch).as_nanos() as u64;
            delays.push(now.saturating_sub(made) / 1000);
            pictures += 1;
            bytes += p.len();
        }
    }
    drop(stream);
    shared.stop();
    service.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    delays.sort_unstable();
    (pictures, bytes, delays)
}

#[test]
fn the_preview_gets_every_picture_of_a_30_fps_camera() {
    let run = Duration::from_secs(3);
    let (pictures, bytes, delays) = measure("preview", Duration::from_micros(33_333), run);
    let fps = pictures as f64 / run.as_secs_f64();
    let median = delays[delays.len() / 2];
    let worst = delays[delays.len() * 99 / 100];
    println!(
        "camerad 30 fps camera: {pictures} pictures in 3 s = {fps:.1} fps, {:.1} MB/s, delay median {median} µs, p99 {worst} µs",
        bytes as f64 / run.as_secs_f64() / 1e6
    );
    assert!(fps >= 29.0, "{fps:.1} fps");
    assert!(median < 10_000, "median delay {median} µs");
}

#[test]
fn the_service_keeps_up_far_beyond_the_camera() {
    let run = Duration::from_secs(2);
    let (pictures, bytes, delays) = measure("max", Duration::ZERO, run);
    let fps = pictures as f64 / run.as_secs_f64();
    println!(
        "camerad unlimited camera: {fps:.0} fps, {:.0} MB/s, delay median {} µs",
        bytes as f64 / run.as_secs_f64() / 1e6,
        delays[delays.len() / 2]
    );
    assert!(fps >= 90.0, "{fps:.0} fps: three times a 30 fps camera");
}
