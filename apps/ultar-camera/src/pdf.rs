//! Scanned pages as one PDF file: every page is its JPEG picture, filling an A4 sheet (upright
//! or lying, as the page is) with a small margin. Written by hand - a catalog, the page list,
//! and per page the page, its drawing command and its picture.

/// A scanned page as it goes into the file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    /// Width of the picture in pixels.
    pub w: u32,
    /// Height of the picture in pixels.
    pub h: u32,
    /// The picture as JPEG.
    pub jpeg: Vec<u8>,
    /// Whether the JPEG holds brightness only.
    pub gray: bool,
}

/// A4 in points (1/72 inch): short and long side.
const A4: (f32, f32) = (595.0, 842.0);
/// Margin around the picture in points.
const MARGIN: f32 = 18.0;

/// Collects the objects and remembers where each starts.
struct Writer {
    out: Vec<u8>,
    offsets: Vec<usize>,
}

impl Writer {
    fn object(&mut self, body: &[u8]) {
        self.offsets.push(self.out.len());
        let head = format!("{} 0 obj\n", self.offsets.len());
        self.out.extend_from_slice(head.as_bytes());
        self.out.extend_from_slice(body);
        self.out.extend_from_slice(b"\nendobj\n");
    }

    fn stream(&mut self, dict: &str, data: &[u8]) {
        let mut body = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        self.object(&body);
    }
}

/// The sheet (width, height) and the picture's place on it (x, y, width, height), in points.
fn place(page: &Page) -> ((f32, f32), (f32, f32, f32, f32)) {
    let sheet = if page.w > page.h { (A4.1, A4.0) } else { A4 };
    let room = (sheet.0 - 2.0 * MARGIN, sheet.1 - 2.0 * MARGIN);
    let scale = (room.0 / page.w.max(1) as f32).min(room.1 / page.h.max(1) as f32);
    let (w, h) = (page.w as f32 * scale, page.h as f32 * scale);
    (sheet, ((sheet.0 - w) / 2.0, (sheet.1 - h) / 2.0, w, h))
}

/// The PDF file of `pages` (at least one; `None` for none).
pub fn write(pages: &[Page]) -> Option<Vec<u8>> {
    if pages.is_empty() {
        return None;
    }
    let mut w = Writer {
        out: b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec(),
        offsets: Vec::new(),
    };
    // objects: 1 catalog, 2 page list, then per page: page, drawing, picture
    w.object(b"<< /Type /Catalog /Pages 2 0 R >>");
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + i * 3))
        .collect();
    let list = format!(
        "<< /Type /Pages /Count {} /Kids [{}] >>",
        pages.len(),
        kids.join(" ")
    );
    w.object(list.as_bytes());
    for (i, page) in pages.iter().enumerate() {
        let first = 3 + i * 3;
        let (sheet, (x, y, pw, ph)) = place(page);
        let dict = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.0} {:.0}] /Contents {} 0 R \
             /Resources << /XObject << /P {} 0 R >> >> >>",
            sheet.0,
            sheet.1,
            first + 1,
            first + 2
        );
        w.object(dict.as_bytes());
        let draw = format!("q {pw:.2} 0 0 {ph:.2} {x:.2} {y:.2} cm /P Do Q");
        w.stream("", draw.as_bytes());
        let space = if page.gray {
            "/DeviceGray"
        } else {
            "/DeviceRGB"
        };
        let image = format!(
            "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {space} \
             /BitsPerComponent 8 /Filter /DCTDecode",
            page.w, page.h
        );
        w.stream(&image, &page.jpeg);
    }
    let xref = w.out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", w.offsets.len() + 1);
    for at in &w.offsets {
        tail += &format!("{at:010} 00000 n \n");
    }
    tail += &format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        w.offsets.len() + 1
    );
    w.out.extend_from_slice(tail.as_bytes());
    Some(w.out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn page(w: u32, h: u32) -> Page {
        Page {
            w,
            h,
            jpeg: vec![0xFF, 0xD8, 1, 2, 3, 0xFF, 0xD9],
            gray: w > h,
        }
    }

    fn find(data: &[u8], what: &[u8]) -> Option<usize> {
        data.windows(what.len()).position(|w| w == what)
    }

    #[test]
    fn every_object_starts_where_the_table_says() {
        let pdf = write(&[page(1000, 1400), page(1400, 1000)]).unwrap();
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&pdf).into_owned();
        assert!(text.contains("/Count 2") && text.contains("/Kids [3 0 R 6 0 R]"));
        assert!(text.contains("/MediaBox [0 0 595 842]"), "upright sheet");
        assert!(text.contains("/MediaBox [0 0 842 595]"), "lying sheet");
        assert!(text.contains("/DeviceGray") && text.contains("/DeviceRGB"));
        let xref = find(&pdf, b"\nxref\n").unwrap() + 1;
        let said: usize = text[text.rfind("startxref\n").unwrap() + 10..]
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(said, xref);
        // counted in the file's bytes (the text above replaced the binary marker of the header)
        let table = String::from_utf8_lossy(&pdf[xref..]).into_owned();
        for (n, line) in table.lines().skip(3).take(8).enumerate() {
            let at: usize = line[..10].parse().unwrap();
            let head = format!("{} 0 obj\n", n + 1);
            assert!(pdf[at..].starts_with(head.as_bytes()), "object {}", n + 1);
        }
        assert!(write(&[]).is_none());
    }

    #[test]
    fn the_picture_fills_the_sheet_inside_the_margin() {
        let (sheet, (x, y, w, h)) = place(&page(1000, 2000));
        assert_eq!(sheet, A4);
        assert!((h - (A4.1 - 2.0 * MARGIN)).abs() < 0.01);
        assert!((w - h / 2.0).abs() < 0.01 && x > MARGIN && (y - MARGIN).abs() < 0.01);
    }
}
