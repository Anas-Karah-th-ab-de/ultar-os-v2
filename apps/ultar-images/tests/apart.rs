//! Every picture file is read in a process apart (N-142): what it shows is the same as before, and
//! a file that breaks its reader, takes its memory or never ends costs only itself: the window
//! says so and goes on with the next picture.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_images::app::{Command, ImagesApp, Shown};
use ultar_images::decode::MAX_PIXELS;
use ultar_images::place::ReadError;
use ultar_images::reader::Reader;

/// A picture in which no two pixels near each other are the same.
fn many_colours() -> image::DynamicImage {
    image::DynamicImage::from(image::RgbaImage::from_fn(300, 200, |x, y| {
        image::Rgba([x as u8, y as u8, (x * y) as u8, 255 - (x / 2) as u8])
    }))
}

fn file_of(picture: &image::DynamicImage, format: image::ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    picture.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn wait(app: &mut ImagesApp) -> Shown {
    until(app, "read", |app| app.shown() != &Shown::Loading);
    app.shown().clone()
}

/// The window on `name`, read apart and read here.
fn both(root: &Root, name: &str) -> (ImagesApp, ImagesApp) {
    let mut app = on(root, name, apart());
    wait(&mut app);
    let uri = format!("files://media-pictures/{name}");
    (app, window(root, Some(&uri), Lang::En, WIDE))
}

#[test]
fn a_picture_is_the_same_as_when_it_is_read_here() {
    use image::ImageFormat::{Bmp, Gif, Jpeg, Png, Tiff, WebP};
    let root = Root::new();
    let full = many_colours();
    let rgb = image::DynamicImage::from(full.to_rgb8());
    for (name, picture, format) in [
        ("a.png", &full, Png),
        ("rgb.png", &rgb, Png),
        ("deep.png", &full.to_rgba16().into(), Png),
        ("grey.png", &full.to_luma_alpha8().into(), Png),
        ("a.jpg", &rgb, Jpeg),
        ("a.webp", &full, WebP),
        ("a.bmp", &rgb, Bmp),
        ("a.tif", &rgb, Tiff),
        ("a.gif", &full, Gif),
    ] {
        let rel = format!("media-pictures/{name}");
        root.write(&rel, &file_of(picture, format));
        let (there, here) = both(&root, name);
        assert_eq!(there.shown(), here.shown(), "{name}");
        assert_eq!(size_of(&there), (300, 200), "{name}");
    }
}

#[test]
fn an_animation_comes_over_with_its_times() {
    const SECONDS: [u32; 4] = [2, 10, 20, 30];
    let root = Root::new();
    let mut gif = Vec::new();
    let mut to = image::codecs::gif::GifEncoder::new(&mut gif);
    for (i, seconds) in SECONDS.into_iter().enumerate() {
        let red = image::Rgba([60 * i as u8, 0, 9, 255]);
        let shown = image::Delay::from_numer_denom_ms(seconds * 1000, 1);
        let px = image::RgbaImage::from_pixel(90, 60, red);
        let frame = image::Frame::from_parts(px, 0, 0, shown);
        to.encode_frame(frame).unwrap();
    }
    drop(to);
    root.write("media-pictures/a.gif", &gif);
    let (mut there, mut here) = both(&root, "a.gif");
    let start = Instant::now();
    let mut seen = vec![pixel(&there, 0, 0)];
    for i in 1..4 {
        // long after the picture before is over: the next one, and as long as it says
        let ahead = Duration::from_secs(100 * i);
        assert!(there.play(start + ahead) && here.play(start + ahead));
        assert_eq!(there.shown(), here.shown());
        seen.push(pixel(&there, 0, 0));
        let ends = there.wait(Duration::from_secs(999)) + start.elapsed();
        let wanted = ahead + Duration::from_secs(SECONDS[i as usize].into());
        assert_eq!(ends.as_secs_f32().round(), wanted.as_secs_f32(), "{i}");
    }
    seen.dedup();
    assert_eq!(seen.len(), 4, "{seen:?}");
}

/// A program in place of the helper: `script` for a shell.
fn instead(root: &Root, name: &str, script: &str) -> Reader {
    let path = root.0.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o700)).unwrap();
    Reader::apart(PathBuf::from(path))
}

#[test]
fn a_reader_that_breaks_off_costs_only_its_file() {
    let root = trip();
    root.picture("media-pictures/a.png", 40, 20, [200, 30, 30]);
    for script in ["kill -SEGV $$", "kill -KILL $$", "exit 0"] {
        let mut app = on(&root, "a.png", instead(&root, "reader", script));
        let failed = Shown::Failed(ReadError::BrokeOff);
        assert_eq!(wait(&mut app), failed, "{script}");
    }
}

/// A reader that writes on and on gets the memory it was given before it started, and no more. (It
/// is stopped a little above that here, for the day the memory would not stop it.)
#[test]
fn a_reader_that_writes_without_end_does_not_fill_the_memory() {
    let root = trip();
    root.picture("media-pictures/a.png", 40, 20, [200, 30, 30]);
    let said = root.0.join("size");
    let script = format!(
        "head -c 4 >/dev/null; ulimit -f 600000; cat /dev/zero; exec 3>&1\n\
         stat -L -c %s /proc/$$/fd/3 >'{}'",
        said.display()
    );
    let mut app = on(&root, "a.png", instead(&root, "reader", &script));
    assert_eq!(wait(&mut app), Shown::Failed(ReadError::BrokeOff));
    let size = std::fs::read_to_string(said).unwrap();
    assert_eq!(size.trim(), (MAX_PIXELS * 4).to_string());
}

/// A few bytes that claim to be the largest picture there may be. The helper has as much memory
/// here as the device's app has; it goes, and the window shows the next picture.
#[test]
fn a_file_that_asks_for_all_memory_does_not_take_the_window_with_it() {
    let root = Root::new();
    let mut greedy = file_of(&many_colours().to_rgba16().into(), image::ImageFormat::Png);
    // the head: 8000 × 8000 pixels of 16 bits a colour, and its checksum
    greedy[16..24].copy_from_slice(&[0, 0, 0x1F, 0x40, 0, 0, 0x1F, 0x40]);
    let sum = png_sum(&greedy[12..29]);
    greedy[29..33].copy_from_slice(&sum.to_be_bytes());
    root.write("media-pictures/a.png", &greedy);
    root.picture("media-pictures/b.png", 40, 20, [200, 30, 30]);
    let real = env!("CARGO_BIN_EXE_ultar-images");
    let script = format!("ulimit -v 500000; exec {real} \"$@\"");
    let mut app = on(&root, "a.png", instead(&root, "reader", &script));
    assert_eq!(wait(&mut app), Shown::Failed(ReadError::BrokeOff));
    app.command(Command::Next).unwrap();
    wait(&mut app);
    assert_eq!(size_of(&app), (40, 20));
}

/// The checksum of a piece of a PNG file.
fn png_sum(bytes: &[u8]) -> u32 {
    let mut sum = u32::MAX;
    for byte in bytes {
        sum ^= u32::from(*byte);
        for _ in 0..8 {
            let last = sum & 1;
            sum = sum >> 1 ^ (last * 0xEDB8_8320);
        }
    }
    !sum
}

/// A BMP file of one colour, packed in runs: half a megabyte becomes `width` × `height` pixels.
fn runs(width: u32, height: u32) -> Vec<u8> {
    let mut rows = Vec::new();
    for _ in 0..height {
        for from in (0..width).step_by(255) {
            rows.extend([(width - from).min(255) as u8, 1]);
        }
        rows.extend([0, 0]);
    }
    rows.extend([0, 1]);
    let palette = [0u8, 0, 0, 0, 30, 30, 200, 0];
    let begin = 14 + 40 + palette.len() as u32;
    let mut out = b"BM".to_vec();
    out.extend((begin + rows.len() as u32).to_le_bytes());
    out.extend([0; 4]);
    out.extend(begin.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend(width.to_le_bytes());
    out.extend(height.to_le_bytes());
    out.extend([1, 0, 8, 0]);
    out.extend(1u32.to_le_bytes());
    out.extend((rows.len() as u32).to_le_bytes());
    out.extend([0; 8]);
    out.extend(2u32.to_le_bytes());
    out.extend([0; 4]);
    out.extend(palette);
    out.extend(rows);
    out
}

/// The largest picture there may be, out of half a megabyte: it comes over whole, and when it
/// takes too long the window says so.
#[test]
fn the_largest_picture_comes_over_and_one_that_takes_too_long_is_given_up() {
    let root = Root::new();
    root.write("media-pictures/a.bmp", &runs(16_000, 4000));
    // (without optimization, on a busy machine it takes longer than a person would wait)
    let patient = apart().at_most(Reader::MOST * 2);
    let mut app = on(&root, "a.bmp", patient);
    wait(&mut app);
    assert_eq!(size_of(&app), (16_000, 4000));
    for (x, y) in [(0, 0), (15_999, 0), (8000, 2000), (0, 3999), (15_999, 3999)] {
        assert_eq!(pixel(&app, x, y), [200, 30, 30, 255], "{x} {y}");
    }
    drop(app);
    let short = apart().at_most(Duration::from_millis(100));
    let mut app = on(&root, "a.bmp", short);
    assert_eq!(wait(&mut app), Shown::Failed(ReadError::Endless));
}
