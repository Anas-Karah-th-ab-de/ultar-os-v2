//! The remote-control commands of the developer access, one function each. `steuern::befehl`
//! checks the switch `sharing.remote_control` first; the ways to the screen are in `steuern`
//! (surface remote, input devices), `eingabe` (keys, text per layout, wheel) and `bus`
//! (desktop shell: pages, state, text on the screen).

use crate::bus;
use crate::eingabe::{
    abschnitte, druck_folge, kombination, rad_schritte, wechsel, Belegung, Druck,
};
use crate::eingabe::{LEER, SUPER};
use crate::msg::{
    EINGABEGERAET, GEOEFFNET, HELFER_FEHLT, KEIN_WEG, OBERFLAECHE_FEHLT, OEFFNE, TASTATUR_HINWEIS,
};
use crate::steuern::{
    bildschirm, deutsch, ev_folge, ev_rechtsklick, ev_rollen, ev_tasten, ev_tippen, ev_wischen,
    fern, koord, oeffne_ueber_tuer, run_dir, shell_pid, tasten_name, zeichen_code, Mod,
};
use std::time::Duration;

/// Most wheel steps of one `rollen`.
const MAX_SCHRITTE: i32 = 50;

/// Runs one command; `None`: not a remote-control command.
pub fn ausfuehren(w: &[&str], roh: &str) -> Option<Result<String, String>> {
    Some(match w {
        ["bildschirm"] | ["foto"] | ["screenshot"] => bildschirm(),
        ["tippen", x, y] | ["tap", x, y] => tippen(x, y),
        ["rechtsklick", x, y] => rechtsklick(x, y),
        ["wischen", x1, y1, x2, y2, rest @ ..] | ["swipe", x1, y1, x2, y2, rest @ ..] => {
            wischen((*x1, *y1), (*x2, *y2), rest.first().copied())
        }
        ["rollen", x, y, rest @ ..] | ["scroll", x, y, rest @ ..] => rollen(x, y, rest),
        ["text", ..] => text(nach_wort(roh, "text")),
        ["taste", n] | ["key", n] => taste(n),
        ["oeffne", s, rest @ ..] | [OEFFNE, s, rest @ ..] | ["open", s, rest @ ..] => {
            oeffne(s, rest.first().copied())
        }
        ["zustand", rest @ ..] | ["state", rest @ ..] => bus::zustand(rest),
        ["lesen"] => bus::lesen(&bus::socket()),
        ["helfer", ..] => helfer(nach_wort(roh, "helfer")),
        _ => return None,
    })
}

/// What the log says of a command: what a person types – maybe a password – or asks the helper
/// stays out of it.
pub fn furs_protokoll(roh: &str) -> String {
    match roh.split_whitespace().next() {
        Some(wort @ ("text" | "helfer")) => format!("{wort} …"),
        _ => roh.chars().take(200).collect(),
    }
}

/// The rest of the raw line after its first word, without surrounding quotes.
fn nach_wort<'a>(roh: &'a str, wort: &str) -> &'a str {
    let t = roh
        .trim_start()
        .strip_prefix(wort)
        .unwrap_or("")
        .trim_start();
    t.strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .unwrap_or(t)
}

fn tippen(x: &str, y: &str) -> Result<String, String> {
    let (u, v) = koord(x, y)?;
    if fern(&[format!("ab {u} {v}"), "auf".into()]) {
        Ok(format!("getippt {u:.3} {v:.3}\n"))
    } else {
        ev_tippen(u, v).map(|_| format!("getippt {u:.3} {v:.3}{EINGABEGERAET}\n"))
    }
}

/// `rechtsklick X Y`: the other mouse button, for the menus of the desktop.
fn rechtsklick(x: &str, y: &str) -> Result<String, String> {
    let (u, v) = koord(x, y)?;
    ev_rechtsklick(u, v).map(|_| format!("rechtsklick {u:.3} {v:.3}{EINGABEGERAET}\n"))
}

fn wischen(a: (&str, &str), b: (&str, &str), ms: Option<&str>) -> Result<String, String> {
    let ms: u64 = ms
        .and_then(|m| m.parse().ok())
        .unwrap_or(300)
        .clamp(50, 5000);
    let (a, b) = (koord(a.0, a.1)?, koord(b.0, b.1)?);
    let n = 12;
    let mut z = vec![format!("ab {} {}", a.0, a.1)];
    for i in 1..=n {
        let t = i as f32 / n as f32;
        z.push(format!(
            "zieh {} {}",
            a.0 + (b.0 - a.0) * t,
            a.1 + (b.1 - a.1) * t
        ));
    }
    z.push("auf".into());
    // surface remote: steps with a pause, so the surface sees the drag
    let pfad = format!("{}/shell.fern", run_dir());
    let s = std::os::unix::net::UnixDatagram::unbound().ok();
    let ok = s.as_ref().is_some_and(|s| {
        z.iter().all(|l| {
            std::thread::sleep(Duration::from_millis(ms / (n as u64 + 1)));
            s.send_to(l.as_bytes(), &pfad).is_ok()
        })
    });
    if ok {
        Ok("gewischt\n".into())
    } else {
        ev_wischen(a, b, ms).map(|_| format!("gewischt{EINGABEGERAET}\n"))
    }
}

/// `rollen X Y SCHRITTE [WAAGERECHT]`: wheel at (X, Y); positive steps scroll down (right).
fn rollen(x: &str, y: &str, rest: &[&str]) -> Result<String, String> {
    let zahl = |i: usize| -> Result<i32, String> {
        rest.get(i).map_or(Ok(0), |t| {
            t.parse::<i32>()
                .map(|n| n.clamp(-MAX_SCHRITTE, MAX_SCHRITTE))
                .map_err(|_| format!("Zahl? {t}"))
        })
    };
    let (dy, dx) = (zahl(0)?, zahl(1)?);
    if rest.is_empty() || rest.len() > 2 {
        return Err("rollen X Y SCHRITTE [WAAGERECHT]".into());
    }
    let (u, v) = koord(x, y)?;
    ev_rollen(u, v, &rad_schritte(dy, dx))?;
    Ok(format!(
        "gerollt {dy} {dx} bei {u:.3} {v:.3}{EINGABEGERAET}\n"
    ))
}

/// `taste NAME` or a combination (`strg+alt+t`, `super`, `alt+links`).
fn taste(n: &str) -> Result<String, String> {
    if let Some((_, fern_name)) = tasten_name(n) {
        if !fern_name.is_empty() && fern(&[fern_name.into()]) {
            return Ok(format!("taste {n}\n"));
        }
    }
    let d = kombination(n).ok_or_else(|| format!("{TASTATUR_HINWEIS} {n}"))?;
    ev_folge(&druck_folge(&d)).map(|_| format!("taste {n} (Tastatur)\n"))
}

/// `text …`: any text. Surface remote first (it takes Unicode); on the desktop the keys of
/// the compositor's layouts, switching with Super+Space where the text needs another script
/// and back afterwards; otherwise the US/German keys of the hardware keyboard.
fn text(t: &str) -> Result<String, String> {
    if fern(&[format!("zeichen {t}")]) {
        return Ok(format!("getippt: {t}\n"));
    }
    let tastatur = bus::da().then(|| bus::tastatur(&bus::socket())).flatten();
    if let Some((liste, aktiv)) = tastatur {
        return text_in_belegungen(t, &liste, aktiv);
    }
    let de = deutsch();
    let codes = t
        .chars()
        .map(|c| zeichen_code(c, de).ok_or(c))
        .collect::<Result<Vec<(u16, Mod)>, char>>()
        .map_err(kein_weg)?;
    ev_tasten(&codes).map(|_| format!("getippt: {t} (Tastatur)\n"))
}

fn kein_weg(c: char) -> String {
    format!("{KEIN_WEG} U+{:04X}", u32::from(c))
}

fn belegung_wechseln(n: usize) -> Result<(), String> {
    let d = Druck {
        halten: vec![SUPER],
        taste: Some(LEER),
    };
    for _ in 0..n {
        ev_folge(&druck_folge(&d))?;
        std::thread::sleep(Duration::from_millis(80));
    }
    Ok(())
}

fn text_in_belegungen(t: &str, liste: &[Belegung], aktiv: Belegung) -> Result<String, String> {
    let teile = abschnitte(t, aktiv, liste).map_err(kein_weg)?;
    let mut jetzt = aktiv;
    let mut fehler = Ok(());
    for a in &teile {
        fehler = belegung_wechseln(wechsel(liste, jetzt, a.belegung).unwrap_or(0))
            .and_then(|_| ev_tasten(&a.tasten));
        jetzt = a.belegung;
        if fehler.is_err() {
            break;
        }
    }
    // back to the layout the person had, also after an error
    belegung_wechseln(wechsel(liste, jetzt, aktiv).unwrap_or(0))?;
    fehler.map(|_| format!("getippt: {t} (Tastatur, {} Abschnitte)\n", teile.len()))
}

fn oeffne(s: &str, sprache: Option<&str>) -> Result<String, String> {
    let z = format!("oeffne {s} {}", sprache.unwrap_or(""))
        .trim()
        .to_string();
    if fern(&[z]) {
        std::thread::sleep(Duration::from_millis(400));
        return Ok(format!("{GEOEFFNET} {s}\n"));
    }
    if let Some(pid) = shell_pid() {
        // Ultar kernel with the phone surface: through its door (shell.goto + photo)
        return Ok(oeffne_ueber_tuer(pid, s, sprache.unwrap_or("")));
    }
    if bus::da() {
        // desktop shell: through the launcher, like a click in the shell
        return bus::oeffne(&bus::socket(), s);
    }
    Err(OBERFLAECHE_FEHLT.into())
}

fn helfer(t: &str) -> Result<String, String> {
    if fern(&[format!("helfer {t}")]) {
        Ok("an den Helfer geschickt\n".into())
    } else {
        Err(HELFER_FEHLT.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rohtext_nach_dem_befehl() {
        assert_eq!(nach_wort("text \"a b\"", "text"), "a b");
        assert_eq!(nach_wort("  text abc", "text"), "abc");
        assert_eq!(nach_wort("helfer", "helfer"), "");
    }

    #[test]
    fn getippter_text_steht_nicht_im_protokoll() {
        assert_eq!(furs_protokoll("  text \"mein Geheimnis\""), "text …");
        assert_eq!(furs_protokoll("helfer was steht an?"), "helfer …");
        assert_eq!(furs_protokoll("taste enter"), "taste enter");
        assert_eq!(furs_protokoll(&"x".repeat(300)).len(), 200);
    }

    #[test]
    fn rollen_prueft_die_argumente() {
        assert!(rollen("0.5", "0.5", &[]).is_err());
        assert!(rollen("0.5", "0.5", &["x"]).unwrap_err().contains("Zahl"));
        assert!(rollen("0.5", "0.5", &["1", "2", "3"]).is_err());
    }

    #[test]
    fn unbekannte_tasten_und_zeichen() {
        assert!(taste("strg+quatsch").unwrap_err().contains("strg+quatsch"));
        assert_eq!(kein_weg('\u{1F600}'), format!("{KEIN_WEG} U+1F600"));
    }

    #[test]
    fn nicht_unsere_befehle() {
        assert!(ausfuehren(&["ls", "-la"], "ls -la").is_none());
        assert!(ausfuehren(&["zustand"], "zustand").unwrap().is_err());
    }
}
