//! Fernbedienung der alten Oberfläche: die Tür des Entwicklerzugangs (`ultar-sshd`, `steuern.rs`), wenn dort
//! `sharing.remote_control` an ist, und Geräte ohne Bildschirm.
//!
//! * **Eingaben + Steuerung:** Unix-Datagramme an `<RUN>/shell.fern`, nur vom selben Benutzer, je eine Zeile:
//!   `ab x y` · `zieh x y` · `auf` (0..1, logisch) · `zeichen <text>` · `enter` · `loeschen` · `zurueck` ·
//!   `lauter` · `leiser` · `hell <0..100>` · `drehen <0|90|180|270>` · `bildschirm an|aus` ·
//!   `oeffne <bildschirm> [sprache]` · `helfer <text>`.
//! * **Ohne Bildschirm:** `ultar-shell --virtuell [BxH]` (oder automatisch, wenn kein Anzeigegerät da ist)
//!   zeichnet in einen virtuellen Bildschirm.
//!
//! Der erste Geräteverbund (`ultar-verbund`) las hier Bild und Ton und schickte Eingaben anderer Geräte; er ist
//! seit dem 24.12.2026 entfernt, der heutige (`ultar-mesh`) hat seine eigene Fernansicht (`ultar-screend`).

use crate::input::Ev;
use std::collections::VecDeque;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

pub fn run_dir() -> String {
    std::env::var("ULTAR_RUN").unwrap_or_else(|_| "/run/ultar".into())
}

#[derive(Debug, Clone)]
pub enum Steuer {
    Hell(f32),
    Drehen(u16),
    Bildschirm(bool),
    Oeffne(String, Option<String>),
    Helfer(String),
}

static EINGABE: Mutex<VecDeque<Ev>> = Mutex::new(VecDeque::new());
static STEUER: Mutex<VecDeque<Steuer>> = Mutex::new(VecDeque::new());
/// letzte Fern-Eingabe (ms seit Start) – hält den Bildschirm wach
pub static LETZTE: AtomicU64 = AtomicU64::new(0);

/// Empfangs-Faden starten; `wake` ist das Schreibende der Weck-Röhre der Hauptschleife
pub fn start(wake: std::sync::Arc<std::os::fd::OwnedFd>) {
    let dir = run_dir();
    let _ = std::fs::create_dir_all(&dir);
    let pfad = format!("{dir}/shell.fern");
    let _ = std::fs::remove_file(&pfad);
    let sock = match std::os::unix::net::UnixDatagram::bind(&pfad) {
        Ok(s) => s,
        Err(e) => return eprintln!("ultar-shell: Fernbedienung {pfad}: {e}"),
    };
    // who may send is who started the surface, nobody else
    if let Err(e) = std::fs::set_permissions(&pfad, std::fs::Permissions::from_mode(0o600)) {
        let _ = std::fs::remove_file(&pfad);
        return eprintln!("ultar-shell: Fernbedienung {pfad}: {e}");
    }
    std::thread::spawn(move || {
        let mut b = [0u8; 4096];
        let t0 = Instant::now();
        while let Ok(n) = sock.recv(&mut b) {
            for zeile in String::from_utf8_lossy(&b[..n]).lines() {
                verarbeiten(zeile.trim());
            }
            LETZTE.store(t0.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
            let _ = nix::unistd::write(&*wake, &[1u8]);
        }
    });
}

fn zahl(s: Option<&str>) -> Option<f32> {
    s.and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite())
}

pub fn verarbeiten(z: &str) {
    let mut it = z.splitn(2, ' ');
    let cmd = it.next().unwrap_or("");
    let rest = it.next().unwrap_or("").trim();
    let mut w = rest.split_whitespace();
    let ev = |e: Ev| EINGABE.lock().unwrap().push_back(e);
    let st = |s: Steuer| STEUER.lock().unwrap().push_back(s);
    match cmd {
        "ab" | "zieh" => {
            if let (Some(x), Some(y)) = (zahl(w.next()), zahl(w.next())) {
                let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
                ev(if cmd == "ab" {
                    Ev::Down(x, y)
                } else {
                    Ev::Move(x, y)
                });
            }
        }
        "auf" => ev(Ev::Up),
        "zeichen" => rest.chars().for_each(|c| ev(Ev::Char(c))),
        "enter" => ev(Ev::Enter),
        "loeschen" => ev(Ev::Backspace),
        "zurueck" => ev(Ev::Back),
        "lauter" => ev(Ev::VolUp),
        "leiser" => ev(Ev::VolDown),
        "hell" => {
            if let Some(v) = zahl(w.next()) {
                st(Steuer::Hell((v / 100.0).clamp(0.02, 1.0)));
            }
        }
        "drehen" => {
            if let Some(r) = w
                .next()
                .and_then(|v| v.parse::<u16>().ok())
                .filter(|r| [0, 90, 180, 270].contains(r))
            {
                st(Steuer::Drehen(r));
            }
        }
        "bildschirm" => st(Steuer::Bildschirm(w.next() != Some("aus"))),
        "oeffne" => {
            if let Some(n) = w.next() {
                st(Steuer::Oeffne(n.into(), w.next().map(String::from)));
            }
        }
        "helfer" if !rest.is_empty() => st(Steuer::Helfer(rest.chars().take(500).collect())),
        _ => {}
    }
}

/// eingespeiste Eingaben (Koordinaten logisch 0..1)
pub fn eingaben() -> Vec<Ev> {
    EINGABE.lock().unwrap().drain(..).collect()
}

pub fn steuerung() -> Vec<Steuer> {
    STEUER.lock().unwrap().drain(..).collect()
}

/// Größe des virtuellen Bildschirms: Argument, ULTAR_VIRTUELL oder /etc/ultar/virtuell, sonst 1280x800
pub fn virtuell_groesse(arg: Option<&str>) -> (u32, u32) {
    let s = arg
        .map(String::from)
        .or_else(|| std::env::var("ULTAR_VIRTUELL").ok())
        .or_else(|| std::fs::read_to_string("/etc/ultar/virtuell").ok())
        .unwrap_or_default();
    let mut p = s.trim().split(['x', 'X']);
    match (
        p.next().and_then(|v| v.parse().ok()),
        p.next().and_then(|v| v.parse().ok()),
    ) {
        (Some(w), Some(h)) if (160..=7680).contains(&w) && (160..=4320).contains(&h) => (w, h),
        _ => (1280, 800),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zeilen() {
        verarbeiten("ab 0.5 0.25");
        verarbeiten("zieh 2 -1");
        verarbeiten("auf");
        verarbeiten("zeichen hä");
        let e = eingaben();
        assert_eq!(
            e,
            vec![
                Ev::Down(0.5, 0.25),
                Ev::Move(1.0, 0.0),
                Ev::Up,
                Ev::Char('h'),
                Ev::Char('ä')
            ]
        );
        verarbeiten("hell 50");
        verarbeiten("drehen 45");
        verarbeiten("drehen 90");
        verarbeiten("oeffne settings de");
        let s = steuerung();
        assert_eq!(s.len(), 3);
        assert_eq!(virtuell_groesse(Some("800x600")), (800, 600));
        assert_eq!(virtuell_groesse(Some("quatsch")), (1280, 800));
        // was nur der alte Verbund schickte, wirkt nicht mehr
        verarbeiten("browser http://127.0.0.1:1/");
        verarbeiten("datei /etc/passwd");
        assert!(steuerung().is_empty());
    }
}
