//! The frame buffer of a tab: shared memory the browser reads by rows. WebKit paints BGRA, which
//! is what the browser shows, so rows are copied as they are. Only rows that differ from the
//! last picture are written and reported as damage; the shared memory itself is the record of
//! the last picture.

use crate::engine::Picture;
use std::os::fd::BorrowedFd;
use ultar_hal_gfx::shm::SharedBuffer;
use ultar_web::engine::remote::MAX_BUFFER;
use ultar_web::engine::FrameDamage;
use ultar_web::ipc::MAX_SIDE;

/// The shared memory of one tab at one size.
pub struct FrameBuffer {
    shared: SharedBuffer,
    width: u32,
    height: u32,
    /// One row of the picture being taken: copied out of WebKit's memory, then compared.
    row: Vec<u8>,
}

impl FrameBuffer {
    /// A buffer of `width × height` pixels (4 bytes each, rows without padding); `None` for a
    /// size the browser would refuse or the system does not give.
    pub fn new(width: u32, height: u32) -> Option<FrameBuffer> {
        let size = u64::from(width) * u64::from(height) * 4;
        let fits = (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height);
        if !fits || size > MAX_BUFFER {
            return None;
        }
        let shared = SharedBuffer::create(usize::try_from(size).ok()?).ok()?;
        Some(FrameBuffer {
            shared,
            width,
            height,
            row: vec![0; width as usize * 4],
        })
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Bytes per row.
    pub fn stride(&self) -> u32 {
        self.width * 4
    }

    /// The descriptor to pass to the browser.
    pub fn fd(&self) -> BorrowedFd<'_> {
        self.shared.fd()
    }

    /// Takes a picture of the same size and writes the rows that changed. Gives the changed
    /// band, `None` when nothing changed or the picture does not fit the buffer. `whole` is for
    /// the first picture of a buffer: the browser's copy is new, so every row counts as
    /// changed, even one that equals the empty memory.
    pub fn update(&mut self, picture: &impl Picture, whole: bool) -> Option<FrameDamage> {
        let (len, rows) = (self.row.len(), self.height);
        // the last row is there: every row before it is
        let fits = picture.width() == self.width
            && picture.height() == rows
            && picture.copy_row(rows - 1, &mut self.row);
        if !fits {
            return None;
        }
        let shared = self.shared.bytes_mut();
        let (mut first, mut last) = (None, 0);
        for y in 0..rows {
            if !picture.copy_row(y, &mut self.row) {
                break;
            }
            let at = y as usize * len;
            let old = &mut shared[at..at + len];
            if *old != self.row[..] {
                old.copy_from_slice(&self.row);
                first.get_or_insert(y);
                last = y;
            }
        }
        if whole {
            (first, last) = (Some(0), rows - 1);
        }
        first.map(|y0| FrameDamage {
            x0: 0,
            y0,
            x1: self.width,
            y1: last + 1,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::fake::Shot;
    use std::fs::File;
    use std::os::unix::fs::FileExt;

    fn picture(pixels: &[u8], width: u32, height: u32, stride: usize) -> Shot {
        Shot {
            pixels: pixels.to_vec(),
            width,
            height,
            stride,
        }
    }

    #[test]
    fn only_changed_rows_are_written_and_reported() {
        let mut fb = FrameBuffer::new(2, 3).unwrap();
        // rows of 12 bytes: 8 of pixels and 4 of padding the buffer must not copy
        let mut pic = vec![7u8; 3 * 12];
        let d = fb.update(&picture(&pic, 2, 3, 12), true).unwrap();
        assert_eq!(
            (d.x0, d.y0, d.x1, d.y1),
            (0, 0, 2, 3),
            "the first picture fills the buffer"
        );
        pic[12..16].copy_from_slice(&[10, 20, 30, 255]); // row 1, pixel 0
        pic[8] = 99; // padding of row 0: no change of the picture
        let d = fb.update(&picture(&pic, 2, 3, 12), false).unwrap();
        assert_eq!((d.y0, d.y1), (1, 2));
        assert!(
            fb.update(&picture(&pic, 2, 3, 12), false).is_none(),
            "same picture again"
        );
        // what the browser reads: the rows without padding, the bytes as WebKit painted them
        let file = File::from(fb.fd().try_clone_to_owned().unwrap());
        let mut back = [0u8; 24];
        file.read_exact_at(&mut back, 0).unwrap();
        assert_eq!(&back[8..12], &[10, 20, 30, 255]);
        assert_eq!(&back[..8], &[7; 8]);
        assert_eq!(file.metadata().unwrap().len(), 24);
    }

    #[test]
    fn the_first_picture_counts_whole_even_when_it_equals_the_empty_memory() {
        let mut fb = FrameBuffer::new(2, 2).unwrap();
        let empty = vec![0u8; 16];
        let d = fb.update(&picture(&empty, 2, 2, 8), true).unwrap();
        assert_eq!((d.x0, d.y0, d.x1, d.y1), (0, 0, 2, 2));
        assert!(fb.update(&picture(&empty, 2, 2, 8), false).is_none());
    }

    #[test]
    fn a_picture_that_does_not_fit_is_refused() {
        let mut fb = FrameBuffer::new(4, 2).unwrap();
        let pic = vec![1u8; 4 * 2 * 4];
        assert!(
            fb.update(&picture(&pic, 4, 3, 16), true).is_none(),
            "another height"
        );
        assert!(
            fb.update(&picture(&pic, 4, 2, 12), true).is_none(),
            "rows shorter than the width"
        );
        assert!(
            fb.update(&picture(&pic[..31], 4, 2, 16), true).is_none(),
            "one byte missing"
        );
        assert!(fb.update(&picture(&pic, 4, 2, 16), false).is_some());
    }

    #[test]
    fn sizes_the_browser_would_refuse_get_no_buffer() {
        assert!(FrameBuffer::new(0, 10).is_none());
        assert!(FrameBuffer::new(10, 0).is_none());
        assert!(FrameBuffer::new(MAX_SIDE + 1, 1).is_none());
        assert!(
            FrameBuffer::new(MAX_SIDE, MAX_SIDE).is_none(),
            "above the byte limit"
        );
    }
}
