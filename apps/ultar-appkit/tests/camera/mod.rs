//! A camera service for the tests: the pictures it is given, over the real stream protocol (`mod
//! camera;` by path in tools/werkstatt-e2e as well).
#![allow(dead_code, clippy::unwrap_used)]

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_camstream::proto::{answer, end, frame_head, parse_hello, Mode, Status, HEAD};

/// The code of [`barcode`]: an EAN-13 whose runs come from another program (reportlab, see
/// `platform/ultar-codes/tests/drawing/samples.txt`), dark first, in modules.
pub const EAN: &str = "4006381333931";
const RUNS: &str = "11132111123111414113121122211111141114111411311214112221111";
/// Another one, and what it says.
pub const OTHER: &str = "9783161484100";
const OTHER_RUNS: &str = "11113123121114122214111222111111113212131132222132113211111";

const SIZE: (usize, usize) = (1280, 720);

fn jpeg(gray: &[u8]) -> Vec<u8> {
    let rgb: Vec<u8> = gray.iter().flat_map(|g| [*g; 3]).collect();
    let mut out = Vec::new();
    let encoder = jpeg_encoder::Encoder::new(&mut out, 85);
    let (w, h) = (SIZE.0 as u16, SIZE.1 as u16);
    encoder
        .encode(&rgb, w, h, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    out
}

fn drawn(runs: &str) -> Vec<u8> {
    let (w, h) = SIZE;
    let mut gray = vec![230u8; w * h];
    let mut x = 300;
    for (i, run) in runs.bytes().enumerate() {
        let wide = usize::from(run - b'0') * 6;
        if i.is_multiple_of(2) {
            for y in 160..560 {
                gray[y * w + x..y * w + x + wide].fill(20);
            }
        }
        x += wide;
    }
    jpeg(&gray)
}

/// A picture with the bar code [`EAN`].
pub fn barcode() -> Vec<u8> {
    drawn(RUNS)
}

/// A picture with the bar code [`OTHER`].
pub fn other() -> Vec<u8> {
    drawn(OTHER_RUNS)
}

/// A picture of an empty wall.
pub fn wall() -> Vec<u8> {
    jpeg(&vec![180u8; SIZE.0 * SIZE.1])
}

/// The service behind its socket.
pub struct Camera {
    pub socket: PathBuf,
    /// How many readers came, and how many of them let the camera go again.
    pub came: Arc<AtomicUsize>,
    pub gone: Arc<AtomicUsize>,
}

fn serve(mut reader: UnixStream, status: Status, pictures: &[Vec<u8>]) -> std::io::Result<()> {
    let mut hello = [0u8; HEAD];
    reader.read_exact(&mut hello)?;
    assert_eq!(parse_hello(&hello).unwrap().mode, Mode::Full);
    reader.write_all(&answer(status, 0))?;
    if status != Status::Ok {
        return Ok(());
    }
    for i in 0.. {
        // the last picture stays; without one the camera is pulled out
        let Some(picture) = pictures.get(i).or(pictures.last()) else {
            return reader.write_all(&end(Status::NoCamera));
        };
        reader.write_all(&frame_head(picture.len()).unwrap())?;
        reader.write_all(picture)?;
        std::thread::sleep(Duration::from_millis(30));
    }
    Ok(())
}

impl Camera {
    /// Answers every reader with `status`; with [`Status::Ok`] it shows `pictures` one after the
    /// other, the last one again and again (none: it is pulled out at once).
    pub fn new(dir: &Path, status: Status, pictures: Vec<Vec<u8>>) -> Camera {
        std::fs::create_dir_all(dir).unwrap();
        let socket = dir.join("camera.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).unwrap();
        let (came, gone) = <(Arc<AtomicUsize>, Arc<AtomicUsize>)>::default();
        let (seen, left) = (came.clone(), gone.clone());
        std::thread::spawn(move || {
            for reader in listener.incoming() {
                seen.fetch_add(1, Ordering::SeqCst);
                let _ = serve(reader.unwrap(), status, &pictures);
                left.fetch_add(1, Ordering::SeqCst);
            }
        });
        Camera { socket, came, gone }
    }

    /// Whether every reader has let the camera go.
    pub fn free(&self) -> bool {
        self.came.load(Ordering::SeqCst) == self.gone.load(Ordering::SeqCst)
    }
}
