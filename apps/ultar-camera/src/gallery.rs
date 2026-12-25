//! The gallery: what the camera took, newest first – the photos of the folder `Kamera` in the
//! pictures and the videos of the folder `Kamera` in the videos – each with a small picture
//! (a photo itself, a video's first picture). A shot opens in the app for it: a photo in
//! Images, a video in Media (the launcher starts it with the file's `files://` address).
//! Only files the camera names (`.jpg`, `.avi`) count; a recording still being written
//! (`.part`) does not. What lies in these folders need not be the camera's: a process apart reads
//! it ([`Reader`]), and a file that breaks its reader has no small picture.

use crate::frame::Frame;
use crate::store::{Places, PHOTOS, VIDEOS};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime};
use ultar_apart::{picture, Limits, Lost, Origin, Warm};
use ultar_ui::widgets::Preview;

/// Most shots the gallery lists (the rest stays in Images and Media).
pub const MAX_SHOTS: usize = 60;
/// Longest edge of a small picture in pixels.
pub const THUMB_EDGE: u32 = 96;
/// Most bytes read of a file for its small picture (a photo of the camera is far smaller; a
/// video's first picture is at its start).
const MAX_READ: u64 = 8 << 20;
/// Longest work on one small picture: the window waits for it.
const MOST: Duration = Duration::from_secs(2);
/// Address space of the helper.
const SPACE: u64 = 384 << 20;

/// The program's helpers that read what lies in the gallery's folders.
pub static HELPER: Origin = Origin::new("--read-picture");

/// What a shot is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A photo (JPEG).
    Photo,
    /// A video (AVI, Motion JPEG).
    Video,
}

/// One thing the camera took.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shot {
    /// Where it is.
    pub path: PathBuf,
    /// Photo or video.
    pub kind: Kind,
    /// When it was last written.
    pub when: SystemTime,
}

impl Shot {
    /// The file's name.
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The address the launcher opens it by (`files://media-pictures/Kamera/<name>`).
    pub fn uri(&self) -> String {
        let (area, folder) = match self.kind {
            Kind::Photo => ("media-pictures", PHOTOS),
            Kind::Video => ("media-videos", VIDEOS),
        };
        format!("files://{area}/{}/{}", encode(folder), encode(&self.name()))
    }

    /// The app that shows it (launcher id).
    pub fn app(&self) -> &'static str {
        match self.kind {
            Kind::Photo => "images",
            Kind::Video => "media",
        }
    }
}

/// Percent-encodes a name for a `files://` address (letters, digits and `-._~` stay).
fn encode(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn kind_of(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Some(Kind::Photo),
        "avi" => Some(Kind::Video),
        _ => None,
    }
}

/// The shots in `places`, newest first, at most [`MAX_SHOTS`]. A missing folder has none.
pub fn list(places: &Places) -> Vec<Shot> {
    let mut shots = Vec::new();
    for dir in [places.photos.as_deref(), places.videos.as_deref()]
        .into_iter()
        .flatten()
    {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(kind) = kind_of(&path) else {
                continue;
            };
            // a regular file, not a link the camera did not make
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.file_type().is_file() {
                continue;
            }
            let when = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            shots.push(Shot { path, kind, when });
        }
    }
    // newest first; the names carry the moment, so equal times keep a stable order
    shots.sort_by(|a, b| b.when.cmp(&a.when).then_with(|| b.path.cmp(&a.path)));
    shots.truncate(MAX_SHOTS);
    shots
}

/// The first picture of a recording the camera wrote (`None`: not such a file).
pub fn first_picture(avi: &[u8]) -> Option<Vec<u8>> {
    // without sound, or with the sound's stream list before the pictures
    let at = |m: u32| {
        let m = m as usize;
        (avi.get(m..m + 4)? == b"movi" && avi.get(m + 4..m + 8)? == b"00dc").then_some(m)
    };
    let movi =
        at(crate::video::movi_start()).or_else(|| at(crate::video::movi_start_with_sound()))?;
    let len = u32::from_le_bytes(avi.get(movi + 8..movi + 12)?.try_into().ok()?) as usize;
    let jpeg = avi.get(movi + 12..movi + 12 + len)?;
    ultar_mjpeg::with_tables(jpeg)
}

/// Reads at most [`MAX_READ`] bytes of `path`.
fn head(path: &Path) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_READ)
        .read_to_end(&mut data)
        .ok()?;
    Some(data)
}

/// A small picture of `frame`, its longest edge at most `edge` pixels.
pub fn shrink(frame: &Frame, edge: u32) -> Option<Preview> {
    let scale = (edge as f32 / frame.w.max(frame.h) as f32).min(1.0);
    let w = ((frame.w as f32 * scale).round() as u32).max(1);
    let h = ((frame.h as f32 * scale).round() as u32).max(1);
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            // the middle of the source block (fast and good enough for a small picture)
            let sx = ((x as f32 + 0.5) / scale) as u32;
            let sy = ((y as f32 + 0.5) / scale) as u32;
            let [r, g, b] = frame.at(sx.min(frame.w - 1), sy.min(frame.h - 1));
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    Preview::new(w, h, rgba)
}

/// The helper: what the program does when it was started as one. A question is a byte (1: a
/// video) and the file, a video's from its start on.
pub fn serve() -> ExitCode {
    let limits = Limits {
        question: 1 + MAX_READ as usize,
        space: SPACE,
        time: MOST * 2,
    };
    let parts = |p: Preview| (p.width(), p.height(), p.rgba().to_vec());
    ultar_apart::serve(&limits, |question| picture::put(small(question).map(parts)))
}

/// The small picture asked for with `question`.
fn small(question: &[u8]) -> Option<Preview> {
    let (video, file) = question.split_first()?;
    let frame = if *video == 1 {
        Frame::from_jpeg(&first_picture(file)?)
    } else {
        Frame::from_jpeg(file)
    };
    shrink(&frame?, THUMB_EDGE)
}

/// Reads the small pictures, one after the other.
pub struct Reader {
    helper: Warm,
    /// What the next one may take. After one that takes longer it is half of that: a folder full
    /// of them holds the window no longer than two.
    most: Duration,
}

impl Default for Reader {
    fn default() -> Reader {
        Reader {
            helper: HELPER.warm(),
            most: MOST,
        }
    }
}

impl Reader {
    /// The small picture of `shot` (`None`: it cannot be read, is no picture, or ended its reader).
    pub fn thumb(&mut self, shot: &Shot) -> Option<Preview> {
        let file = head(&shot.path)?;
        let video = u8::from(shot.kind == Kind::Video);
        let question = [&[video], &file[..]].concat();
        let most = picture::longest((THUMB_EDGE * THUMB_EDGE) as usize, 4);
        match self.helper.ask(&question, most, self.most, &|| false) {
            Ok(answer) => {
                let (width, height, rgba) = picture::take(answer, 4)?;
                Preview::new(width, height, rgba)
            }
            // (a system that starts no second process has small pictures all the same)
            Err(Lost::Start) => small(&question),
            Err(lost) => {
                if lost == Lost::Slow {
                    self.most /= 2;
                }
                None
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn addresses_name_the_area_and_encode_the_name() {
        let shot = Shot {
            path: PathBuf::from("/areas/media-pictures/Kamera/Foto 1#.jpg"),
            kind: Kind::Photo,
            when: SystemTime::UNIX_EPOCH,
        };
        assert_eq!(shot.uri(), "files://media-pictures/Kamera/Foto%201%23.jpg");
        assert_eq!(shot.app(), "images");
        let video = Shot {
            path: PathBuf::from("/x/Video_2026.avi"),
            kind: Kind::Video,
            ..shot
        };
        assert_eq!(video.uri(), "files://media-videos/Kamera/Video_2026.avi");
        assert_eq!(video.app(), "media");
    }

    #[test]
    fn a_small_picture_keeps_the_shape() {
        let frame = Frame::new(640, 480, vec![200; 640 * 480 * 3]).unwrap();
        let p = shrink(&frame, THUMB_EDGE).unwrap();
        assert_eq!((p.width(), p.height()), (96, 72));
        assert_eq!(&p.rgba()[..4], &[200, 200, 200, 255]);
        let tiny = Frame::new(10, 20, vec![0; 600]).unwrap();
        let p = shrink(&tiny, THUMB_EDGE).unwrap();
        assert_eq!(
            (p.width(), p.height()),
            (10, 20),
            "never larger than the picture"
        );
    }

    #[test]
    fn only_finished_shots_count_newest_first() {
        let root =
            std::env::temp_dir().join(format!("ultar-camera-gallery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for area in ["media-pictures", "media-videos"] {
            std::fs::create_dir_all(root.join(area)).unwrap();
        }
        let places = Places::in_areas(&root);
        assert!(list(&places).is_empty(), "no folder yet: nothing");
        let photos = places.photos.clone().unwrap();
        let videos = places.videos.clone().unwrap();
        std::fs::create_dir_all(&photos).unwrap();
        std::fs::create_dir_all(&videos).unwrap();
        std::fs::write(photos.join("Foto_a.jpg"), b"x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(videos.join("Video_b.avi"), b"x").unwrap();
        std::fs::write(videos.join("Video_c.avi.part"), b"x").unwrap();
        std::fs::write(photos.join("notes.txt"), b"x").unwrap();
        std::fs::create_dir_all(photos.join("folder.jpg")).unwrap();
        let shots = list(&places);
        let names: Vec<_> = shots.iter().map(Shot::name).collect();
        assert_eq!(names, ["Video_b.avi", "Foto_a.jpg"]);
        assert_eq!(shots[0].kind, Kind::Video);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
