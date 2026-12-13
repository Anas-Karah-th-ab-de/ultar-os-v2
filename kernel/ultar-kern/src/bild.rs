//! Drawing tools of the kernel's own screens (start picture, start page, installer): the colours, the
//! embedded vector fonts (Noto Sans regular and bold, Noto Sans Arabic, drawn with `ab_glyph`), the
//! off-screen [`Canvas`] and its copy to the framebuffer.
//! Moved unchanged out of `install.rs` (docs/architecture/kern-altlast-3.7.md, S1).

use crate::efi::Framebuffer;
use alloc::vec;
use alloc::vec::Vec;

pub(crate) const BG: u32 = 0x0B0D12;
pub(crate) const BAR: u32 = 0x141821;
pub(crate) const CARD: u32 = 0x12151C;
pub(crate) const LINE: u32 = 0x232836;
pub(crate) const TEXT: u32 = 0xE6E8EE;
pub(crate) const MUTED: u32 = 0x9AA0AC;
pub(crate) const GOLD: u32 = 0xC9A227;
pub(crate) const GOLD2: u32 = 0xE6C65A;
pub(crate) const DARK: u32 = 0x10100A;
pub(crate) const RED: u32 = 0xE5484D;
pub(crate) const GREEN: u32 = 0x46A758;

// ------------------------------------------------------------------ Vektorschrift

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};

static NOTO: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Regular.ttf");
static NOTO_FETT: &[u8] = include_bytes!("../../../assets/fonts/NotoSans-Bold.ttf");
static NOTO_AR: &[u8] = include_bytes!("../../../assets/fonts/NotoSansArabic-Regular.ttf");

struct Bild {
    w: i32,
    h: i32,
    ox: i32,
    oy: i32,
    adv: i32,
    cov: Vec<u8>,
}

struct Schriften {
    lat: FontRef<'static>,
    fett: FontRef<'static>,
    ar: FontRef<'static>,
    cache: alloc::collections::BTreeMap<(char, u16, bool), Option<Bild>>,
}

static SCHRIFT: spin::Mutex<Option<Schriften>> = spin::Mutex::new(None);

fn px_groesse(scale: i32) -> u16 {
    match scale {
        1 => 17,
        2 => 25,
        3 => 38,
        s => (s * 13) as u16,
    }
}

fn ist_ar(c: char) -> bool {
    matches!(c as u32, 0x0600..=0x06ff | 0xfb50..=0xfdff | 0xfe70..=0xfeff)
}

/// Die eingebauten Schriften; `None`, wenn eine davon keine lesbare Schriftdatei ist.
fn schriften_laden() -> Option<Schriften> {
    Some(Schriften {
        lat: FontRef::try_from_slice(NOTO).ok()?,
        fett: FontRef::try_from_slice(NOTO_FETT).ok()?,
        ar: FontRef::try_from_slice(NOTO_AR).ok()?,
        cache: alloc::collections::BTreeMap::new(),
    })
}

/// Glyphe als Deckungsbild (0–255), Abstand zur Oberkante der Zeile und Vorschub
fn glyphe<R>(c: char, px: u16, fett: bool, f: impl FnOnce(Option<&Bild>) -> R) -> R {
    let mut g = SCHRIFT.lock();
    if g.is_none() {
        *g = schriften_laden();
    }
    // eine eingebaute Schrift, die sich nicht lesen lässt, zeichnet nichts (statt den Kern anzuhalten)
    let Some(s) = g.as_mut() else { return f(None) };
    if !s.cache.contains_key(&(c, px, fett)) {
        let lat = if fett { &s.fett } else { &s.lat };
        let font = if ist_ar(c) && s.ar.glyph_id(c).0 != 0 {
            &s.ar
        } else {
            lat
        };
        let gid = font.glyph_id(c);
        let bild = if gid.0 == 0 && c != ' ' {
            None
        } else {
            let lat_sc = PxScale::from(px as f32);
            let sc = if core::ptr::eq(font, &s.ar) {
                PxScale::from(px as f32 * 1.22)
            } else {
                lat_sc
            };
            // gemeinsame Grundlinie: Aufstieg der lateinischen Schrift
            let asc = lat.as_scaled(lat_sc).ascent();
            let adv = font.as_scaled(sc).h_advance(gid);
            let glyph = gid.with_scale_and_position(sc, ab_glyph::point(0.0, asc));
            match font.outline_glyph(glyph) {
                Some(o) => {
                    let b = o.px_bounds();
                    let (w, h) = (
                        (b.max.x - b.min.x) as i32 + 1,
                        (b.max.y - b.min.y) as i32 + 1,
                    );
                    let mut cov = vec![0u8; (w * h) as usize];
                    o.draw(|x, y, v| {
                        let i = (y as i32 * w + x as i32) as usize;
                        if i < cov.len() {
                            cov[i] = (v.clamp(0.0, 1.0) * 255.0) as u8;
                        }
                    });
                    Some(Bild {
                        w,
                        h,
                        ox: b.min.x as i32,
                        oy: b.min.y as i32,
                        adv: (adv + 0.5) as i32,
                        cov,
                    })
                }
                None => Some(Bild {
                    w: 0,
                    h: 0,
                    ox: 0,
                    oy: 0,
                    adv: (adv + 0.5) as i32,
                    cov: Vec::new(),
                }),
            }
        };
        s.cache.insert((c, px, fett), bild);
    }
    f(s.cache.get(&(c, px, fett)).and_then(|b| b.as_ref()))
}

fn mischen(a: u32, b: u32, t: u32) -> u32 {
    let ch = |s: u32| -> u32 {
        let x = (a >> s) & 0xff;
        let y = (b >> s) & 0xff;
        ((x * (255 - t) + y * t) / 255) << s
    };
    ch(16) | ch(8) | ch(0)
}

pub(crate) struct Canvas {
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) px: Vec<u32>,
    pub(crate) rtl: bool,
}

fn sichtbar(s: &str, rtl: bool) -> Vec<char> {
    if rtl {
        crate::console::visual_line_rtl(s)
    } else {
        crate::console::visual_line(s)
    }
}

impl Canvas {
    /// Das Firmenlogo von KM Code Craft (`ultar_brand::logo`, Bitmap für dunklen Grund)
    /// `breite` Pixel breit mit oberer linker Ecke (x, y): verkleinert per Flächenmittel
    /// (nie vergrößert, nie gespiegelt), mit seiner Deckkraft über den Grund gemischt.
    /// Gibt die gezeichnete Höhe zurück (0: kein Logo).
    pub(crate) fn logo(&mut self, x: i32, y: i32, breite: i32) -> i32 {
        let Ok(bild) = ultar_brand::logo::bitmap() else {
            return 0;
        };
        let (sw, sh) = (bild.width as i64, bild.height as i64);
        let dw = i64::from(breite.clamp(1, bild.width as i32));
        let dh = (dw * sh / sw).max(1);
        for ty in 0..dh {
            let py = y as i64 + ty;
            if py < 0 || py >= self.h as i64 {
                continue;
            }
            let (y0, y1) = (
                ty * sh / dh,
                ((ty + 1) * sh / dh).max(ty * sh / dh + 1).min(sh),
            );
            for tx in 0..dw {
                let px = x as i64 + tx;
                if px < 0 || px >= self.w as i64 {
                    continue;
                }
                let (x0, x1) = (
                    tx * sw / dw,
                    ((tx + 1) * sw / dw).max(tx * sw / dw + 1).min(sw),
                );
                // Summen, mit der Deckkraft gewichtet (kein dunkler Saum an den Kanten)
                let (mut r, mut g, mut b, mut a, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
                for sy in y0..y1 {
                    for sx in x0..x1 {
                        let i = ((sy * sw + sx) * 4) as usize;
                        let Some(p) = bild.rgba.get(i..i + 4) else {
                            continue;
                        };
                        let al = u64::from(p[3]);
                        r += u64::from(p[0]) * al;
                        g += u64::from(p[1]) * al;
                        b += u64::from(p[2]) * al;
                        a += al;
                        n += 1;
                    }
                }
                if a == 0 || n == 0 {
                    continue;
                }
                let farbe = (((r / a) as u32) << 16) | (((g / a) as u32) << 8) | ((b / a) as u32);
                let deckung = (a / n) as u32;
                let i = py as usize * self.w + px as usize;
                self.px[i] = mischen(self.px[i], farbe, deckung);
            }
        }
        dh as i32
    }

    pub(crate) fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        let (x0, y0) = (x.max(0) as usize, y.max(0) as usize);
        let (x1, y1) = (
            ((x + w).max(0) as usize).min(self.w),
            ((y + h).max(0) as usize).min(self.h),
        );
        for yy in y0..y1 {
            self.px[yy * self.w + x0..yy * self.w + x1.max(x0)].fill(c);
        }
    }
    /// Rechteck mit runden Ecken
    pub(crate) fn rrect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        for yy in 0..h {
            let dy = if yy < r {
                r - yy
            } else if yy >= h - r {
                yy - (h - r - 1)
            } else {
                0
            };
            let inset = if dy > 0 {
                r - isqrt(r * r - dy * dy)
            } else {
                0
            };
            self.rect(x + inset, y + yy, w - 2 * inset, 1, c);
        }
    }
    /// gerahmtes Feld: Rahmen in `b`, Fläche in `c`
    pub(crate) fn frame(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: i32,
        b: u32,
        c: u32,
        dicke: i32,
    ) {
        self.rrect(x, y, w, h, r, b);
        self.rrect(
            x + dicke,
            y + dicke,
            w - 2 * dicke,
            h - 2 * dicke,
            (r - dicke).max(0),
            c,
        );
    }
    fn glyph(&mut self, x: i32, y: i32, c: char, s: i32, col: u32) {
        let Some(g) = crate::console::glyph(c) else {
            return;
        };
        for (gy, &bits) in g.iter().enumerate() {
            for gx in 0..8 {
                if bits & (0x80 >> gx) != 0 {
                    self.rect(x + gx * s, y + gy as i32 * s, s, s, col);
                }
            }
        }
    }
    /// Text in Bildschirmreihenfolge (Arabisch verbunden und gespiegelt), Vektorschrift; liefert die Breite
    pub(crate) fn text(&mut self, x: i32, y: i32, s: &str, scale: i32, col: u32) -> i32 {
        let vis = sichtbar(s, self.rtl);
        let px = px_groesse(scale);
        let fett = scale >= 3;
        let mut pen = x;
        for &c in vis.iter() {
            let mut fehlt = false;
            let (cw, ch) = (self.w as i32, self.h as i32);
            let px_buf = &mut self.px;
            let adv = glyphe(c, px, fett, |b| match b {
                Some(b) => {
                    for gy in 0..b.h {
                        let yy = y + b.oy + gy;
                        if yy < 0 || yy >= ch {
                            continue;
                        }
                        for gx in 0..b.w {
                            let xx = pen + b.ox + gx;
                            if xx < 0 || xx >= cw {
                                continue;
                            }
                            let t = b.cov[(gy * b.w + gx) as usize] as u32;
                            if t > 0 {
                                let i = yy as usize * cw as usize + xx as usize;
                                px_buf[i] = mischen(px_buf[i], col, t);
                            }
                        }
                    }
                    b.adv
                }
                None => {
                    fehlt = true;
                    8 * scale
                }
            });
            if fehlt {
                self.glyph(pen, y, c, scale, col);
            }
            pen += adv;
        }
        pen - x
    }
    pub(crate) fn text_w(s: &str, scale: i32) -> i32 {
        let px = px_groesse(scale);
        let fett = scale >= 3;
        crate::console::visual_line(s)
            .iter()
            .map(|&c| glyphe(c, px, fett, |b| b.map(|b| b.adv).unwrap_or(8 * scale)))
            .sum()
    }
    pub(crate) fn text_c(&mut self, cx: i32, y: i32, s: &str, scale: i32, col: u32) {
        let w = Self::text_w(s, scale);
        self.text(cx - w / 2, y, s, scale, col);
    }
    /// größte Schrift (bis `max`), die in `breite` passt
    pub(crate) fn passend(s: &str, max: i32, breite: i32) -> i32 {
        let mut sc = max;
        while sc > 1 && Self::text_w(s, sc) > breite {
            sc -= 1;
        }
        sc
    }
    #[allow(dead_code)] // nothing uses it yet; kept, see docs/OFFEN-WARNUNGEN.md
    fn cursor(&mut self, x: i32, y: i32) {
        // Pfeil 12×19 aus Zeilenbreiten
        const B: [i32; 17] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 7, 7, 4, 4, 3, 2];
        for (i, &w) in B.iter().enumerate() {
            self.rect(x - 1, y + i as i32, w + 2, 1, 0x000000);
        }
        for (i, &w) in B.iter().enumerate().take(16) {
            if w > 1 {
                self.rect(x, y + i as i32 + 1, w - 1, 1, 0xFFFFFF);
            }
        }
    }
}

fn isqrt(v: i32) -> i32 {
    if v <= 0 {
        return 0;
    }
    let mut r = 0;
    while (r + 1) * (r + 1) <= v {
        r += 1;
    }
    r
}

fn farbe(fb: &Framebuffer, v: u32) -> u32 {
    if fb.bgr {
        v
    } else {
        ((v & 0xff) << 16) | (v & 0xff00) | ((v >> 16) & 0xff)
    }
}

/// Ausschnitt der Leinwand auf den Bildschirm (z. B. unter dem alten Mauszeiger)
pub(crate) fn blit_rect(fb: &Framebuffer, cv: &Canvas, x: i32, y: i32, w: i32, h: i32) {
    let (x0, y0) = (x.max(0) as usize, y.max(0) as usize);
    let x1 = ((x + w).max(0) as usize).min(cv.w).min(fb.width as usize);
    let y1 = ((y + h).max(0) as usize).min(cv.h).min(fb.height as usize);
    let base = fb.base as *mut u32;
    for yy in y0..y1 {
        for xx in x0..x1 {
            // SAFETY: `fb` is the firmware's 32-bit framebuffer (GOP, stride × height pixels), identity mapped
            // by `paging::init`; yy < fb.height and xx < fb.width <= fb.stride keep the pixel inside it.
            unsafe {
                core::ptr::write_volatile(
                    base.add(yy * fb.stride as usize + xx),
                    farbe(fb, cv.px[yy * cv.w + xx]),
                )
            };
        }
    }
}

/// Mauszeiger direkt auf den Bildschirm (die Leinwand bleibt ohne Zeiger)
const ZEIGER: [u16; 19] = [
    0b1000000000000000,
    0b1100000000000000,
    0b1110000000000000,
    0b1111000000000000,
    0b1111100000000000,
    0b1111110000000000,
    0b1111111000000000,
    0b1111111100000000,
    0b1111111110000000,
    0b1111111111000000,
    0b1111111111100000,
    0b1111111000000000,
    0b1110111000000000,
    0b1100011100000000,
    0b1000011100000000,
    0b0000001110000000,
    0b0000001110000000,
    0b0000000111000000,
    0b0000000000000000,
];

pub(crate) fn zeiger_malen(fb: &Framebuffer, x: i32, y: i32) {
    let base = fb.base as *mut u32;
    let (w, h) = (fb.width as i32, fb.height as i32);
    let gesetzt = |zx: i32, zy: i32| {
        zy >= 0
            && (zy as usize) < ZEIGER.len()
            && (0..16).contains(&zx)
            && ZEIGER[zy as usize] & (0x8000 >> zx) != 0
    };
    for zy in -1..20 {
        for zx in -1..17 {
            let innen = gesetzt(zx, zy);
            let rand = !innen
                && (gesetzt(zx - 1, zy)
                    || gesetzt(zx + 1, zy)
                    || gesetzt(zx, zy - 1)
                    || gesetzt(zx, zy + 1));
            if !(innen || rand) {
                continue;
            }
            let (px, py) = (x + zx, y + zy);
            if px < 0 || py < 0 || px >= w || py >= h {
                continue;
            }
            let c = if innen { 0xFFFFFF } else { 0x000000 };
            // SAFETY: the firmware's framebuffer, identity mapped (`paging::init`); 0 <= px < width <= stride
            // and 0 <= py < height were checked just above, so the pixel lies inside it.
            unsafe {
                core::ptr::write_volatile(
                    base.add(py as usize * fb.stride as usize + px as usize),
                    farbe(fb, c),
                )
            };
        }
    }
}

pub(crate) fn blit(fb: &Framebuffer, cv: &Canvas) {
    let stride = fb.stride as usize;
    let base = fb.base as *mut u32;
    for y in 0..cv.h.min(fb.height as usize) {
        let row = &cv.px[y * cv.w..(y + 1) * cv.w];
        // SAFETY: row y < fb.height of the firmware's identity-mapped framebuffer (`paging::init`); at most
        // min(cv.w, fb.width) <= stride pixels are written into it, read from `row` (cv.w pixels, own memory).
        unsafe {
            let dst = base.add(y * stride);
            if fb.bgr {
                core::ptr::copy_nonoverlapping(row.as_ptr(), dst, cv.w.min(fb.width as usize));
            } else {
                for (x, &v) in row.iter().enumerate().take(fb.width as usize) {
                    core::ptr::write_volatile(
                        dst.add(x),
                        ((v & 0xff) << 16) | (v & 0xff00) | ((v >> 16) & 0xff),
                    );
                }
            }
        }
    }
}
