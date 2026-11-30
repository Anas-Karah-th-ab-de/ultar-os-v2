//! Hardware check of the GPU copy path (Intel Xe copy engine, `XY_FAST_COPY_BLT`):
//!
//! ```text
//! xeblit [/dev/fbN] [rounds]
//! ```
//!
//! Fills a frame in shared memory with a pattern, copies it to the screen with the GPU, reads the
//! screen back and compares; then times `rounds` full-screen copies against the processor.
//! Prints `XEBLIT: OK` or `XEBLIT: FEHLER (<step>)` at the end. The compositor redraws the screen
//! afterwards.

use std::fs::OpenOptions;
use std::time::Instant;
use ultar_hal::{Display, DisplayId, Rect, Size};
use ultar_hal_gfx::fbdev::{FbDev, FbGeometry};
use ultar_hal_gfx::shm::SharedBuffer;
use ultar_hal_gfx::xeblit::ScreenBlit;

fn fail(step: &str) -> ! {
    println!("XEBLIT: FEHLER ({step})");
    std::process::exit(1)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().cloned().unwrap_or_else(|| "/dev/fb0".into());
    let rounds: u32 = args.get(1).and_then(|r| r.parse().ok()).unwrap_or(60);
    let (g, screen) = map_screen(&path);
    let t = Instant::now();
    let mut blit = ScreenBlit::new(screen).unwrap_or_else(|e| {
        println!("ScreenBlit::new: {e}");
        fail("render node")
    });
    println!(
        "render node open and screen bound in {} ms",
        t.elapsed().as_millis()
    );
    let pitch = g.width * 4;
    let mut frame =
        SharedBuffer::create((pitch * g.height) as usize).unwrap_or_else(|_| fail("shm"));
    for (i, px) in frame.bytes_mut().chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32) % g.width, (i as u32) / g.width);
        px.copy_from_slice(&[
            (x & 0xff) as u8,
            (y & 0xff) as u8,
            ((x ^ y) & 0xff) as u8,
            0xff,
        ]);
    }
    let whole = [Rect::from_size(Size::new(g.width, g.height))];
    let t = Instant::now();
    if let Err(e) = blit.copy(frame.bytes(), pitch, (g.origin, g.line_bytes), &whole) {
        println!("copy: {e}");
        fail("copy");
    }
    println!("first copy {} us", t.elapsed().as_micros());
    let wrong = differing(screen, frame.bytes(), &g, pitch);
    println!("screen compared: {wrong} bytes differ");
    if wrong != 0 {
        fail("readback");
    }
    let t = Instant::now();
    for _ in 0..rounds {
        if blit
            .copy(frame.bytes(), pitch, (g.origin, g.line_bytes), &whole)
            .is_err()
        {
            fail("copy loop");
        }
    }
    let gpu = t.elapsed().as_micros() / u128::from(rounds.max(1));
    let t = Instant::now();
    cpu_copy(screen, frame.bytes(), &g, pitch, rounds);
    let cpu = t.elapsed().as_micros() / u128::from(rounds.max(1));
    println!("full screen: GPU {gpu} us, processor {cpu} us per copy ({rounds} rounds)");
    println!("XEBLIT: OK");
}

/// Bytes of the screen rows that differ from the frame.
fn differing(screen: &[u8], frame: &[u8], g: &FbGeometry, pitch: u32) -> u64 {
    let mut wrong = 0u64;
    for y in 0..g.height as usize {
        let s = &screen[g.origin as usize + y * g.line_bytes as usize..][..pitch as usize];
        let f = &frame[y * pitch as usize..][..pitch as usize];
        wrong += s.iter().zip(f).filter(|(a, b)| a != b).count() as u64;
    }
    wrong
}

/// The same full-screen copy, `rounds` times, with the processor.
fn cpu_copy(screen: &mut [u8], frame: &[u8], g: &FbGeometry, pitch: u32, rounds: u32) {
    for _ in 0..rounds {
        for y in 0..g.height as usize {
            let off = g.origin as usize + y * g.line_bytes as usize;
            screen[off..off + pitch as usize]
                .copy_from_slice(&frame[y * pitch as usize..][..pitch as usize]);
        }
    }
}

/// Opens `path`, prints its geometry and maps the visible screen (kept until the process ends).
fn map_screen(path: &str) -> (FbGeometry, &'static mut [u8]) {
    let dev = FbDev::open(Some(std::path::Path::new(&path))).unwrap_or_else(|e| {
        println!("open {path}: {e}");
        fail("open")
    });
    let g = dev.geometry();
    let mode = dev.current_mode(DisplayId(0)).ok();
    println!(
        "{path}: {}x{} pitch {} origin {} swap {} mode {mode:?}",
        g.width, g.height, g.line_bytes, g.origin, g.swap_red_blue
    );
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap_or_else(|_| fail("open rw"));
    let len = (g.origin + u64::from(g.line_bytes) * u64::from(g.height)) as usize;
    // SAFETY: a fresh shared mapping of the framebuffer, `len` bytes, unmapped at exit.
    let raw = unsafe {
        rustix::mm::mmap(
            std::ptr::null_mut(),
            len,
            rustix::mm::ProtFlags::READ | rustix::mm::ProtFlags::WRITE,
            rustix::mm::MapFlags::SHARED,
            &file,
            0,
        )
    }
    .unwrap_or_else(|_| fail("mmap"));
    // SAFETY: the mapping above lives until the process ends.
    let screen: &'static mut [u8] =
        unsafe { std::slice::from_raw_parts_mut(raw.cast::<u8>(), len) };
    (g, screen)
}
