//! Keyboard and wheel input of the remote control as pure data: key combinations
//! (`strg+alt+t`, `super`, `alt+links`), any text split into runs per keyboard layout (Arabic
//! through the Arabic PC-101 layout of the compositor, Latin through US or German), and wheel
//! steps. `steuern` writes the resulting key codes into the input device; nothing here touches
//! a device, so all of it is tested headless.

use crate::steuern::{tasten_name, zeichen_code, Mod};

/// Linux key codes of the modifiers.
pub const STRG: u16 = 29;
/// Left Alt.
pub const ALT: u16 = 56;
/// Left Shift.
pub const UMSCHALT: u16 = 42;
/// AltGr (right Alt).
pub const ALT_GR: u16 = 100;
/// Left Super (Windows key).
pub const SUPER: u16 = 125;
/// Space bar (with Super: next keyboard layout in the compositor).
pub const LEER: u16 = 57;

/// One key press with the modifiers held around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Druck {
    /// Modifiers in press order (released in reverse).
    pub halten: Vec<u16>,
    /// The key itself; `None`: only the modifiers are pressed (`taste super`).
    pub taste: Option<u16>,
}

fn modifikator(name: &str) -> Option<u16> {
    Some(match name {
        "strg" | "ctrl" | "control" => STRG,
        "alt" => ALT,
        "altgr" => ALT_GR,
        "umschalt" | "shift" => UMSCHALT,
        "super" | "win" | "meta" => SUPER,
        _ => return None,
    })
}

/// Keys that only a combination needs (function and navigation keys).
fn sondertaste(name: &str) -> Option<u16> {
    let f = name
        .strip_prefix('f')
        .and_then(|n| n.parse::<u16>().ok())
        .filter(|n| (1..=12).contains(n));
    if let Some(n) = f {
        return Some(if n <= 10 { 58 + n } else { 76 + n });
    }
    Some(match name {
        "leer" | "space" => LEER,
        "entf" | "delete" | "del" => 111,
        "ende" | "end" => 107,
        "bildauf" | "pageup" => 104,
        "bildab" | "pagedown" => 109,
        "einfg" | "insert" => 110,
        "druck" | "print" => 99,
        _ => return None,
    })
}

/// The key code of one named key or one character (letters by their US position, as the
/// compositor reports shortcuts with the Latin letter in every layout).
fn taste_code(name: &str) -> Option<u16> {
    if let Some((code, _)) = tasten_name(name) {
        return Some(code);
    }
    if let Some(code) = sondertaste(name) {
        return Some(code);
    }
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => zeichen_code(c.to_ascii_lowercase(), false).map(|(code, _)| code),
        _ => None,
    }
}

/// `strg+alt+t`, `super`, `alt+links`, `enter` → one press; `None` for unknown names or a
/// combination without a key after its modifiers.
pub fn kombination(text: &str) -> Option<Druck> {
    let teile: Vec<String> = text.split('+').map(|t| t.trim().to_lowercase()).collect();
    if teile.iter().any(String::is_empty) {
        return None;
    }
    let (letzte, davor) = teile.split_last()?;
    let mut halten = Vec::new();
    for t in davor {
        let m = modifikator(t)?;
        if !halten.contains(&m) {
            halten.push(m);
        }
    }
    match taste_code(letzte) {
        Some(code) => Some(Druck {
            halten,
            taste: Some(code),
        }),
        None => {
            halten.push(modifikator(letzte)?);
            Some(Druck {
                halten,
                taste: None,
            })
        }
    }
}

/// Press and release events of one [`Druck`] as (code, value) pairs: modifiers down, key
/// down, key up, modifiers up in reverse order.
pub fn druck_folge(d: &Druck) -> Vec<(u16, i32)> {
    let mut out: Vec<(u16, i32)> = d.halten.iter().map(|&m| (m, 1)).collect();
    if let Some(t) = d.taste {
        out.extend([(t, 1), (t, 0)]);
    }
    out.extend(d.halten.iter().rev().map(|&m| (m, 0)));
    out
}

// --- Text per layout -------------------------------------------------------------------------

/// A keyboard layout of the compositor (`region.keyboard.*` names).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Belegung {
    /// Arabic (PC 101).
    Ar,
    /// English (US).
    En,
    /// German (QWERTZ).
    De,
}

impl Belegung {
    /// The layout of a settings name.
    pub fn von(name: &str) -> Option<Belegung> {
        Some(match name {
            "ar" => Belegung::Ar,
            "en" => Belegung::En,
            "de" => Belegung::De,
            _ => return None,
        })
    }
}

/// Arabic rows as in `ultar-compositor` (keymap.rs, PC 101); `#` marks keys that type more
/// than one character or nothing of its own.
const AR: [&str; 4] = [
    "1234567890-=",
    "\u{636}\u{635}\u{62B}\u{642}\u{641}\u{63A}\u{639}\u{647}\u{62E}\u{62D}\u{62C}\u{62F}",
    "\u{634}\u{633}\u{64A}\u{628}\u{644}\u{627}\u{62A}\u{646}\u{645}\u{643}\u{637}\u{630}",
    "\u{626}\u{621}\u{624}\u{631}#\u{649}\u{629}\u{648}\u{632}\u{638}",
];
const AR_UMSCHALT: [&str; 4] = [
    "!@#$%^&*)(_+",
    "\u{64E}\u{64B}\u{64F}\u{64C}#\u{625}\u{2018}\u{F7}\u{D7}\u{61B}<>",
    "\u{650}\u{64D}][#\u{623}\u{640}\u{60C}/:\"~",
    "~\u{652}}{#\u{622}\u{2019},.\u{61F}",
];
const ZEILEN_START: [u16; 4] = [2, 16, 30, 44];

fn arabisch_code(c: char) -> Option<(u16, Mod)> {
    if c == '#' {
        return None;
    }
    for (tabelle, m) in [(&AR, Mod::Keine), (&AR_UMSCHALT, Mod::Umschalt)] {
        for (zeile, start) in tabelle.iter().zip(ZEILEN_START) {
            if let Some(i) = zeile.chars().position(|x| x == c) {
                return Some((start + i as u16, m));
            }
        }
    }
    None
}

/// Key code and modifier of a character in a layout (newline, space and tab in all).
pub fn code_in(c: char, b: Belegung) -> Option<(u16, Mod)> {
    match (c, b) {
        ('\n' | ' ' | '\t', _) => zeichen_code(c, false),
        (_, Belegung::Ar) => arabisch_code(c),
        (_, Belegung::En) => zeichen_code(c, false),
        (_, Belegung::De) => zeichen_code(c, true),
    }
}

/// A piece of text typed in one layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Abschnitt {
    /// The layout the keys are pressed in.
    pub belegung: Belegung,
    /// Key codes with their modifier.
    pub tasten: Vec<(u16, Mod)>,
}

/// Splits `text` into runs per layout: a character stays in the current layout when it has a
/// key there, otherwise the first layout of `liste` that has one is used. `Err` names the
/// first character no layout can type (emoji, other scripts).
pub fn abschnitte(text: &str, aktiv: Belegung, liste: &[Belegung]) -> Result<Vec<Abschnitt>, char> {
    let mut out: Vec<Abschnitt> = Vec::new();
    let mut jetzt = aktiv;
    for c in text.chars() {
        let treffer = code_in(c, jetzt)
            .map(|k| (jetzt, k))
            .or_else(|| liste.iter().find_map(|&b| code_in(c, b).map(|k| (b, k))));
        let (b, k) = treffer.ok_or(c)?;
        jetzt = b;
        match out.last_mut() {
            Some(a) if a.belegung == b => a.tasten.push(k),
            _ => out.push(Abschnitt {
                belegung: b,
                tasten: vec![k],
            }),
        }
    }
    Ok(out)
}

/// How many times Super+Space moves the compositor from `von` to `nach` in `liste`
/// (`None`: one of them is not in the list).
pub fn wechsel(liste: &[Belegung], von: Belegung, nach: Belegung) -> Option<usize> {
    let a = liste.iter().position(|&b| b == von)?;
    let z = liste.iter().position(|&b| b == nach)?;
    Some((z + liste.len() - a) % liste.len())
}

/// The layouts to switch through as the shell hands them to the compositor: the Keyboard
/// page's input languages when they name any, else `region.keyboard.layouts` (`ar_en`).
pub fn belegungen(eingabesprachen: &[String], region: &str) -> Vec<Belegung> {
    let aus = |namen: Vec<&str>| {
        let mut v: Vec<Belegung> = Vec::new();
        for b in namen.into_iter().filter_map(Belegung::von) {
            if !v.contains(&b) {
                v.push(b);
            }
        }
        v
    };
    let eigene = aus(eingabesprachen.iter().map(String::as_str).collect());
    if eigene.is_empty() {
        aus(region.split('_').collect())
    } else {
        eigene
    }
}

// --- Wheel -----------------------------------------------------------------------------------

/// Wheel events for `dy` steps down (negative: up) and `dx` steps to the right (negative:
/// left) as (code, value) pairs of `EV_REL`, one step per pair (Linux: a positive
/// `REL_WHEEL` turns the wheel up, away from the person).
pub fn rad_schritte(dy: i32, dx: i32) -> Vec<(u16, i32)> {
    const REL_WHEEL: u16 = 8;
    const REL_HWHEEL: u16 = 6;
    let schritte = |n: i32, code: u16, nach_vorn: i32| {
        (0..n.unsigned_abs()).map(move |_| (code, nach_vorn * n.signum()))
    };
    schritte(dy, REL_WHEEL, -1)
        .chain(schritte(dx, REL_HWHEEL, 1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kombinationen() {
        let d = kombination("strg+alt+t").unwrap();
        assert_eq!(d.halten, vec![STRG, ALT]);
        assert_eq!(d.taste, Some(20), "t auf der US-Stelle");
        assert_eq!(
            druck_folge(&d),
            vec![(STRG, 1), (ALT, 1), (20, 1), (20, 0), (ALT, 0), (STRG, 0)]
        );
        let s = kombination("super").unwrap();
        assert_eq!(s.taste, None);
        assert_eq!(druck_folge(&s), vec![(SUPER, 1), (SUPER, 0)]);
        assert_eq!(kombination("alt+links").unwrap().taste, Some(105));
        assert_eq!(kombination("Strg+Umschalt+F5").unwrap().taste, Some(63));
        assert_eq!(kombination("f12").unwrap().taste, Some(88));
        assert_eq!(kombination("enter").unwrap().halten, Vec::<u16>::new());
        assert!(kombination("strg+").is_none());
        assert!(kombination("quatsch+t").is_none());
        assert!(kombination("strg+quatsch").is_none());
    }

    #[test]
    fn arabischer_text_geht_ueber_die_arabische_belegung() {
        // "مرحبا 12" in an English session with ar and en: one run in ar (space and digits stay)
        let t = "\u{645}\u{631}\u{62D}\u{628}\u{627} 12";
        let a = abschnitte(t, Belegung::En, &[Belegung::Ar, Belegung::En]).unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].belegung, Belegung::Ar);
        assert_eq!(a[0].tasten[0], (38, Mod::Keine), "meem on the L key");
        assert_eq!(a[0].tasten[1], (47, Mod::Keine), "reh on the V key");
        assert_eq!(a[0].tasten[4], (35, Mod::Keine), "alef on the H key");
        assert_eq!(a[0].tasten[5], (57, Mod::Keine));
    }

    #[test]
    fn gemischter_text_wechselt_die_belegung() {
        let t = "Ultar \u{627}\u{644}\u{646}\u{638}\u{627}\u{645}";
        let a = abschnitte(t, Belegung::En, &[Belegung::Ar, Belegung::En]).unwrap();
        let b: Vec<Belegung> = a.iter().map(|x| x.belegung).collect();
        assert_eq!(b, vec![Belegung::En, Belegung::Ar]);
        assert_eq!(a[0].tasten[0], (22, Mod::Umschalt), "U");
        assert_eq!(
            abschnitte("a\u{1F600}", Belegung::En, &[Belegung::En]),
            Err('\u{1F600}')
        );
        assert_eq!(
            abschnitte("\u{645}", Belegung::En, &[Belegung::En]),
            Err('\u{645}'),
            "no Arabic layout in the list: refused, not typed as Latin"
        );
    }

    #[test]
    fn umschalten_der_belegung() {
        let l = [Belegung::Ar, Belegung::En, Belegung::De];
        assert_eq!(wechsel(&l, Belegung::En, Belegung::Ar), Some(2));
        assert_eq!(wechsel(&l, Belegung::Ar, Belegung::En), Some(1));
        assert_eq!(wechsel(&l, Belegung::De, Belegung::De), Some(0));
        assert_eq!(wechsel(&l[..2], Belegung::En, Belegung::De), None);
        assert_eq!(belegungen(&[], "ar_en"), vec![Belegung::Ar, Belegung::En]);
        assert_eq!(
            belegungen(&["de".into(), "ar".into(), "de".into()], "ar_en"),
            vec![Belegung::De, Belegung::Ar]
        );
    }

    #[test]
    fn rad() {
        assert_eq!(
            rad_schritte(2, 0),
            vec![(8, -1), (8, -1)],
            "down = negative REL_WHEEL"
        );
        assert_eq!(rad_schritte(-1, 0), vec![(8, 1)]);
        assert_eq!(rad_schritte(0, -2), vec![(6, -1), (6, -1)]);
        assert!(rad_schritte(0, 0).is_empty());
    }
}
