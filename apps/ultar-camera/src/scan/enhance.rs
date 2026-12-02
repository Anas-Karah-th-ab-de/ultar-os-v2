//! Cleaning a page: the paper becomes white and the writing dark, whatever the lamp did.

use crate::frame::{luma, Frame};

/// How a scanned page is stored.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tone {
    /// Colours kept, paper brightened.
    #[default]
    Color,
    /// Shades of gray, paper brightened.
    Gray,
    /// Black writing on white paper (text documents; smallest files).
    BlackWhite,
}

impl Tone {
    /// The tones in the order the window offers them.
    pub const ALL: [Tone; 3] = [Tone::Color, Tone::Gray, Tone::BlackWhite];
}

/// The brightness below which `share` of the pixels lie.
fn level(hist: &[u32; 256], total: u32, share: f32) -> u8 {
    let want = (total as f32 * share) as u32;
    let mut seen = 0;
    for (i, n) in hist.iter().enumerate() {
        seen += n;
        if seen >= want {
            return i as u8;
        }
    }
    255
}

/// Stretches the brightness so that the darkest writing is black and the paper white.
fn levels(frame: &Frame, gray: bool) -> Frame {
    let mut hist = [0u32; 256];
    for p in frame.rgb.chunks_exact(3) {
        hist[usize::from(luma(p))] += 1;
    }
    let total = frame.w * frame.h;
    let lo = f32::from(level(&hist, total, 0.02));
    // paper is the bulk of a page: what is brighter than most of it becomes white
    let hi = f32::from(level(&hist, total, 0.70)).max(lo + 16.0);
    let stretch = |v: u8| (((f32::from(v) - lo) / (hi - lo)).clamp(0.0, 1.0) * 255.0) as u8;
    let mut rgb = Vec::with_capacity(frame.rgb.len());
    for p in frame.rgb.chunks_exact(3) {
        if gray {
            let v = stretch(luma(p));
            rgb.extend_from_slice(&[v, v, v]);
        } else {
            rgb.extend_from_slice(&[stretch(p[0]), stretch(p[1]), stretch(p[2])]);
        }
    }
    Frame {
        w: frame.w,
        h: frame.h,
        rgb,
    }
}

/// Black and white by comparing every pixel with the mean brightness around it: a shadow
/// across the page does not turn into a black area.
fn black_white(frame: &Frame) -> Frame {
    let (w, h) = (frame.w as usize, frame.h as usize);
    let gray = frame.gray();
    // sums over the rectangle from the top left corner to every pixel
    let mut sums = vec![0u64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0u64;
        for x in 0..w {
            row += u64::from(gray[y * w + x]);
            sums[(y + 1) * (w + 1) + x + 1] = sums[y * (w + 1) + x + 1] + row;
        }
    }
    let half = (w.max(h) / 32).max(4);
    let mut rgb = Vec::with_capacity(frame.rgb.len());
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(half), (y + half + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(half), (x + half + 1).min(w));
            let sum = sums[y1 * (w + 1) + x1] + sums[y0 * (w + 1) + x0]
                - sums[y0 * (w + 1) + x1]
                - sums[y1 * (w + 1) + x0];
            let mean = sum / ((x1 - x0) * (y1 - y0)) as u64;
            // writing is clearly darker than the paper around it
            let dark = u64::from(gray[y * w + x]) * 100 < mean * 85;
            let v = if dark { 0 } else { 255 };
            rgb.extend_from_slice(&[v, v, v]);
        }
    }
    Frame {
        w: frame.w,
        h: frame.h,
        rgb,
    }
}

/// The page cleaned for `tone`.
pub fn enhance(frame: &Frame, tone: Tone) -> Frame {
    match tone {
        Tone::Color => levels(frame, false),
        Tone::Gray => levels(frame, true),
        Tone::BlackWhite => black_white(frame),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Grayish paper that gets darker towards one side (a shadow), with a line of writing.
    fn shaded() -> Frame {
        let (w, h) = (200u32, 100u32);
        let mut rgb = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let paper = 200 - (x * 80 / w) as u8;
                let v = if (40..44).contains(&y) && (20..180).contains(&x) {
                    paper / 3
                } else {
                    paper
                };
                rgb.extend_from_slice(&[v, v, v.saturating_sub(10)]);
            }
        }
        Frame::new(w, h, rgb).unwrap()
    }

    #[test]
    fn black_and_white_keeps_the_writing_and_loses_the_shadow() {
        let page = enhance(&shaded(), Tone::BlackWhite);
        assert_eq!(page.at(100, 42), [0, 0, 0], "writing");
        assert_eq!(page.at(170, 42), [0, 0, 0], "writing in the shadow");
        assert_eq!(page.at(10, 10), [255, 255, 255], "bright paper");
        assert_eq!(page.at(190, 90), [255, 255, 255], "paper in the shadow");
    }

    #[test]
    fn colour_and_gray_brighten_the_paper() {
        let color = enhance(&shaded(), Tone::Color);
        assert!(color.at(10, 10)[0] > 240, "paper is white");
        assert!(color.at(100, 42)[0] < 90, "writing stays dark");
        let gray = enhance(&shaded(), Tone::Gray);
        let p = gray.at(60, 80);
        assert!(p[0] == p[1] && p[1] == p[2]);
        assert_eq!(Tone::ALL.len(), 3);
    }
}
