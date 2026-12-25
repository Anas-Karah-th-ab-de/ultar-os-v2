//! Gerät fernsteuern (eingebaute Befehle des Entwickler-Zugangs): Bildschirmfoto, Tippen, Wischen, Text, Tasten,
//! Bildschirm öffnen. Weg 1: Fernbedienung der Oberfläche (`/run/ultar/shell.fern`, Handy und PC unter Linux).
//! Weg 2 (Ultar-Kern ohne Unix-Datagramme): Ereignisse direkt in `/dev/input/event0/1` schreiben wie unter Linux.
//! Weg 3 (Desktop-Oberfläche): Seiten öffnen, Zustand und Bildtext über den Bus (`bus.rs`), Text in jeder
//! Belegung der Oberfläche (`eingabe.rs`).

use std::io::Write;
use std::os::unix::fs::FileExt;
use std::time::{Duration, Instant, SystemTime};
use ultar_hal_gfx::fbdev;

use crate::msg::{FOTO_FEST, GEOEFFNET};

const FOTO: &str = "/data/ultar/screen.png";
/// Pointer (absolute position, buttons, wheel) and keyboard of the Ultar kernel.
const MAUS: &str = "/dev/input/event0";
const TASTATUR: &str = "/dev/input/event1";

pub(crate) fn run_dir() -> String {
    std::env::var("ULTAR_RUN").unwrap_or_else(|_| "/run/ultar".into())
}

/// PID der Oberfläche (ultar-shell)
pub(crate) fn shell_pid() -> Option<i32> {
    for e in std::fs::read_dir("/proc").ok()?.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let Ok(pid) = n.parse::<i32>() else { continue };
        let comm = std::fs::read_to_string(format!("/proc/{n}/comm")).unwrap_or_default();
        if comm.trim() == "ultar-shell" {
            return Some(pid);
        }
    }
    None
}

pub(crate) fn mtime(p: &str) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Breite/Höhe aus dem PNG-Kopf
fn png_groesse(p: &str) -> Option<(u32, u32)> {
    let f = std::fs::File::open(p).ok()?;
    let mut b = [0u8; 24];
    f.read_exact_at(&mut b, 0).ok()?;
    (&b[1..4] == b"PNG").then(|| {
        (
            u32::from_be_bytes(b[16..20].try_into().unwrap()),
            u32::from_be_bytes(b[20..24].try_into().unwrap()),
        )
    })
}

/// Bildschirmfoto, immer nach [`FOTO_FEST`]; Antwort „PFAD BREITExHÖHE“.
pub fn bildschirm() -> Result<String, String> {
    fest_ablegen(&bildschirm_roh()?, FOTO_FEST)
}

/// The photo named by the first word of `antwort` at `ziel`, answered as „ziel BxH“.
fn fest_ablegen(antwort: &str, ziel: &str) -> Result<String, String> {
    let quelle = antwort.split_whitespace().next().unwrap_or_default();
    if quelle != ziel {
        let b = std::fs::read(quelle).map_err(|e| format!("{quelle}: {e}"))?;
        fest_schreiben(ziel, &b)?;
    }
    let (w, h) = png_groesse(ziel).ok_or_else(|| format!("{ziel}: kein PNG"))?;
    Ok(format!("{ziel} {w}x{h}\n"))
}

/// Writes `b` to the fixed place `ziel` in the shared `/tmp`, where sessions (another user) may put
/// anything: an entry there – a link as well – is removed first, the new file is created exclusively
/// (`O_EXCL` follows no link; `0644`, sessions read it). Never through a link into another file.
fn fest_schreiben(ziel: &str, b: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt;
    match std::fs::remove_file(ziel) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{ziel}: {e}")),
        _ => {}
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(ziel)
        .and_then(|mut f| f.write_all(b))
        .map_err(|e| format!("{ziel}: {e}"))
}

/// Oberfläche (SIGUSR1 → /data/ultar/screen.png), sonst Bildspeicher /dev/fb0
fn bildschirm_roh() -> Result<String, String> {
    if let Some(pid) = shell_pid() {
        let vorher = mtime(FOTO);
        let _ = ultar_hal_linux::process::send_signal(pid, libc::SIGUSR1);
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(8) {
            std::thread::sleep(Duration::from_millis(100));
            if mtime(FOTO).is_some() && mtime(FOTO) != vorher {
                // fertig geschrieben? (Größe stabil)
                std::thread::sleep(Duration::from_millis(150));
                let (w, h) = png_groesse(FOTO).unwrap_or((0, 0));
                return Ok(format!("{FOTO} {w}x{h}\n"));
            }
        }
        return Err("Oberfläche hat kein Foto geliefert (8 s)".into());
    }
    fb_foto()
}

/// Der Bildspeicher `/dev/fb0` als PNG (schnell gepackt): Bytes, Breite, Höhe.
pub fn fb_png() -> Result<(Vec<u8>, u32, u32), String> {
    let f = std::fs::File::open("/dev/fb0").map_err(|e| format!("kein Bildschirm: {e}"))?;
    let (var, fix) = match (fbdev::get_var(&f), fbdev::get_fix(&f)) {
        (Ok(v), Ok(x)) => (v, x),
        _ => return Err("Bildspeicher: ioctl".into()),
    };
    let (w, h, bpp) = (var[0] as usize, var[1] as usize, var[6] as usize);
    let line = fbdev::line_length(&fix) as usize;
    if bpp != 32 || w == 0 || h == 0 {
        return Err(format!("Bildspeicher {w}x{h}x{bpp} nicht unterstützt"));
    }
    let (ro, go, bo) = (var[8], var[11], var[14]);
    let yoff = var[5] as usize;
    let mut roh = vec![0u8; line * h];
    f.read_exact_at(&mut roh, (yoff * line) as u64)
        .map_err(|e| format!("Bildspeicher lesen: {e}"))?;
    let mut rgb = Vec::with_capacity(w * h * 3);
    for zeile in roh.chunks_exact(line) {
        for p in zeile[..w * 4].chunks_exact(4) {
            let p = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
            rgb.extend_from_slice(&[(p >> ro) as u8, (p >> go) as u8, (p >> bo) as u8]);
        }
    }
    let mut out = Vec::with_capacity(w * h / 4);
    let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.write_header()
        .and_then(|mut wr| wr.write_image_data(&rgb))
        .map_err(|e| e.to_string())?;
    Ok((out, w as u32, h as u32))
}

fn fb_foto() -> Result<String, String> {
    let (b, w, h) = fb_png()?;
    fest_schreiben(FOTO_FEST, &b)?;
    Ok(format!("{FOTO_FEST} {w}x{h}\n"))
}

/// Größe des Bildschirms (für Bildpunkt → 0..1): letztes Foto, sonst Bildspeicher
fn groesse() -> Option<(f32, f32)> {
    if let Some((w, h)) = png_groesse(FOTO_FEST).filter(|g| g.0 > 0) {
        return Some((w as f32, h as f32));
    }
    let f = std::fs::File::open("/dev/fb0").ok()?;
    let var = fbdev::get_var(&f).ok()?;
    (var[0] > 0).then(|| (var[0] as f32, var[1] as f32))
}

/// Koordinate: „0.5“ = Anteil, „640“ = Bildpunkt des Fotos
pub(crate) fn koord(x: &str, y: &str) -> Result<(f32, f32), String> {
    let (a, b): (f32, f32) = (
        x.parse().map_err(|_| format!("Zahl? {x}"))?,
        y.parse().map_err(|_| format!("Zahl? {y}"))?,
    );
    if a <= 1.0 && b <= 1.0 && (x.contains('.') || y.contains('.')) {
        return Ok((a.clamp(0.0, 1.0), b.clamp(0.0, 1.0)));
    }
    let (w, h) = groesse().ok_or(
        "Bildschirmgröße unbekannt – erst „bildschirm“ aufrufen oder Anteile (0.0–1.0) angeben",
    )?;
    Ok((
        (a / (w - 1.0).max(1.0)).clamp(0.0, 1.0),
        (b / (h - 1.0).max(1.0)).clamp(0.0, 1.0),
    ))
}

/// Zeile an die Fernbedienung der Oberfläche; false = nicht erreichbar
pub(crate) fn fern(zeilen: &[String]) -> bool {
    let pfad = format!("{}/shell.fern", run_dir());
    let Ok(s) = std::os::unix::net::UnixDatagram::unbound() else {
        return false;
    };
    for z in zeilen {
        if s.send_to(z.as_bytes(), &pfad).is_err() {
            return false;
        }
    }
    true
}

// --- Weg 2: Ereignisse direkt (Ultar-Kern) -------------------------------------------------------

fn ev(typ: u16, code: u16, wert: i32) -> [u8; 24] {
    let mut e = [0u8; 24];
    e[16..18].copy_from_slice(&typ.to_le_bytes());
    e[18..20].copy_from_slice(&code.to_le_bytes());
    e[20..24].copy_from_slice(&wert.to_le_bytes());
    e
}

fn schreibe(dev: &str, evs: &[[u8; 24]]) -> Result<(), String> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .open(dev)
        .map_err(|e| format!("{dev}: {e}"))?;
    let alles: Vec<u8> = evs.iter().flatten().copied().collect();
    f.write_all(&alles).map_err(|e| format!("{dev}: {e}"))
}

const SYN: [u8; 24] = [0; 24];

fn maus_pos(u: f32, v: f32) -> Result<Vec<[u8; 24]>, String> {
    let (w, h) = groesse().ok_or("Bildschirmgröße unbekannt")?;
    Ok(vec![
        ev(3, 0, (u * (w - 1.0)).round() as i32),
        ev(3, 1, (v * (h - 1.0)).round() as i32),
        SYN,
    ])
}

pub(crate) fn ev_tippen(u: f32, v: f32) -> Result<(), String> {
    ev_klick(u, v, 0x110)
}

/// A click of the other mouse button: menus.
pub(crate) fn ev_rechtsklick(u: f32, v: f32) -> Result<(), String> {
    ev_klick(u, v, 0x111)
}

fn ev_klick(u: f32, v: f32, knopf: u16) -> Result<(), String> {
    let mut e = maus_pos(u, v)?;
    e.extend([ev(1, knopf, 1), SYN]);
    schreibe(MAUS, &e)?;
    std::thread::sleep(Duration::from_millis(60));
    schreibe(MAUS, &[ev(1, knopf, 0), SYN])
}

pub(crate) fn ev_wischen(a: (f32, f32), b: (f32, f32), ms: u64) -> Result<(), String> {
    let mut e = maus_pos(a.0, a.1)?;
    e.extend([ev(1, 0x110, 1), SYN]);
    schreibe(MAUS, &e)?;
    let n = 12;
    for i in 1..=n {
        let t = i as f32 / n as f32;
        std::thread::sleep(Duration::from_millis(ms / n));
        schreibe(
            MAUS,
            &maus_pos(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)?,
        )?;
    }
    schreibe(MAUS, &[ev(1, 0x110, 0), SYN])
}

/// Belegung der Hardware-Tastatur wie die Oberfläche sie gemerkt hat (/data/ultar/tastatur), sonst nach Systemsprache
pub(crate) fn deutsch() -> bool {
    match std::fs::read_to_string("/data/ultar/tastatur")
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some("de") => true,
        Some("us") | Some("en") => false,
        _ => std::fs::read_to_string("/data/ultar/settings.toml")
            .map(|s| s.contains("lang = \"de\""))
            .unwrap_or(false),
    }
}

/// Umschalter einer Taste
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mod {
    Keine,
    Umschalt,
    AltGr,
}

/// Zeichen → Linux-Tastencode + Umschalter (US- oder deutsche Belegung, wie die Oberfläche sie auswertet)
pub(crate) fn zeichen_code(c: char, de: bool) -> Option<(u16, Mod)> {
    const US: [(u16, &str, &str); 4] = [
        (2, "1234567890-=", "!@#$%^&*()_+"),
        (16, "qwertyuiop[]", "QWERTYUIOP{}"),
        (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
        (44, "zxcvbnm,./", "ZXCVBNM<>?"),
    ];
    const DE: [(u16, &str, &str); 4] = [
        (2, "1234567890ß´", "!\"§$%&/()=?`"),
        (16, "qwertzuiopü+", "QWERTZUIOPÜ*"),
        (30, "asdfghjklöä^", "ASDFGHJKLÖÄ°"),
        (44, "yxcvbnm,.-", "YXCVBNM;:_"),
    ];
    match c {
        '\n' => return Some((28, Mod::Keine)),
        ' ' => return Some((57, Mod::Keine)),
        '\t' => return Some((15, Mod::Keine)),
        _ => {}
    }
    if de {
        let x = match c {
            '#' => Some((43, Mod::Keine)),
            '\'' => Some((43, Mod::Umschalt)),
            '<' => Some((86, Mod::Keine)),
            '>' => Some((86, Mod::Umschalt)),
            '|' => Some((86, Mod::AltGr)),
            '@' => Some((16, Mod::AltGr)),
            '€' => Some((18, Mod::AltGr)),
            '{' => Some((8, Mod::AltGr)),
            '[' => Some((9, Mod::AltGr)),
            ']' => Some((10, Mod::AltGr)),
            '}' => Some((11, Mod::AltGr)),
            '\\' => Some((12, Mod::AltGr)),
            '~' => Some((27, Mod::AltGr)),
            _ => None,
        };
        if x.is_some() {
            return x;
        }
    } else {
        match c {
            '\\' => return Some((43, Mod::Keine)),
            '|' => return Some((43, Mod::Umschalt)),
            _ => {}
        }
    }
    for (start, lo, hi) in if de { DE } else { US } {
        if let Some(i) = lo.chars().position(|x| x == c) {
            return Some((start + i as u16, Mod::Keine));
        }
        if let Some(i) = hi.chars().position(|x| x == c) {
            return Some((start + i as u16, Mod::Umschalt));
        }
    }
    None
}

pub(crate) fn tasten_name(n: &str) -> Option<(u16, &'static str)> {
    Some(match n {
        "enter" | "eingabe" => (28, "enter"),
        "zurueck" | "zurück" | "back" | "esc" => (1, "zurueck"),
        "loeschen" | "löschen" | "backspace" => (14, "loeschen"),
        "lauter" => (115, "lauter"),
        "leiser" => (114, "leiser"),
        "tab" => (15, ""),
        "hoch" | "up" => (103, ""),
        "runter" | "down" => (108, ""),
        "links" | "left" => (105, ""),
        "rechts" | "right" => (106, ""),
        "home" | "start" => (102, ""),
        "ein" | "power" => (116, ""),
        _ => return None,
    })
}

// --- Befehle --------------------------------------------------------------------------------------

use crate::msg::{EINSTELLUNGEN, FERN_AUS, STEUER_BEFEHLE};

/// Whether an administrator switched remote control on (Settings › Sharing › Remote control for the
/// developer, `sharing.remote_control`). Off by default; read at every command, so switching it off
/// stops the next command.
/// Fernsteuerung eingeschaltet (`sharing.remote_control`)?
pub fn fern_erlaubt() -> bool {
    fernsteuerung_an(EINSTELLUNGEN)
}

fn fernsteuerung_an(datei: &str) -> bool {
    std::fs::read_to_string(datei)
        .map(|t| {
            t.lines()
                .any(|l| l.replace(' ', "") == "\"sharing.remote_control\"=true")
        })
        .unwrap_or(false)
}

/// A remote-control command (`None`: not one of them, the line goes to the shell). Every
/// command that sees or steers the screen needs the switch `sharing.remote_control`.
pub fn befehl(w: &[&str], roh: &str) -> Option<Result<String, String>> {
    let steuer = w.first().is_some_and(|c| STEUER_BEFEHLE.contains(c));
    if steuer && !fernsteuerung_an(EINSTELLUNGEN) {
        return Some(Err(FERN_AUS.into()));
    }
    crate::befehle::ausfuehren(w, roh)
}

/// Phone surface on the Ultar kernel: the page through its door (`shell.goto`), then a photo
/// as the sign that the surface took it.
pub(crate) fn oeffne_ueber_tuer(pid: i32, s: &str, sprache: &str) -> String {
    let _ = std::fs::create_dir_all(run_dir());
    let _ = std::fs::write("/run/ultar/shell.goto", format!("{s} {sprache}"));
    let vorher = mtime(FOTO);
    let _ = ultar_hal_linux::process::send_signal(pid, libc::SIGUSR1);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(8) && mtime(FOTO) == vorher {
        std::thread::sleep(Duration::from_millis(100));
    }
    format!("{GEOEFFNET} {s} (Foto: {FOTO})\n")
}

// --- Eingaben schreiben (Weg 2) -------------------------------------------------------------------

/// Keys with their modifier (Shift, AltGr) into the keyboard device.
pub(crate) fn ev_tasten(codes: &[(u16, Mod)]) -> Result<(), String> {
    let mut folge = Vec::new();
    for &(c, m) in codes {
        let umschalter = match m {
            Mod::Keine => None,
            Mod::Umschalt => Some(crate::eingabe::UMSCHALT),
            Mod::AltGr => Some(crate::eingabe::ALT_GR),
        };
        folge.extend(umschalter.map(|u| (u, 1)));
        folge.extend([(c, 1), (c, 0)]);
        folge.extend(umschalter.map(|u| (u, 0)));
    }
    ev_folge(&folge)
}

/// Key events (code, 1 = down / 0 = up) into the keyboard device, each with its report.
pub(crate) fn ev_folge(folge: &[(u16, i32)]) -> Result<(), String> {
    let e: Vec<[u8; 24]> = folge
        .iter()
        .flat_map(|&(c, v)| [ev(1, c, v), SYN])
        .collect();
    schreibe(TASTATUR, &e)
}

/// Pointer to (u, v), then the wheel steps (`EV_REL` code, value) one report each.
pub(crate) fn ev_rollen(u: f32, v: f32, schritte: &[(u16, i32)]) -> Result<(), String> {
    schreibe(MAUS, &maus_pos(u, v)?)?;
    for &(code, wert) in schritte {
        std::thread::sleep(Duration::from_millis(30));
        schreibe(MAUS, &[ev(2, code, wert), SYN])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foto_nie_durch_eine_verknuepfung() {
        let d = std::env::temp_dir().join(format!("ultar-sshd-foto-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let opfer = d.join("opfer");
        std::fs::write(&opfer, b"bleibt").unwrap();
        let ziel = d.join("bildschirm.png");
        std::os::unix::fs::symlink(&opfer, &ziel).unwrap();
        let ziel = ziel.to_str().unwrap();
        fest_schreiben(ziel, b"neu").unwrap();
        assert_eq!(std::fs::read(&opfer).unwrap(), b"bleibt");
        assert_eq!(std::fs::read(ziel).unwrap(), b"neu");
        assert!(!std::fs::symlink_metadata(ziel)
            .unwrap()
            .file_type()
            .is_symlink());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn fernsteuerung_nur_mit_schalter() {
        let d = std::env::temp_dir().join(format!("ultar-sshd-fern-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("system.toml");
        let f = f.to_str().unwrap();
        assert!(!fernsteuerung_an(f));
        for (wert, an) in [(false, false), (true, true)] {
            std::fs::write(
                f,
                format!("[values]\n\"sharing.remote_control\" = {wert}\n"),
            )
            .unwrap();
            assert_eq!(fernsteuerung_an(f), an);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn neue_befehle_nur_mit_schalter() {
        // the test machine has no /data/ultar/settings/system.toml: the switch is off
        if fern_erlaubt() {
            return;
        }
        for zeile in [
            "rollen 0.5 0.5 3",
            "scroll 0.5 0.5 -1 2",
            "zustand appearance.theme",
            "zustand dienst netd",
            "lesen",
            "taste strg+alt+t",
            "text \u{645}\u{631}\u{62D}\u{628}\u{627}",
            "oeffne appearance",
            "bildschirm",
        ] {
            let w: Vec<&str> = zeile.split_whitespace().collect();
            assert_eq!(befehl(&w, zeile), Some(Err(FERN_AUS.into())), "{zeile}");
        }
    }

    #[test]
    fn foto_immer_am_festen_ort() {
        let d = std::env::temp_dir().join(format!("ussh-foto-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let quelle = d.join("screen.png");
        let mut png = Vec::new();
        let mut enc = png::Encoder::new(&mut png, 3, 2);
        enc.set_color(png::ColorType::Rgb);
        enc.write_header()
            .unwrap()
            .write_image_data(&[0; 18])
            .unwrap();
        std::fs::write(&quelle, &png).unwrap();
        let ziel = d.join("bildschirm.png");
        let ziel = ziel.to_str().unwrap();
        let antwort = format!("{} 3x2\n", quelle.display());
        assert_eq!(
            fest_ablegen(&antwort, ziel).unwrap(),
            format!("{ziel} 3x2\n")
        );
        assert_eq!(
            fest_ablegen(&format!("{ziel} 3x2"), ziel).unwrap(),
            format!("{ziel} 3x2\n")
        );
        assert!(fest_ablegen("/nirgends.png 1x1", ziel).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn koordinaten() {
        assert_eq!(koord("0.5", "0.25").unwrap(), (0.5, 0.25));
        assert!(koord("x", "1").is_err());
    }

    #[test]
    fn tasten() {
        assert_eq!(zeichen_code('a', false), Some((30, Mod::Keine)));
        assert_eq!(zeichen_code('A', false), Some((30, Mod::Umschalt)));
        assert_eq!(zeichen_code('z', false), Some((44, Mod::Keine)));
        assert_eq!(zeichen_code('z', true), Some((21, Mod::Keine)), "QWERTZ");
        assert_eq!(zeichen_code('+', true), Some((27, Mod::Keine)));
        assert_eq!(zeichen_code('/', true), Some((8, Mod::Umschalt)));
        assert_eq!(zeichen_code('@', true), Some((16, Mod::AltGr)));
        assert!(tasten_name("enter").is_some());
        assert!(tasten_name("quatsch").is_none());
    }

    #[test]
    fn ereignis_format() {
        let e = ev(1, 0x110, 1);
        assert_eq!(&e[16..18], &1u16.to_le_bytes());
        assert_eq!(&e[18..20], &0x110u16.to_le_bytes());
        assert_eq!(&e[20..24], &1i32.to_le_bytes());
    }
}
