//! The symbols of the apps as raw pixels for the surfaces of the system
//! (`messages/foreign_symbol.rs`): the picture an app brought is decoded here once, bounded in
//! bytes and pixels, and made small; the shell never decodes a foreign file. A drawing (`.svg`)
//! or a damaged picture has none, its app then shows the sign of the system it comes from.
//!
//! A process apart decodes (`ultar-apart`): the service looks at the pictures at every start, one
//! that breaks its reader would end it each time, and no app of another system would open again.

use crate::state::AppRecord;
use std::fs::{File, Permissions};
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime};
use ultar_apart::{Limits, Lost, Origin, Warm};
use ultar_bus::messages::foreign_symbol::{decode, encode, EXTENSION, MAX_BYTES, MAX_EDGE};

/// Largest picture file read.
const MAX_FILE: u64 = 1 << 20;
/// Longest edge of a picture that is decoded.
const MAX_SOURCE_EDGE: u32 = 1024;
/// Most bytes the decoder may take.
const MAX_DECODED: usize = 16 << 20;
/// Longest work on one picture: the service waits for it.
const MOST: Duration = Duration::from_secs(2);
/// Address space of the helper.
const SPACE: u64 = 256 << 20;

/// The service's helpers that read the pictures.
pub static HELPER: Origin = Origin::new("--read-picture");

/// The helper: what the program does when it was started as one. A question is a picture file, its
/// answer the raw symbol (nothing: it has none).
pub fn serve() -> ExitCode {
    let limits = Limits {
        question: MAX_FILE as usize,
        space: SPACE,
        time: MOST * 2,
    };
    ultar_apart::serve(&limits, |file| symbol(file).unwrap_or_default())
}

/// Where the raw symbol of the picture `icon` is.
pub fn beside(icon: &Path) -> PathBuf {
    icon.with_extension(EXTENSION)
}

/// Makes the raw symbols that are missing or older than the app's picture (a new app, a new
/// version, an app from before there were any); the number made.
pub fn refresh(apps: &[AppRecord]) -> usize {
    let mut reader = HELPER.warm();
    let with = apps.iter().filter(|a| !a.icon.is_empty());
    let made = with.filter(|a| make(Path::new(&a.icon), &mut reader).is_some());
    made.count()
}

/// Removes the picture `icon` of an app and its raw symbol.
pub fn remove(icon: &Path) {
    let _ = std::fs::remove_file(icon);
    let _ = std::fs::remove_file(beside(icon));
}

fn changed(path: &Path) -> Option<SystemTime> {
    std::fs::symlink_metadata(path).ok()?.modified().ok()
}

fn make(icon: &Path, reader: &mut Warm) -> Option<()> {
    let target = beside(icon);
    let source = changed(icon)?;
    if changed(&target).is_some_and(|made| made >= source) {
        return None;
    }
    let mut picture = Vec::new();
    let file = File::open(icon).ok()?;
    file.take(MAX_FILE).read_to_end(&mut picture).ok()?;
    let raw = match reader.ask(&picture, MAX_BYTES, MOST, &|| false) {
        Ok(raw) => raw,
        // (a system that starts no second process has symbols all the same)
        Err(Lost::Start) => symbol(&picture)?,
        Err(_) => return None,
    };
    decode(&raw)?;
    let tmp = target.with_extension("part");
    let written = std::fs::write(&tmp, raw)
        // readable by the surfaces (the service's umask is strict)
        .and_then(|()| std::fs::set_permissions(&tmp, Permissions::from_mode(0o644)))
        .and_then(|()| std::fs::rename(&tmp, &target));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written.ok()
}

/// The raw symbol of the picture in `file`.
fn symbol(file: &[u8]) -> Option<Vec<u8>> {
    let (width, height, rgba) = read(file)?;
    let (w, h, small) = shrink(&rgba, width, height);
    encode(w, h, &small)
}

/// The pixels of the PNG `file` as straight-alpha RGBA.
fn read(file: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let limits = png::Limits { bytes: MAX_DECODED };
    let mut decoder = png::Decoder::new_with_limits(file, limits);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = reader.info().size();
    let fits = |edge: u32| (1..=MAX_SOURCE_EDGE).contains(&edge);
    if !fits(width) || !fits(height) {
        return None;
    }
    let mut data = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut data).ok()?;
    data.truncate(frame.buffer_size());
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => data,
        png::ColorType::Rgb => (data.chunks_exact(3))
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => (data.chunks_exact(2))
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|v| [*v, *v, *v, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    (rgba.len() == width as usize * height as usize * 4).then_some((width, height, rgba))
}

/// The picture at most [`MAX_EDGE`] pixels a side: every pixel is the mean of those it covers,
/// weighted by their opacity.
fn shrink(rgba: &[u8], width: u32, height: u32) -> (u16, u16, Vec<u8>) {
    let most = u32::from(MAX_EDGE);
    let long = width.max(height).max(1);
    let edge = |of: u32| {
        let small = if long <= most { of } else { of * most / long };
        small.clamp(1, most)
    };
    let (w, h) = (edge(width), edge(height));
    let span = |at: u32, of: u32, from: u32| {
        let start = at * from / of;
        start..((at + 1) * from / of).max(start + 1)
    };
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut count) = ([0u64; 4], 0u64);
            for sy in span(y, h, height) {
                for sx in span(x, w, width) {
                    let at = (sy as usize * width as usize + sx as usize) * 4;
                    let alpha = u64::from(rgba[at + 3]);
                    for (s, v) in sum.iter_mut().zip(&rgba[at..at + 3]) {
                        *s += u64::from(*v) * alpha;
                    }
                    sum[3] += alpha;
                    count += 1;
                }
            }
            let weight = sum[3].max(1);
            let mean = [
                sum[0] / weight,
                sum[1] / weight,
                sum[2] / weight,
                sum[3] / count,
            ];
            out.extend(mean.map(|v| v as u8));
        }
    }
    (w as u16, h as u16, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("uforeign-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn png(path: &Path, edge: u32, color: png::ColorType, data: &[u8]) {
        let mut encoder = png::Encoder::new(File::create(path).unwrap(), edge, edge);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
    }

    fn app(id: &str, icon: &Path) -> AppRecord {
        let mut app: AppRecord = toml::from_str(
            "id = \"\"\nname = \"X\"\nnames = []\nsource = \"exe\"\npackage = \"x\"\nentry = \"x\"\n\
             version = \"1\"\nicon = \"\"\nexec = \"/x\"\nargs = []\nnetwork = false\nlan = false\n\
             folders = []\n",
        )
        .unwrap();
        (app.id, app.icon) = (id.into(), icon.to_string_lossy().into_owned());
        app
    }

    #[test]
    fn a_picture_becomes_small_raw_pixels_once_and_again_when_it_changes() {
        let dir = area("symbol");
        let icon = dir.join("foreign.exe-x.png");
        // 256 pixels a side, the left half red, the right half clear
        let row: Vec<u8> = (0..256u32)
            .flat_map(|x| {
                if x < 128 {
                    [200, 0, 0, 255]
                } else {
                    [9, 9, 9, 0]
                }
            })
            .collect();
        png(&icon, 256, png::ColorType::Rgba, &row.repeat(256));
        let apps = [app("foreign.exe-x", &icon)];
        assert_eq!(refresh(&apps), 1);
        let file = std::fs::read(beside(&icon)).unwrap();
        let (w, h, rgba) = decode(&file).unwrap();
        assert_eq!((w, h), (MAX_EDGE, MAX_EDGE));
        assert_eq!(rgba[..4], [200, 0, 0, 255]);
        assert_eq!(rgba[rgba.len() - 1], 0, "clear stays clear");
        let mode = std::fs::metadata(beside(&icon))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o644);
        assert_eq!(refresh(&apps), 0, "made once");
        // a new version brings another picture, grey and small
        std::thread::sleep(std::time::Duration::from_millis(20));
        png(&icon, 2, png::ColorType::Grayscale, &[7, 8, 9, 10]);
        assert_eq!(refresh(&apps), 1);
        let file = std::fs::read(beside(&icon)).unwrap();
        assert_eq!(decode(&file).unwrap().2[..8], [7, 7, 7, 255, 8, 8, 8, 255]);
        remove(&icon);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_damaged_huge_or_drawn_picture_has_no_symbol() {
        let dir = area("nosymbol");
        let damaged = dir.join("a.png");
        std::fs::write(&damaged, b"\x89PNG\r\n\x1a\nnothing").unwrap();
        let huge = dir.join("b.png");
        png(
            &huge,
            1025,
            png::ColorType::Grayscale,
            &vec![0; 1025 * 1025],
        );
        let drawn = dir.join("c.svg");
        std::fs::write(&drawn, b"<svg/>").unwrap();
        let missing = dir.join("d.png");
        let apps = [&damaged, &huge, &drawn, &missing].map(|p| app("foreign.x", p));
        assert_eq!(refresh(&apps), 0);
        assert!(apps.iter().all(|a| !beside(Path::new(&a.icon)).exists()));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
