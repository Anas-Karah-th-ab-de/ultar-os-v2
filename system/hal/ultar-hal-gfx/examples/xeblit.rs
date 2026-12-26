//! Hardware check of the GPU copy path (Intel Xe copy engine, `XY_FAST_COPY_BLT`):
//!
//! ```text
//! xeblit [/dev/fbN] [rounds]
//! ```
//!
//! Copies from memory to memory first: whether the copy engine works at all, whatever becomes of the
//! screen. Then fills a frame in shared memory with a pattern, copies it to the screen with the GPU,
//! reads the screen back and compares; then times `rounds` full-screen copies against the processor.
//! Prints `XEBLIT: OK` or `XEBLIT: FEHLER (<step>)` at the end: `render node`, `memory` (the engine),
//! `screen` (the kernel does not hand the screen to the GPU), `copy`, `readback` (the copy ended well
//! and landed elsewhere). The compositor redraws the screen afterwards.

use std::fs::OpenOptions;
use std::time::Instant;
use ultar_hal::{Display, DisplayId, Rect, Size};
use ultar_hal_gfx::fbdev::{FbDev, FbGeometry};
use ultar_hal_gfx::shm::SharedBuffer;
use ultar_hal_gfx::xe::{XeCopy, PAT_COHERENT};
use ultar_hal_gfx::xeblit::{copy_command, ScreenBlit, Surface};
use ultar_hal_gfx::GfxError;

fn fail(step: &str) -> ! {
    println!("XEBLIT: FEHLER ({step})");
    std::process::exit(1)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().cloned().unwrap_or_else(|| "/dev/fb0".into());
    let rounds: u32 = args.get(1).and_then(|r| r.parse().ok()).unwrap_or(60);
    memory_first();
    let (g, screen) = map_screen(&path);
    let t = Instant::now();
    let mut blit = ScreenBlit::new(screen).unwrap_or_else(|e| {
        println!("ScreenBlit::new: {e}");
        fail("screen")
    });
    println!(
        "render node open and screen bound in {} ms",
        t.elapsed().as_millis()
    );
    let pitch = g.width * 4;
    let mut frame =
        SharedBuffer::create((pitch * g.height) as usize).unwrap_or_else(|_| fail("shm"));
    pattern(frame.bytes_mut(), g.width);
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

/// Every pixel tells its place (rows of `width` pixels).
fn pattern(bytes: &mut [u8], width: u32) {
    for (i, px) in bytes.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32) % width, (i as u32) / width);
        px.copy_from_slice(&[
            (x & 0xff) as u8,
            (y & 0xff) as u8,
            ((x ^ y) & 0xff) as u8,
            0xff,
        ]);
    }
}

/// Memory to memory, 256 by 256 pixels: the engine without the screen.
fn memory_first() {
    const SIDE: u32 = 256;
    let bytes = (SIDE * SIDE * 4) as usize;
    let or = |what: &str, r: Result<(), GfxError>| {
        if let Err(e) = r {
            println!("memory to memory, {what}: {e}");
            fail("memory");
        }
    };
    let mut xe = XeCopy::open(None).unwrap_or_else(|e| {
        println!("XeCopy::open: {e}");
        fail("render node")
    });
    let mut from = SharedBuffer::create(bytes).unwrap_or_else(|_| fail("shm"));
    let to = SharedBuffer::create(bytes).unwrap_or_else(|_| fail("shm"));
    pattern(from.bytes_mut(), SIDE);
    let at = |va| Surface {
        va,
        pitch: SIDE * 4,
    };
    let (src, dst) = (at(1 << 32), at((1 << 32) + (1 << 21)));
    for (b, s, what) in [(&from, src, "bind from"), (&to, dst, "bind to")] {
        let addr = b.bytes().as_ptr() as usize;
        or(what, xe.bind_user(addr, bytes, s.va, PAT_COHERENT));
    }
    let all = Rect::from_size(Size::new(SIDE, SIDE));
    let words = copy_command(dst, src, &all).unwrap_or_else(|| fail("memory"));
    let t = Instant::now();
    or("copy", xe.run(&words, 100_000_000));
    let us = t.elapsed().as_micros();
    let wrong = from.bytes().iter().zip(to.bytes()).filter(|(a, b)| a != b);
    let wrong = wrong.count();
    println!("memory to memory: {us} us, {wrong} bytes differ");
    if wrong != 0 {
        fail("memory");
    }
}

/// Bytes of the screen rows that differ from the frame; the first place is said.
fn differing(screen: &[u8], frame: &[u8], g: &FbGeometry, pitch: u32) -> u64 {
    let mut wrong = 0u64;
    for y in 0..g.height as usize {
        let s = &screen[g.origin as usize + y * g.line_bytes as usize..][..pitch as usize];
        let f = &frame[y * pitch as usize..][..pitch as usize];
        let first = s.iter().zip(f).position(|(a, b)| a != b);
        if let Some(x) = first.filter(|_| wrong == 0) {
            let px = |b: &[u8]| u32::from_le_bytes([0, 1, 2, 3].map(|i| b[x / 4 * 4 + i]));
            let (x, is, want) = (x / 4, px(s), px(f));
            println!("first at {x},{y}: screen {is:#010x}, frame {want:#010x}");
        }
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
        .open(path)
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
