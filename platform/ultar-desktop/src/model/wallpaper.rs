//! The person's own picture as the desktop background (`shell.wallpaper`,
//! `appearance.wallpaper.mode` = `custom`; OFFEN-PLAN 9.12). The shell decodes no picture file:
//! what comes in, and what lies beside the shell (`<state>/<person>/wallpaper.rgb`), is a size
//! and so many colours – whatever they are, they are only painted.

use super::history::{person_file, write_atomic};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use ultar_bus::messages::shell_wallpaper::{Wallpaper, PIXEL};

/// The file beside the shell.
const FILE: &str = "wallpaper.rgb";
/// How it begins; then width and height (four bytes each, the lowest first), then the rows.
const BEGINS: &[u8; 4] = b"UWP1";
/// Length of the beginning.
const HEAD: usize = 12;

/// A background: rows of red, green and blue.
#[derive(PartialEq, Eq)]
pub struct Picture {
    size: Wallpaper,
    rgb: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{})", self.size.width, self.size.height)
    }
}

/// Exactly `bytes` bytes from `from`, a file (in memory or on the disk): a pipe or a device,
/// on which one could wait for ever, is none, and neither is a file that holds less.
fn exactly(from: File, bytes: usize) -> Option<Vec<u8>> {
    let meta = from.metadata().ok()?;
    if !meta.is_file() || meta.len() < bytes as u64 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes);
    from.take(bytes as u64).read_to_end(&mut out).ok()?;
    (out.len() == bytes).then_some(out)
}

impl Picture {
    /// The picture of `size` whose pixels `from` holds, from its start.
    pub fn receive(size: Wallpaper, mut from: File) -> Option<Picture> {
        use std::io::Seek;
        from.rewind().ok()?;
        let rgb = exactly(from, size.bytes()?)?;
        Some(Picture { size, rgb })
    }

    /// The picture kept for `user` below `state`.
    pub fn load(state: Option<&Path>, user: &str) -> Option<Picture> {
        let mut file = File::open(person_file(state, user, FILE)?).ok()?;
        let mut head = [0; HEAD];
        file.read_exact(&mut head).ok()?;
        let number =
            |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let size = Wallpaper {
            width: number(4),
            height: number(8),
        };
        let rgb = exactly(file, size.bytes().filter(|_| head.starts_with(BEGINS))?)?;
        Some(Picture { size, rgb })
    }

    /// Keeps it for `user` below `state` in place of the one before. `false`: it could not.
    pub fn keep(&self, state: Option<&Path>, user: &str) -> bool {
        let Some(file) = person_file(state, user, FILE) else {
            return false;
        };
        let mut bytes = Vec::with_capacity(HEAD + self.rgb.len());
        bytes.extend_from_slice(BEGINS);
        bytes.extend(self.size.width.to_le_bytes());
        bytes.extend(self.size.height.to_le_bytes());
        bytes.extend_from_slice(&self.rgb);
        write_atomic(&file, bytes)
    }

    /// The picture as it fills a screen of `width` × `height` pixels (blue, green, red, and a
    /// byte without meaning): whole, or cut evenly at two sides when its proportion is another.
    pub fn cover(&self, width: u32, height: u32) -> Vec<u8> {
        let (pw, ph) = (u64::from(self.size.width), u64::from(self.size.height));
        let (w, h) = (u64::from(width.max(1)), u64::from(height.max(1)));
        // the part that is seen, in the picture's pixels
        let (seen_w, seen_h) = if pw * h > ph * w {
            ((ph * w / h).max(1), ph)
        } else {
            (pw, (pw * h / w).max(1))
        };
        let (left, top) = ((pw - seen_w) / 2, (ph - seen_h) / 2); // physical
        let columns: Vec<usize> = (0..w)
            .map(|x| (left + x * seen_w / w) as usize * PIXEL) // physical
            .collect();
        let long = pw as usize * PIXEL;
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h {
            let start = (top + y * seen_h / h) as usize * long;
            let row = &self.rgb[start..start + long];
            for at in &columns {
                out.extend_from_slice(&[row[at + 2], row[at + 1], row[*at], 0xFF]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> std::path::PathBuf {
        let name = format!("desk-wallpaper-{tag}-{}", std::process::id());
        let p = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// `width` × `height` pixels, each its own number in red.
    fn numbers(width: u32, height: u32) -> Picture {
        let rgb = (0..width * height).flat_map(|n| [n as u8, 7, 9]).collect();
        let size = Wallpaper { width, height };
        Picture { size, rgb }
    }

    fn reds(bgrx: &[u8]) -> Vec<u8> {
        bgrx.chunks_exact(4).map(|p| p[2]).collect()
    }

    #[test]
    fn it_is_kept_for_one_person_and_a_damaged_file_is_none() {
        let dir = dir("keep");
        let picture = numbers(5, 3);
        assert!(picture.keep(Some(&dir), "anas"));
        assert_eq!(Picture::load(Some(&dir), "anas").as_ref(), Some(&picture));
        assert_eq!(Picture::load(Some(&dir), "sara"), None);
        assert!(!picture.keep(Some(&dir), "../sara") && !picture.keep(None, "anas"));
        let file = dir.join("anas").join(FILE);
        let whole = std::fs::read(&file).unwrap();
        for bad in [
            whole[..whole.len() - 1].to_vec(),
            [b"PNG1", &whole[4..]].concat(),
            // a size far beyond what the file holds, and none at all
            [&BEGINS[..], &[0xFF; 8], &whole[HEAD..]].concat(),
            [&BEGINS[..], &[0; 8], &whole[HEAD..]].concat(),
            Vec::new(),
        ] {
            std::fs::write(&file, &bad).unwrap();
            assert_eq!(Picture::load(Some(&dir), "anas"), None);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_file_with_every_pixel_is_taken() {
        let dir = dir("receive");
        let path = dir.join("pixels");
        let picture = numbers(4, 2);
        std::fs::write(&path, &picture.rgb).unwrap();
        let open = || File::open(&path).unwrap();
        assert_eq!(Picture::receive(picture.size, open()), Some(numbers(4, 2)));
        let larger = Wallpaper {
            width: 4,
            height: 3,
        };
        assert_eq!(Picture::receive(larger, open()), None, "too few pixels");
        // a pipe nobody writes into: refused at once, not waited for
        let (reader, _writer) = std::io::pipe().unwrap();
        let pipe = File::from(std::os::fd::OwnedFd::from(reader));
        assert_eq!(Picture::receive(picture.size, pipe), None);
        assert_eq!(
            Picture::receive(picture.size, File::open("/dev/zero").unwrap()),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn it_fills_every_screen_and_loses_the_same_at_both_sides() {
        let p = numbers(4, 2);
        assert_eq!(reds(&p.cover(4, 2)), [0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(&p.cover(4, 2)[..4], [9, 7, 0, 0xFF]);
        // a square screen shows the middle
        assert_eq!(reds(&p.cover(2, 2)), [1, 2, 5, 6]);
        // a broad one the middle rows
        let tall = numbers(2, 4);
        assert_eq!(reds(&tall.cover(2, 2)), [2, 3, 4, 5]);
        // twice as large
        assert_eq!(reds(&p.cover(8, 4))[..8], [0, 0, 1, 1, 2, 2, 3, 3]);
        assert_eq!(p.cover(1, 900).len(), 900 * 4);
    }
}
