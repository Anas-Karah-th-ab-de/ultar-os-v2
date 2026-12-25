//! PDF lesen: Seiten rendern (hayro, reines Rust auf der CPU), Text herausziehen, suchen, Metadaten.
//! Arabischer Text: Präsentationsformen werden auf Grundbuchstaben zurückgeführt, Zeilen mit
//! überwiegend arabischer Schrift von rechts nach links gelesen.

use crate::pdf_text::{arrange, layout, TextDev, G};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{interpret_page, Context, InterpreterCache, InterpreterSettings};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::Rect;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};
use std::sync::Arc;

pub use crate::pdf_text::normalize;

pub struct PdfDoc {
    pdf: Pdf,
}

/// The bytes of a file wherever they lie: in memory of one's own, or in memory shared with
/// another process.
pub trait Whole: AsRef<[u8]> + Send + Sync + 'static {}

impl<T: AsRef<[u8]> + Send + Sync + 'static> Whole for T {}

/// Gerenderte Seite: RGBA (deckend, weißer Hintergrund)
pub struct PageImage {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct PdfInfo {
    pub pages: usize,
    pub title: String,
    pub author: String,
    /// Seitengröße der ersten Seite in Punkt (1/72 Zoll)
    pub size_pt: (f32, f32),
}

/// Warum eine PDF nicht geöffnet werden konnte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OpenError {
    /// Verschlüsselt: es fehlt das Kennwort (oder es war falsch).
    Password,
    /// Beschädigt oder kein lesbares PDF.
    Damaged,
    /// Verschlüsselt mit einem Verfahren, das hayro nicht entschlüsseln kann.
    Unsupported,
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            OpenError::Password => "password required",
            OpenError::Damaged => "damaged pdf",
            OpenError::Unsupported => "unsupported encryption",
        })
    }
}

fn open_error(e: hayro::hayro_syntax::LoadPdfError) -> OpenError {
    use hayro::hayro_syntax::{DecryptionError, LoadPdfError};
    match e {
        LoadPdfError::Decryption(DecryptionError::PasswordProtected) => OpenError::Password,
        LoadPdfError::Decryption(DecryptionError::UnsupportedAlgorithm) => OpenError::Unsupported,
        LoadPdfError::Decryption(_) | LoadPdfError::Invalid => OpenError::Damaged,
    }
}

/// Ein Eintrag der Gliederung (Lesezeichen): Zielseite (ab 0), Titel, Tiefe (0 = oberste Ebene).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OutlineItem {
    pub page: usize,
    pub title: String,
    pub level: u8,
}

/// Ein Lesezeichen, wie es in der Datei steht.
pub(crate) struct Bookmark {
    pub id: hayro::hayro_syntax::object::ObjectIdentifier,
    /// Zielseite ab 0; `None`: das Ziel steht nicht im Lesezeichen selbst.
    pub page: Option<usize>,
    pub title: String,
    pub level: u8,
}

/// Ein Wort einer Seite mit seinem Rahmen in PDF-Punkten (Ursprung unten links, y nach oben).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Word {
    pub text: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// Eine Zeile in Lesereihenfolge mit ihren Wörtern (Rahmen in PDF-Punkten, y nach oben).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Line {
    pub text: String,
    pub words: Vec<Word>,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

fn lossy(b: &Option<Box<[u8]>>) -> String {
    match b {
        None => String::new(),
        Some(v) => bytes_text(v),
    }
}

impl PdfDoc {
    pub fn open(bytes: Vec<u8>) -> Result<Self, String> {
        Self::open_with_password(bytes, "")
    }

    pub fn open_with_password(bytes: Vec<u8>, pw: &str) -> Result<Self, String> {
        Self::open_with_password_kind(bytes, pw).map_err(|e| e.to_string())
    }

    /// Öffnet ohne Kennwort und meldet sauber, ob ein Kennwort fehlt oder die Datei kaputt ist.
    pub fn open_kind(bytes: Vec<u8>) -> Result<Self, OpenError> {
        Self::open_whole(Arc::new(bytes), "")
    }

    /// Öffnet mit Kennwort (leeres Kennwort = wie [`Self::open_kind`]).
    pub fn open_with_password_kind(bytes: Vec<u8>, pw: &str) -> Result<Self, OpenError> {
        Self::open_whole(Arc::new(bytes), pw)
    }

    /// Opens the file `bytes` where it lies, with the password `pw` (empty: without one).
    pub fn open_whole<B: Whole>(bytes: Arc<B>, pw: &str) -> Result<Self, OpenError> {
        let pdf = Pdf::new_with_password(bytes, pw);
        pdf.map(|pdf| PdfDoc { pdf }).map_err(open_error)
    }

    /// Seite i mit fester Skalierung `scale` (Punkte → Pixel) rendern; beide Achsen gleich.
    pub fn render_at(&self, i: usize, scale: f32) -> Option<PageImage> {
        self.render_limited(i, scale, 40_000_000.0)
    }

    /// Wie [`Self::render_at`], aber das Bild hat höchstens `max_pixels` Pixel (der Maßstab wird
    /// dafür verkleinert; der Aufrufer zeichnet das Bild dann auf die gewünschte Größe).
    pub fn render_limited(&self, i: usize, scale: f32, max_pixels: f32) -> Option<PageImage> {
        let page = self.pdf.pages().get(i)?;
        let (pw, ph) = page.render_dimensions();
        let s = scale
            .max(0.02)
            .min((max_pixels / (pw * ph).max(1.0)).sqrt());
        let pm = Self::pixmap(page, s);
        let (w, h) = (pm.width() as u32, pm.height() as u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for p in pm.data() {
            rgba.extend_from_slice(&[p.r, p.g, p.b, 255]);
        }
        Some(PageImage { w, h, rgba })
    }

    /// The part `(x, y, w, h)` (pixels from the upper left, at most 4096 each way) of page `i`
    /// drawn at `scale`: what a strong zoom shows of it.
    pub fn render_part(
        &self,
        i: usize,
        scale: f32,
        (x, y, w, h): (u32, u32, u32, u32),
    ) -> Option<PageImage> {
        use hayro::kurbo::Affine;
        use hayro::vello_cpu::{RasterizerSettings, RenderContext, Resources, TargetInit};
        const MOST: u32 = 4096;
        let page = self.pdf.pages().get(i)?;
        if w == 0 || h == 0 || w > MOST || h > MOST || !(0.02..=64.0).contains(&scale) {
            return None;
        }
        let mut ctx = RenderContext::new(w as u16, h as u16);
        let place = Affine::translate((-f64::from(x), -f64::from(y)))
            * Affine::scale(f64::from(scale))
            * page.initial_transform(true).to_kurbo();
        hayro::render_into(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &mut ctx,
            place,
        );
        ctx.flush();
        let mut pm = hayro::vello_cpu::Pixmap::new(w as u16, h as u16);
        let settings = RasterizerSettings {
            target_init: TargetInit::Clear(WHITE),
            ..Default::default()
        };
        ctx.render_with(&mut pm, &mut Resources::default(), settings);
        let rgba = pm
            .data()
            .iter()
            .flat_map(|p| [p.r, p.g, p.b, 255])
            .collect();
        Some(PageImage { w, h, rgba })
    }

    fn pixmap(page: &hayro::hayro_syntax::page::Page<'_>, scale: f32) -> hayro::vello_cpu::Pixmap {
        let cache = RenderCache::new();
        render(
            page,
            &cache,
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        )
    }

    /// Page `i` for a printer at `dpi` (at most 40 million pixels): its size in pixels and its
    /// lines, 3 bytes (sRGB) or 1 byte (gray) per pixel, on white.
    pub fn render_print(&self, i: usize, dpi: u32, color: bool) -> Option<(u32, u32, Vec<u8>)> {
        let page = self.pdf.pages().get(i)?;
        let (pw, ph) = page.render_dimensions();
        let s = (dpi as f32 / 72.0).min((40_000_000.0 / (pw * ph).max(1.0)).sqrt());
        let pm = Self::pixmap(page, s);
        let (w, h) = (pm.width() as u32, pm.height() as u32);
        let depth = if color { 3 } else { 1 };
        let mut out = Vec::with_capacity(w as usize * h as usize * depth);
        for p in pm.data() {
            if color {
                out.extend_from_slice(&[p.r, p.g, p.b]);
            } else {
                // ITU-R BT.601 luma
                let y = (u32::from(p.r) * 299 + u32::from(p.g) * 587 + u32::from(p.b) * 114 + 500)
                    / 1000;
                out.push(y as u8);
            }
        }
        Some((w, h, out))
    }

    /// Roh-Glyphen einer Seite (für Zeilen und Wort-Rahmen); `seen_only`: nur sichtbarer Text.
    fn page_glyphs(&self, i: usize, seen_only: bool) -> Vec<G> {
        let Some(page) = self.pdf.pages().get(i) else {
            return Vec::new();
        };
        let cache = InterpreterCache::new();
        let (w, h) = page.render_dimensions();
        // die gezeigte Seite, y nach oben (wie die Änderungen in `pdfedit` sie nehmen)
        let tf = page.initial_transform(false).to_kurbo();
        let mut ctx = Context::new(
            tf,
            Rect::new(0.0, 0.0, w as f64, h as f64),
            &cache,
            page.xref(),
            InterpreterSettings::default(),
        );
        let mut dev = TextDev {
            seen_only,
            ..TextDev::default()
        };
        interpret_page(page, &mut ctx, &mut dev);
        dev.glyphs
    }

    /// Wörter einer Seite mit ihren Rahmen (in PDF-Punkten, y nach oben).
    pub fn page_words(&self, i: usize) -> Vec<Word> {
        self.page_lines(i)
            .into_iter()
            .flat_map(|l| l.words)
            .collect()
    }

    /// Zeilen einer Seite in Lesereihenfolge mit Wort-Rahmen.
    pub fn page_lines(&self, i: usize) -> Vec<Line> {
        arrange(self.page_glyphs(i, false))
    }

    /// Wie [`Self::page_lines`], aber nur, was auf der Seite zu sehen ist (nicht die verborgene
    /// Textschicht eines eingescannten Blattes).
    pub fn seen_lines(&self, i: usize) -> Vec<Line> {
        arrange(self.page_glyphs(i, true))
    }

    /// Gliederung (Lesezeichen) in Lesereihenfolge: Zielseite, Titel und Tiefe; Unterpunkte
    /// stehen hinter ihrem Elternpunkt. Leer, wenn das Dokument keine Gliederung hat oder sie
    /// nicht lesbar ist (höchstens 2000 Einträge).
    pub fn outline(&self) -> Vec<OutlineItem> {
        const MAX_ITEMS: usize = 2000;
        let items = self.bookmarks(MAX_ITEMS).into_iter();
        let item = |b: Bookmark| OutlineItem {
            page: b.page.unwrap_or(0),
            title: b.title,
            level: b.level,
        };
        items.map(item).collect()
    }

    /// Die ersten `most` Lesezeichen. Jedes Objekt wird einmal gelesen: eine Gliederung, die im
    /// Kreis führt, endet damit.
    pub(crate) fn bookmarks(&self, most: usize) -> Vec<Bookmark> {
        use hayro::hayro_syntax::object::{Dict, ObjectIdentifier, String as Text};
        let xref = self.pdf.xref();
        let root = xref.get::<Dict<'_>>(xref.root_id());
        let outlines = root.and_then(|r| r.get::<Dict<'_>>(b"Outlines"));
        let Some(first) = outlines.and_then(|o| o.get_ref(b"First")) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        // Seitennummern: Objektkennung jeder Seite (für /Dest [Seite ...]).
        let page_ids: Vec<Option<ObjectIdentifier>> = (0..self.pages())
            .map(|p| self.pdf.pages().get(p).and_then(|pg| pg.raw().obj_id()))
            .collect();
        // Vorrat: erst das Kind, danach der Nachbar (der Nachbar wird zuerst gelegt).
        let mut stack: Vec<(ObjectIdentifier, u8)> = vec![(first.into(), 0)];
        let mut seen = std::collections::BTreeSet::new();
        while let Some((id, level)) = stack.pop() {
            if out.len() >= most || !seen.insert(id) {
                continue;
            }
            let Some(item) = xref.get::<Dict<'_>>(id) else {
                continue;
            };
            if let Some(next) = item.get_ref(b"Next") {
                stack.push((next.into(), level));
            }
            if let Some(child) = item.get_ref(b"First") {
                stack.push((child.into(), level.saturating_add(1)));
            }
            if let Some(title) = item.get::<Text<'_>>(b"Title") {
                out.push(Bookmark {
                    id,
                    page: page_of_dest(&item, &page_ids),
                    title: bytes_text(title.as_bytes()),
                    level,
                });
            }
        }
        out
    }

    /// Formularfelder und Notizen aller Seiten (für Ausfüllen und Anzeigen, `pdfedit`).
    pub fn marks(&self) -> crate::pdfedit::PageMarks {
        crate::pdfedit::marks(&self.pdf)
    }

    pub fn pages(&self) -> usize {
        self.pdf.pages().len()
    }

    /// Darstellungsgröße einer Seite in Punkt (Drehung berücksichtigt)
    pub fn page_size(&self, i: usize) -> (f32, f32) {
        self.pdf
            .pages()
            .get(i)
            .map(|p| p.render_dimensions())
            .unwrap_or((595.0, 842.0))
    }

    pub fn info(&self) -> PdfInfo {
        let m = self.pdf.metadata();
        PdfInfo {
            pages: self.pages(),
            title: lossy(&m.title),
            author: lossy(&m.author),
            size_pt: self.page_size(0),
        }
    }

    /// Seite i auf Breite `width` Pixel rendern
    pub fn render(&self, i: usize, width: u32) -> Option<PageImage> {
        let page = self.pdf.pages().get(i)?;
        let (pw, ph) = page.render_dimensions();
        let s = (width.max(16) as f32 / pw.max(1.0)).min(8.0);
        // Obergrenze ~ 40 MPixel, damit große Pläne nicht den Speicher sprengen
        let s = s.min((40_000_000.0 / (pw * ph).max(1.0)).sqrt());
        let cache = RenderCache::new();
        let pm = render(
            page,
            &cache,
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: s,
                y_scale: s,
                bg_color: WHITE,
            },
        );
        let (w, h) = (pm.width() as u32, pm.height() as u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for p in pm.data() {
            // deckender Hintergrund → vormultipliziert = gerade
            rgba.extend_from_slice(&[p.r, p.g, p.b, 255]);
        }
        Some(PageImage { w, h, rgba })
    }

    /// Text einer Seite in Lesereihenfolge (Zeilen von oben nach unten)
    pub fn page_text(&self, i: usize) -> String {
        layout(self.page_glyphs(i, false))
    }

    /// Ganzer Text (mit Seitenmarken "--- Seite n ---")
    pub fn text(&self, max_pages: usize) -> String {
        let n = self.pages().min(max_pages);
        let mut out = String::new();
        for i in 0..n {
            if n > 1 {
                out.push_str(&format!("--- {} {} ---\n", "page", i + 1));
            }
            out.push_str(&self.page_text(i));
            out.push('\n');
        }
        out
    }

    /// Seiten, auf denen `q` vorkommt (ohne Groß-/Kleinschreibung), mit Ausschnitt
    pub fn search(&self, q: &str, max: usize) -> Vec<(usize, String)> {
        let ql = normalize(q).to_lowercase();
        let mut out = Vec::new();
        if ql.trim().is_empty() {
            return out;
        }
        for i in 0..self.pages() {
            let t = self.page_text(i);
            for line in t.lines() {
                if line.to_lowercase().contains(&ql) {
                    out.push((i, line.trim().chars().take(140).collect()));
                    if out.len() >= max {
                        return out;
                    }
                }
            }
        }
        out
    }
}

/// Seitennummer eines Ziels `[Seite /Fit …]` über die Objektkennung der Seite; 0 als Fallback.
fn page_of_dest(
    item: &hayro::hayro_syntax::object::Dict<'_>,
    page_ids: &[Option<hayro::hayro_syntax::object::ObjectIdentifier>],
) -> Option<usize> {
    use hayro::hayro_syntax::object::{Array, Dict, MaybeRef};
    // Ziel direkt (/Dest) oder als Sprung-Aktion (/A << /S /GoTo /D [...] >>).
    let arr = item.get::<Array<'_>>(b"Dest").or_else(|| {
        item.get::<Dict<'_>>(b"A")
            .and_then(|a| a.get::<Array<'_>>(b"D"))
    });
    let target = match arr?.raw_iter().next()? {
        MaybeRef::Ref(r) => r.into(),
        MaybeRef::NotRef(_) => return None,
    };
    page_ids.iter().position(|id| *id == Some(target))
}

/// Zeichenkette einer PDF (UTF-16BE mit BOM, sonst UTF-8).
pub(crate) fn bytes_text(b: &[u8]) -> String {
    if b.len() >= 2 && b[0] == 0xFE && b[1] == 0xFF {
        let u: Vec<u16> = b[2..]
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(b).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eine Seite von 200×300 Punkt mit diesem Inhalt und diesen weiteren Einträgen.
    fn page(ops: &str, more: &str) -> PdfDoc {
        let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";
        let content = format!("<< /Length {} >>\nstream\n{ops}\nendstream", ops.len());
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents 4 0 R {more} \
             /Resources << /Font << /F1 {font} >> >> >>"
        );
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            &page,
            &content,
        ];
        PdfDoc::open(crate::pdfedit::tests::classic(&objects)).expect("öffnet")
    }

    #[test]
    fn woerter_stehen_dort_wo_sie_gezeigt_werden() {
        let text = "BT /F1 20 Tf 20 100 Td (Wort) Tj ET";
        let near = |a: f32, b: f32| (a - b).abs() < 0.1;
        let plain = page(text, "").page_words(0);
        assert!(near(plain[0].x0, 20.0) && near(plain[0].y0, 100.0));
        assert!(near(plain[0].y1, 120.0), "{plain:?}");
        // viele Programme verschieben und verkleinern zuerst das Blatt (cm) und schreiben dann
        let moved = format!("q 0.5 0 0 0.5 30 40 cm {text} Q");
        let moved = page(&moved, "").page_words(0);
        assert!(
            near(moved[0].x0, 40.0) && near(moved[0].y0, 90.0),
            "{moved:?}"
        );
        assert!(near(moved[0].y1, 100.0), "{moved:?}");
        // ... oder zählen von oben (cm mit gespiegelter Höhe, die Schrift noch einmal gespiegelt)
        let down = "q 1 0 0 -1 0 300 cm BT /F1 20 Tf 1 0 0 -1 20 100 Tm (Wort) Tj ET Q";
        let down = page(down, "").page_words(0);
        assert_eq!(down[0].text, "Wort");
        assert!(
            near(down[0].x0, 20.0) && near(down[0].y0, 200.0),
            "{down:?}"
        );
        // eine gedreht gezeigte Seite: das Wort läuft nach unten, sein Rahmen steht
        let turned = page(text, "/Rotate 90");
        assert_eq!(turned.page_size(0), (300.0, 200.0));
        let words = turned.page_words(0);
        assert_eq!(words[0].text, "Wort");
        assert!(
            near(words[0].x0, 100.0) && near(words[0].x1, 120.0),
            "{words:?}"
        );
        assert!(near(words[0].y1, 180.0), "{words:?}");
        // die Schrift 20 auf 50 % gestaucht ist so hoch wie vorher
        let narrow = page("BT /F1 20 Tf 50 Tz 20 100 Td (Wort) Tj ET", "").page_words(0);
        assert!(near(narrow[0].y1, 120.0), "{narrow:?}");
        assert!(
            near((narrow[0].x1 - 20.0) * 2.0, plain[0].x1 - 20.0),
            "{narrow:?}"
        );
    }

    #[test]
    fn kaputte_datei_meldet_damaged() {
        assert_eq!(
            PdfDoc::open_kind(b"kein pdf".to_vec()).err(),
            Some(OpenError::Damaged)
        );
    }
}
