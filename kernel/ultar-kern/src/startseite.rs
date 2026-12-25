//! Die Bilder des Kerns, in der Systemsprache (Arabisch von rechts nach links): das ruhige Startbild beim Hochfahren
//! (`startbild`) und das Bild, wenn keine Sitzung läuft (`ende`): zwei Tasten, neu starten und ausschalten, kein Menü
//! (docs/archiv/architecture/kern-altlast-3.7.md, S5). Das Startprotokoll läuft weiter über die serielle Schnittstelle.

use crate::bild::{self, Canvas, BAR, BG, CARD, DARK, GOLD, GOLD2, LINE, MUTED, TEXT};
use alloc::vec;

mod msg;
use msg::s;

fn lang() -> Lang {
    match crate::sprache::get() {
        crate::sprache::AR => Lang::Ar,
        crate::sprache::EN => Lang::En,
        _ => Lang::De,
    }
}

fn leinwand() -> Option<(crate::efi::Framebuffer, Canvas)> {
    let fb = crate::console::framebuffer()?;
    let (w, h) = (fb.width as usize, fb.height as usize);
    Some((fb, Canvas { w, h, px: vec![BG; w * h], rtl: lang() == Lang::Ar }))
}

/// Kopfleiste mit Marke (wie in der Installation)
fn kopf(cv: &mut Canvas) {
    let w = cv.w as i32;
    cv.rect(0, 0, w, 60, BAR);
    cv.rect(0, 58, w, 2, GOLD);
    let (marke, unter) = (ultar_brand::product_caps!(), ultar_brand::vendor!());
    if cv.rtl {
        let mw = Canvas::text_w(marke, 2);
        cv.text(w - 30 - mw, 14, marke, 2, GOLD2);
        cv.text(30, 22, unter, 1, MUTED);
    } else {
        cv.text(30, 14, marke, 2, GOLD2);
        let uw = Canvas::text_w(unter, 1);
        cv.text(w - 30 - uw, 22, unter, 1, MUTED);
    }
}

// ------------------------------------------------------------------ Startbild

/// Lauter Start: gibt es diese Datei auf der Startpartition, zeigt auch ein installiertes System bis zur Sitzung das
/// Protokoll statt des Startbilds. Für einen Rechner ohne serielle Leitung, der beim Start stehen bleibt: die letzte
/// Zeile auf dem Bildschirm nennt die Stelle (OFFEN-PLAN 1.2a). Ändert sonst nichts, schaltet keinen Schutz ab.
pub const LAUT_PFAD: &str = "\\ultar\\laut";
pub static LAUT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Startbild mit Fortschritt (0–100) und Schritt – nur auf dem installierten System (Sprache fest)
pub fn startbild(prozent: u32, schritt: &str) {
    let gilt = |a: &core::sync::atomic::AtomicBool| a.load(core::sync::atomic::Ordering::Relaxed);
    if !gilt(&crate::sprache::FEST) || gilt(&LAUT) {
        return;
    }
    let Some((fb, mut cv)) = leinwand() else { return };
    let (w, h) = (cv.w as i32, cv.h as i32);
    let my = h / 2 - 90;
    // das Firmenlogo über dem Namen (wie der Startbildschirm des ersten Systems)
    let lw = 360.min(w - 80);
    let lh = lw * ultar_brand::logo::HEIGHT as i32 / ultar_brand::logo::WIDTH as i32;
    if my - lh - 24 >= 8 {
        cv.logo((w - lw) / 2, my - lh - 24, lw);
    }
    cv.text_c(w / 2, my, ultar_brand::product_caps!(), 6, GOLD2);
    cv.text_c(w / 2, my + 96, s("unter"), 1, MUTED);
    let bw = 360.min(w - 80);
    let bx = (w - bw) / 2;
    let by = my + 150;
    cv.rrect(bx, by, bw, 8, 4, LINE);
    let fw = (bw * prozent.min(100) as i32 / 100).max(8);
    // Fortschritt wächst bei Arabisch von rechts
    let fx = if cv.rtl { bx + bw - fw } else { bx };
    cv.rrect(fx, by, fw, 8, 4, GOLD);
    let txt = alloc::format!("{} …", s(schritt));
    cv.text_c(w / 2, by + 26, &txt, 1, TEXT);
    bild::blit(&fb, &cv);
}

// ------------------------------------------------------------------ keine Sitzung: zwei Tasten

#[derive(Clone, Copy, PartialEq)]
enum Aktion {
    Neustart,
    Aus,
}

/// Die zwei Tasten: Textschlüssel und Aktion, Ziffer 1 und 2.
const TASTEN: [(&str, Aktion); 2] = [("neustart", Aktion::Neustart), ("aus", Aktion::Aus)];

struct Bild {
    fb: crate::efi::Framebuffer,
    cv: Canvas,
    /// Lage der Tasten (x, y, w, h), in der Reihenfolge von [`TASTEN`].
    lage: [(i32, i32, i32, i32); 2],
    zeiger: (i32, i32),
}

impl Bild {
    /// None ohne Bildschirm, auch auf der Ersatzanzeige (3.26): die sieht niemand.
    fn neu() -> Option<Bild> {
        if crate::grafik::ersatz_zeigt() {
            return None;
        }
        let (fb, cv) = leinwand()?;
        crate::drivers::ps2maus::init(cv.w, cv.h);
        Some(Bild { fb, cv, lage: [(0, 0, 0, 0); 2], zeiger: (0, 0) })
    }

    /// Der Bildschirm ist ein anderer oder hat eine andere Größe (angesteckt, umgestellt).
    fn veraltet(&self) -> bool {
        crate::console::framebuffer().is_some_and(|f| f.base != self.fb.base || f.width != self.fb.width || f.height != self.fb.height)
    }

    fn zeichnen(&mut self, fokus: usize) {
        let (w, h) = (self.cv.w as i32, self.cv.h as i32);
        self.cv.rect(0, 0, w, h, BG);
        kopf(&mut self.cv);
        let my = h / 2 - 110;
        let titel = s("ende_titel");
        self.cv.text_c(w / 2, my, titel, Canvas::passend(titel, 3, w - 60), TEXT);
        let hinweis = s("ende_hinweis");
        self.cv.text_c(w / 2, my + 64, hinweis, Canvas::passend(hinweis, 1, w - 60), MUTED);
        let gap = 18;
        let tw = ((w - 60 - gap) / 2).min(300);
        let x0 = (w - 2 * tw - gap) / 2;
        for (i, (text, _)) in TASTEN.iter().enumerate() {
            // bei Arabisch steht die erste Taste rechts
            let spalte = if self.cv.rtl { 1 - i as i32 } else { i as i32 };
            let (x, y, th) = (x0 + spalte * (tw + gap), my + 120, 96);
            let gewaehlt = i == fokus;
            if i == 0 {
                self.cv.rrect(x, y, tw, th, 16, if gewaehlt { GOLD2 } else { GOLD });
            } else {
                self.cv.frame(x, y, tw, th, 16, if gewaehlt { GOLD2 } else { LINE }, CARD, if gewaehlt { 2 } else { 1 });
            }
            let farbe = if i == 0 { DARK } else { TEXT };
            self.cv.text_c(x + tw / 2, y + th / 2 - 14, s(text), Canvas::passend(s(text), 2, tw - 28), farbe);
            self.lage[i] = (x, y, tw, th);
        }
        bild::blit(&self.fb, &self.cv);
        bild::zeiger_malen(&self.fb, self.zeiger.0, self.zeiger.1);
    }

    fn treffer(&self, x: i32, y: i32) -> Option<usize> {
        self.lage.iter().position(|l| x >= l.0 && x < l.0 + l.2 && y >= l.1 && y < l.1 + l.3)
    }

    fn zeiger_auf(&mut self, x: i32, y: i32) {
        let (ox, oy) = self.zeiger;
        bild::blit_rect(&self.fb, &self.cv, ox - 2, oy - 2, 20, 23);
        bild::zeiger_malen(&self.fb, x, y);
        self.zeiger = (x, y);
    }
}

impl Aktion {
    /// Erst die Journale der Dateisysteme leeren (`ext4/journal.rs`), dann neu starten oder ausschalten.
    fn tun(self) -> ! {
        crate::fs::settle_all();
        match self {
            Aktion::Neustart => crate::power::neustart(),
            Aktion::Aus => crate::power::aus(),
        }
    }
}

/// Keine Sitzung (sie endete zu oft, fehlt oder startet nicht): neu starten oder ausschalten, mit Tastatur, Maus oder
/// über die serielle Leitung (1 und 2, Tab, Pfeile, Enter). Netz und Hintergrund-Dienste laufen weiter, auch ohne
/// Bildschirm. `zeigen` = false lässt den Text auf dem Bildschirm stehen (nach dem Selbsttest).
pub fn ende(zeigen: bool) -> ! {
    crate::kprintln!("{}", crate::msg::SESSION_END_KEYS);
    crate::console::grafik(zeigen);
    let mut fokus = 0;
    let mut sicht = if zeigen { Bild::neu() } else { None };
    if let Some(b) = &mut sicht {
        b.zeichnen(fokus);
    }
    let mut ein = Eingabe { esc: 0 };
    let mut letzte = crate::drivers::ps2maus::zustand();
    let mut taste_war = false;
    let mut geschaut = crate::arch::uptime_ms();
    loop {
        let mut wahl = None;
        let vorher = fokus;
        match ein.lesen() {
            Some(Taste::Wechsel) => fokus = 1 - fokus,
            Some(Taste::Enter) => wahl = Some(fokus),
            Some(Taste::Zeichen(c)) => wahl = "12".find(c),
            None => {}
        }
        crate::drivers::ps2maus::abfragen();
        let m = crate::drivers::ps2maus::zustand();
        if let Some(b) = sicht.as_mut().filter(|_| m.3 != letzte.3) {
            let auf = b.treffer(m.0, m.1);
            fokus = auf.unwrap_or(fokus);
            b.zeiger_auf(m.0, m.1);
            if taste_war && !m.2 {
                wahl = auf;
            }
            taste_war = m.2;
            letzte = m;
        }
        match wahl.map(|i| TASTEN[i].1) {
            Some(a) => a.tun(),
            None => {}
        }
        // ein Bildschirm, der erst jetzt kommt oder die Größe wechselt
        let t = crate::arch::uptime_ms();
        let mut neu = fokus != vorher;
        if zeigen && t.wrapping_sub(geschaut) >= 1000 {
            geschaut = t;
            if sicht.as_ref().is_none_or(Bild::veraltet) {
                sicht = Bild::neu();
                neu = true;
            }
        }
        if let Some(b) = sicht.as_mut().filter(|_| neu) {
            b.zeichnen(fokus);
        }
        crate::start::leerlauf();
        for _ in 0..64 {
            crate::arch::pause();
        }
    }
}

// ------------------------------------------------------------------ Sprache, Eingabe

#[derive(Clone, Copy, PartialEq)]
enum Lang {
    Ar,
    De,
    En,
}

#[derive(Clone, Copy, PartialEq)]
enum Taste {
    /// Pfeil oder Tab: die andere der zwei Tasten.
    Wechsel,
    Enter,
    Zeichen(char),
}

struct Eingabe {
    esc: u8,
}

impl Eingabe {
    fn lesen(&mut self) -> Option<Taste> {
        // serielle Leitung: Enter, Tab, Pfeile als ESC [ A..D, Ziffern
        if let Some(b) = crate::console::serial_get() {
            let esc = core::mem::replace(&mut self.esc, 0);
            match (esc, b) {
                (0, 0x1b) => self.esc = 1,
                (1, b'[') => self.esc = 2,
                (2, b'A'..=b'D') | (0, b'\t') => return Some(Taste::Wechsel),
                (0, b'\r' | b'\n') => return Some(Taste::Enter),
                (0, c) => return Some(Taste::Zeichen(c as char)),
                // eine andere Folge nach ESC wählt nichts
                _ => {}
            }
            return None;
        }
        use crate::drivers::ps2kbd::{HOCH, LINKS, RECHTS, RUNTER};
        Some(match crate::drivers::ps2kbd::poll()? {
            HOCH | RUNTER | LINKS | RECHTS | '\t' => Taste::Wechsel,
            '\n' | '\r' => Taste::Enter,
            c => Taste::Zeichen(c),
        })
    }
}
