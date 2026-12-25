//! A picture on paper (OFFEN-PLAN 11.20, `docs/archiv/integration/ultar-print.md`): one page, upright
//! or lying as the picture is, as large as the page allows – a small picture stays small
//! instead of showing its pixels. What shines through is white, as the paper.

use crate::change;
use crate::decode::Picture;
use std::io;
use ultar_office::pdfout::Pdf;
use ultar_printing::text::A4;

/// Paper kept free on all sides.
const MARGIN: f32 = 36.0;
/// Points on paper of one picture pixel, at most (96 pixels per inch).
const LARGEST: f32 = 0.75;
/// Pixels per inch a printer gets, at most.
const DPI: f32 = 300.0;
/// Pictures up to this many pixels go as they are, larger ones as JPEG.
const EXACT: u64 = 1_000_000;

/// The picture at `w` × `h` on white.
fn on_paper(picture: &Picture, w: u32, h: u32) -> image::RgbImage {
    let small = change::smaller(picture, w, h);
    image::RgbImage::from_fn(small.width, small.height, |x, y| {
        let [r, g, b, a] = small.pixel(x, y).map(u32::from);
        image::Rgb([r, g, b].map(|c| ((c * a + 255 * (255 - a)) / 255) as u8))
    })
}

/// Where the picture stands on the page, and its page.
fn place(size: (u32, u32)) -> ((f32, f32), [f32; 4]) {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let page = if w > h { (A4.1, A4.0) } else { A4 };
    let room = (page.0 - 2.0 * MARGIN, page.1 - 2.0 * MARGIN);
    let scale = (room.0 / w).min(room.1 / h).min(LARGEST);
    let (w, h) = (w * scale, h * scale);
    (page, [(page.0 - w) / 2.0, (page.1 - h) / 2.0, w, h])
}

/// `picture`, turned by `turn` quarter turns, as a PDF of one page called `title`.
pub fn pdf(picture: &Picture, turn: u8, title: &str) -> io::Result<Vec<u8>> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let picture = change::turned(picture, turn);
    let (page, [x, y, w, h]) = place((picture.width, picture.height));
    // no finer than the printer draws
    let fine = |points: f32, own: u32| ((points / 72.0 * DPI).ceil() as u32).clamp(1, own);
    let (pw, ph) = (fine(w, picture.width), fine(h, picture.height));
    let rgb = on_paper(&picture, pw, ph);
    let mut pdf = Pdf::new();
    pdf.set_title(title);
    let image = if u64::from(pw) * u64::from(ph) <= EXACT {
        pdf.add_rgb(pw, ph, rgb.into_raw())
    } else {
        let mut jpeg = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92);
        rgb.write_with_encoder(encoder).map_err(|_| bad())?;
        pdf.add_jpeg(&jpeg)
    };
    let image = image.map_err(|_| bad())?;
    let n = pdf.add_page(page.0, page.1);
    pdf.page(n).ok_or_else(bad)?.image(image, x, y, w, h);
    Ok(pdf.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparency_becomes_paper() {
        let clear = Picture::new(8, 8, [0u8, 0, 0, 0].repeat(64)).unwrap();
        let rgb = on_paper(&clear, 8, 8);
        assert!(rgb.pixels().all(|p| p.0 == [255; 3]));
    }
    use ultar_office::pdf::PdfDoc;

    fn picture(w: u32, h: u32) -> Picture {
        // the first quarter red, the rest shines through
        let px = |i: u32| {
            if i % w < w / 2 && i / w < h / 2 {
                [200, 0, 0, 255]
            } else {
                [0, 0, 0, 0]
            }
        };
        Picture::new(w, h, (0..w * h).flat_map(px).collect()).unwrap()
    }

    #[test]
    fn the_page_lies_or_stands_as_the_picture_and_small_ones_stay_small() {
        let (page, at) = place((4000, 3000));
        assert_eq!(page, (A4.1, A4.0));
        assert!(
            (at[3] - (A4.0 - 2.0 * MARGIN)).abs() < 0.1,
            "as large as the page allows"
        );
        assert_eq!(place((3000, 4000)).0, A4);
        let (_, at) = place((64, 64));
        assert_eq!((at[2], at[3]), (48.0, 48.0));
    }

    #[test]
    fn the_picture_is_printed_as_it_is_turned_on_white() {
        for (w, h) in [(300, 200), (2400, 1600)] {
            let doc = PdfDoc::open(pdf(&picture(w, h), 1, "x").unwrap()).unwrap();
            assert_eq!(
                (doc.pages(), doc.page_size(0)),
                (1, A4),
                "turned: it stands"
            );
            let (pw, _, px) = doc.render_print(0, 72, true).unwrap();
            let at = |x: f32, y: f32| {
                let i = (y as usize * pw as usize + x as usize) * 3;
                [px[i], px[i + 1], px[i + 2]]
            };
            let (_, [x, y, w, h]) = place((h, w));
            // a quarter turn takes the first corner to the end of the first line
            let red = at(x + w * 0.75, y + h * 0.25);
            assert!(red[0] > 150 && red[1] < 60, "{red:?}");
            for (u, v) in [(0.25, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let white = at(x + w * u, y + h * v);
                assert!(white.iter().all(|c| *c > 240), "{white:?}");
            }
        }
    }
}
