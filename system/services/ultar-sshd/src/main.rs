//! ultar-sshd – Entwickler-Zugang (SSH) für Ultar OS.
//!
//! Während der Entwicklung steuert der PC (und Claude auf dem PC) das Gerät darüber: Befehle ausführen,
//! Kernprotokoll und Dienst-Protokolle lesen, Dateien kopieren (SFTP/scp), Gerätedienste weiterleiten
//! (`ssh -L 8080:127.0.0.1:8080`). Läuft gleich auf dem Ultar-Kern (eigener Kern, Linux-ABI) und auf dem Handy.
//!
//! Sicherheit: nur Schlüssel (kein Kennwort), nur wenn eingeschaltet (`/data/ultar/entwickler/an`
//! in the folder of one owner, [`orte`], or `/etc/ultar/entwickler` of a development image),
//! Weiterleitung nur zu 127.0.0.1. SECURITY-AUDIT S-03: the server keeps only three kernel rights,
//! every session runs as its own user without rights ([`sitzung`]), connections end after a sign-in
//! deadline and when idle ([`annahme`]).

mod annahme;
mod befehle;
mod bus;
mod eingabe;
mod fernbild;
mod msg;
mod orte;
mod schalter;
mod sftp;
mod sitzung;
mod steuern;

use russh::keys::ssh_key::{private::Ed25519Keypair, HashAlg, LineEnding};
use russh::keys::{PrivateKey, PublicKey};
use russh::server::{Auth, Msg, PublicKeyOffer, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId, ChannelMsg};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, Mutex};
use ultar_hal_linux::{process, pty};

pub(crate) use orte::Orte;

fn log(s: &str) {
    eprintln!("[entwickler-ssh] {s}");
}

// ------------------------------------------------------------------ Einstellungen

fn eingeschaltet() -> bool {
    Orte::system().eingeschaltet()
}

fn port() -> u16 {
    Orte::system().port()
}

/// Erlaubte Schlüssel: auf der Datenpartition (änderbar) und im Abbild (Bauzeit, `ENTWICKLER_SCHLUESSEL`)
fn schluessel_dateien() -> Vec<PathBuf> {
    Orte::system().schluessel_dateien()
}

fn erlaubte_schluessel() -> Vec<PublicKey> {
    Orte::system()
        .schluessel()
        .into_iter()
        .map(|(k, _)| k)
        .collect()
}

/// Offen ist der Zugang nur eingeschaltet **und** mit mindestens einem erlaubten Schlüssel.
fn aktiv() -> bool {
    eingeschaltet() && !erlaubte_schluessel().is_empty()
}

/// Schreibt ins Protokoll, warum der Zugang gerade zu ist.
fn melde_zu() {
    let o = Orte::system();
    // a folder that is there but does not count (owner, mode, link) closes the access: say why
    if let Some(m) = o
        .mangel()
        .filter(|_| std::fs::symlink_metadata(&o.dir).is_ok())
    {
        log(&format!("Ordner gilt nicht: {m}"));
    }
    if let Some(m) = o.liste_mangel() {
        log(&format!("Liste gilt nicht: {m}"));
    }
    if !eingeschaltet() {
        log("aus (einschalten: ultar-sshd an oder /etc/ultar/entwickler)");
        return;
    }
    log(&format!(
        "kein erlaubter Schlüssel ({}): Zugang bleibt zu",
        schluessel_dateien()
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    ));
}

/// So oft sieht der Dienst nach, ob der Zugang auf- oder zugehen soll (nur Dateien, kein Netz).
const PRUEFTAKT: Duration = Duration::from_secs(2);
/// Ende, wenn der Zugang zugeschaltet wurde: ultar-init startet den Dienst neu (`restart =
/// "on-failure"`), der neue wartet wieder – alle offenen Sitzungen enden mit dem alten Prozess.
const EXIT_ZU: i32 = 75;

/// Wartet ohne offenen Port, bis der Zugang eingeschaltet ist und ein Schlüssel erlaubt ist –
/// etwa nach dem ersten Start, der den Schlüssel aus dem Installer erst einträgt, oder nach
/// `ultar-sshd an` / einem Schlüssel aus der Web-Verwaltung. Kein Neustart nötig.
fn warten_bis_aktiv() {
    let mut gemeldet = false;
    while !aktiv() {
        if !gemeldet {
            melde_zu();
            gemeldet = true;
        }
        std::thread::sleep(PRUEFTAKT);
    }
}

fn schluessel_erlaubt(k: &PublicKey) -> bool {
    erlaubte_schluessel()
        .iter()
        .any(|e| e.key_data() == k.key_data())
}

/// Name des Wirtsschlüssels im Ordner, und wo er sonst liegt (Abbild, flüchtig)
const WIRT: &str = "host_ed25519";
const WIRT_ABBILD: &str = "/etc/ultar/entwickler.host";
const WIRT_RUN: &str = "/run/ultar/entwickler-host_ed25519";

/// Der vorhandene Wirtsschlüssel: aus dem Ordner nur, wenn er gilt (sonst könnte ein fremder Besitzer
/// dem Gerät einen Schlüssel unterschieben, den er kennt)
fn wirtsschluessel_lesen() -> Option<PrivateKey> {
    let o = Orte::system();
    let mut orte = vec![PathBuf::from(WIRT_ABBILD), PathBuf::from(WIRT_RUN)];
    if o.ordner_zaehlt() {
        orte.insert(0, o.dir.join(WIRT));
    }
    orte.iter()
        .find_map(|p| PrivateKey::from_openssh(&std::fs::read_to_string(p).ok()?).ok())
}

/// Wirtsschlüssel laden oder einmalig erzeugen (bleibt über Neustarts gleich, damit der PC ihn wiedererkennt)
fn wirtsschluessel() -> anyhow::Result<PrivateKey> {
    if let Some(k) = wirtsschluessel_lesen() {
        return Ok(k);
    }
    let mut seed = [0u8; 32];
    getrandom::getrandom(&mut seed).map_err(|e| anyhow::anyhow!("Zufall: {e}"))?;
    let k = PrivateKey::from(Ed25519Keypair::from_seed(&seed));
    let text = k.to_openssh(LineEnding::LF)?;
    let o = Orte::system();
    // im Ordner, sonst flüchtig; geht beides nicht, gilt er nur für diesen Lauf
    let wo = if o.ablegen(WIRT, text.as_bytes()).is_ok() {
        Some(o.dir.join(WIRT))
    } else {
        let run = Path::new(WIRT_RUN);
        let _ = std::fs::create_dir_all(run.parent().unwrap_or(Path::new("/")));
        orte::privat_schreiben(run, text.as_bytes())
            .is_ok()
            .then(|| run.to_path_buf())
    };
    if let Some(wo) = wo {
        log(&format!("neuer Wirtsschlüssel: {}", wo.display()));
    }
    Ok(k)
}

// ------------------------------------------------------------------ Eingebaute Befehle

/// Kernprotokoll: Ultar-Kern (/proc/ultar/protokoll) oder Linux (/dev/kmsg, nicht blockierend)
fn kernlog() -> String {
    if let Ok(s) = std::fs::read_to_string("/proc/ultar/protokoll") {
        return s;
    }
    if let Ok(f) = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags_nb()
        .open("/dev/kmsg")
    {
        let mut f = f;
        let mut out = String::new();
        let mut b = vec![0u8; 8192];
        while let Ok(n) = f.read(&mut b) {
            if n == 0 {
                break;
            }
            let z = String::from_utf8_lossy(&b[..n]);
            // "6,1234,567890,-;Nachricht" → "[   0.567890] Nachricht"
            let (kopf, text) = z.split_once(';').unwrap_or(("", &z));
            let us: u64 = kopf
                .split(',')
                .nth(2)
                .and_then(|t| t.parse().ok())
                .unwrap_or(0);
            out += &format!("[{:>5}.{:06}] {}", us / 1_000_000, us % 1_000_000, text);
            if !text.ends_with('\n') {
                out.push('\n');
            }
        }
        return out;
    }
    "kein Kernprotokoll lesbar (/proc/ultar/protokoll, /dev/kmsg)\n".into()
}

trait NichtBlockierend {
    fn custom_flags_nb(&mut self) -> &mut Self;
}
impl NichtBlockierend for std::fs::OpenOptions {
    fn custom_flags_nb(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.custom_flags(libc::O_NONBLOCK)
    }
}

fn lies(p: &str) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn info() -> String {
    let mut s = String::new();
    s += &format!("system: {}", lies("/proc/version"));
    if let Ok(h) = std::fs::read_to_string("/etc/hostname") {
        s += &format!("name: {}", h);
    }
    let up = lies("/proc/uptime");
    s += &format!(
        "laufzeit: {} s\n",
        up.split_whitespace().next().unwrap_or("?")
    );
    for z in lies("/proc/meminfo").lines().take(3) {
        s += &format!("{z}\n");
    }
    s += &format!(
        "kerne: {}\n",
        lies("/proc/cpuinfo").matches("processor").count()
    );
    let sich = lies("/proc/ultar/sicherheit");
    if !sich.is_empty() {
        s += "--- sicherheit ---\n";
        s += &sich;
    }
    let fw = lies("/proc/ultar/firewall");
    if !fw.is_empty() {
        s += "--- firewall ---\n";
        s += &fw;
    }
    s += &format!(
        "entwickler-ssh: port {}, {} schlüssel\n",
        port(),
        erlaubte_schluessel().len()
    );
    s
}

fn hilfe() -> String {
    "Ultar OS – Entwickler-Zugang\n\
     eingebaut (gehen immer, auch ohne Shell):\n\
     \x20 kernlog          Kernprotokoll (Ultar-Kern: /proc/ultar/protokoll, Linux: /dev/kmsg)\n\
     \x20 info             Gerät: Kern, Speicher, Laufzeit, Brandmauer, Sicherheit\n\
     \x20 ultar-hilfe      diese Hilfe\n\
     Gerät steuern (nur mit Einstellungen › Freigabe › Fernsteuerung, sharing.remote_control):\n\
     \x20 bildschirm       Bildschirmfoto → immer /tmp/bildschirm.png, Antwort „PFAD BREITExHÖHE“\n\
     \x20 tippen X Y       tippen (Bildpunkte des Fotos oder Anteile 0.0–1.0)\n\
     \x20 wischen X1 Y1 X2 Y2 [ms]\n\
     \x20 rollen X Y N [W]  Mausrad bei X Y: N Schritte nach unten (negativ: oben), W waagerecht\n\
     \x20 text \"…\"         Text eingeben, auch Arabisch (Belegungen der Oberfläche)\n\
     \x20 taste NAME       enter, zurueck, loeschen, tab, hoch, runter, links, rechts, home, f1–f12 …\n\
     \x20                  oder Kombination: strg+alt+t, alt+links, super\n\
     \x20 oeffne SEITE [sprache]  Seite öffnen (Handy: home, settings …; PC: Einstellungsseite wie wifi, appearance, app:ID)\n\
     \x20 zustand SCHLÜSSEL   Einstellung über den Bus lesen (z. B. appearance.theme)\n\
     \x20 zustand dienst NAME Zustand eines Dienstes (Dienstverwaltung)\n\
     \x20 lesen            Text auf dem Bildschirm (eigene Texterkennung): x y b h sicher text\n\
     \x20 helfer \"…\"       Frage an den Helfer/System-Assistenten\n\
     sonst: jeder Befehl über /bin/sh (z. B. ultar-ctl status, ultar-ctl log ui, cat /proc/ultar/sicherheit)\n\
     Dateien: scp/sftp; Dienste weiterleiten: ssh -L 8080:127.0.0.1:8080 ultar\n"
        .into()
}

const WERKZEUGE: [&str; 16] = [
    "kernlog",
    "info",
    "ultar-hilfe",
    "bildschirm",
    "tippen",
    "wischen",
    "text",
    "taste",
    "oeffne",
    "helfer",
    "tap",
    "swipe",
    "rollen",
    "scroll",
    "zustand",
    "lesen",
];

/// einfacher Befehl ohne Shell-Zeichen (sonst übernimmt /bin/sh mit den Werkzeug-Skripten)
fn einfach(cmd: &str) -> bool {
    !cmd.chars().any(|c| {
        matches!(
            c,
            ';' | '|' | '&' | '>' | '<' | '`' | '$' | '(' | ')' | '\n'
        )
    })
}

/// Werkzeuge als kleine Skripte, damit sie auch in Shell-Zeilen gehen (`tippen 10 20 && bildschirm`)
fn werkzeuge_anlegen() -> Option<String> {
    let exe = std::env::current_exe().ok()?.to_string_lossy().into_owned();
    let sh = shell()?.0;
    let d = format!(
        "{}/entwickler-bin",
        std::env::var("ULTAR_RUN").unwrap_or_else(|_| "/run/ultar".into())
    );
    std::fs::create_dir_all(&d).ok()?;
    for w in WERKZEUGE {
        let p = format!("{d}/{w}");
        let inhalt = format!("#!{sh}\nexec {exe} werkzeug {w} \"$@\"\n");
        if std::fs::write(&p, inhalt).is_ok() {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
        }
    }
    Some(d)
}

static WERKZEUG_DIR: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// eingebauter Befehl → (Ausgabe, Rückgabewert)
fn eingebaut(cmd: &str) -> Option<(String, u32)> {
    if !einfach(cmd) {
        return None;
    }
    let w: Vec<&str> = cmd.split_whitespace().collect();
    if let Some(r) = steuern::befehl(&w, cmd) {
        return Some(match r {
            Ok(t) => (t, 0),
            Err(e) => (format!("fehler: {e}\n"), 1),
        });
    }
    let t = match w.as_slice() {
        ["kernlog"] => Some(kernlog()),
        ["kernlog", n] => {
            let n: usize = n.trim_start_matches('-').parse().unwrap_or(50);
            let k = kernlog();
            let z: Vec<&str> = k.lines().collect();
            Some(z[z.len().saturating_sub(n)..].join("\n") + "\n")
        }
        ["info"] => Some(info()),
        ["ultar-hilfe"] => Some(hilfe()),
        _ => None,
    };
    t.map(|t| (t, 0))
}

// ------------------------------------------------------------------ Prozesse (Rohr oder Pseudo-Terminal)

fn shell() -> Option<(String, Vec<String>)> {
    for s in ["/bin/bash", "/bin/sh", "/usr/bin/bash", "/usr/bin/sh"] {
        if Path::new(s).exists() {
            return Some((s.into(), vec![]));
        }
    }
    for b in ["/bin/busybox", "/usr/bin/busybox"] {
        if Path::new(b).exists() {
            return Some((b.into(), vec!["sh".into()]));
        }
    }
    None
}

#[derive(Clone, Default)]
struct Pty {
    term: String,
    cols: u16,
    rows: u16,
}

enum Ereignis {
    Aus(Vec<u8>),
    Err(Vec<u8>),
    Zu,
    Ende(u32),
}

struct Lauf {
    ein: Option<std::sync::mpsc::Sender<Vec<u8>>>,
    master: Option<OwnedFd>,
    pid: i32,
    rx: mpsc::Receiver<Ereignis>,
    stroeme: usize,
}

fn openpty(p: &Pty) -> std::io::Result<(OwnedFd, OwnedFd)> {
    pty::open(p.rows.max(1), p.cols.max(1))
}

fn leser(mut r: impl Read + Send + 'static, tx: mpsc::Sender<Ereignis>, err: bool) {
    std::thread::spawn(move || {
        let mut b = vec![0u8; 32 * 1024];
        loop {
            match r.read(&mut b) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let d = b[..n].to_vec();
                    if tx
                        .blocking_send(if err {
                            Ereignis::Err(d)
                        } else {
                            Ereignis::Aus(d)
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
        let _ = tx.blocking_send(Ereignis::Zu);
    });
}

fn schreiber(mut w: impl Write + Send + 'static) -> std::sync::mpsc::Sender<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        while let Ok(d) = rx.recv() {
            if w.write_all(&d).and_then(|_| w.flush()).is_err() {
                break;
            }
        }
    });
    tx
}

/// Startet die Shell (oder `cmd`) einer Sitzung: als Sitzungsnutzer ohne Rechte im Heim ([`sitzung`]).
fn starten(
    cmd: Option<&str>,
    pty: Option<&Pty>,
    env: &HashMap<String, String>,
) -> std::io::Result<Lauf> {
    let (prog, mut args) = match shell() {
        Some(s) => s,
        None => {
            // ohne Shell: Befehl direkt ausführen
            let w: Vec<String> = cmd
                .unwrap_or("")
                .split_whitespace()
                .map(String::from)
                .collect();
            if w.is_empty() {
                return Err(std::io::Error::other(
                    "keine Shell auf dem Gerät (/bin/sh) – nur eingebaute Befehle: ultar-hilfe",
                ));
            }
            (w[0].clone(), w[1..].to_vec())
        }
    };
    if shell().is_some() {
        match cmd {
            Some(c) => args.extend(["-c".into(), c.into()]),
            None => args.push("-i".into()),
        }
    }
    let mut c = sitzung::befehl(&prog, &heim());
    c.args(&args).env("SHELL", &prog);
    let pfad = std::env::var("PATH")
        .unwrap_or_else(|_| "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into());
    match WERKZEUG_DIR.get().cloned().flatten() {
        Some(d) => c.env("PATH", format!("{d}:{pfad}")),
        None => c.env("PATH", pfad),
    };
    for (k, v) in env {
        if k == "LANG" || k.starts_with("LC_") || k == "TERM" {
            c.env(k, v);
        }
    }
    if let Some(p) = pty {
        if let Ok((m, s)) = openpty(p) {
            return mit_terminal(c, p, m, s);
        }
        // kein Pseudo-Terminal (Ultar-Kern): weiter mit Rohren, Ausgabe bleibt lesbar
    }
    mit_rohren(c)
}

/// Startet `c` an einem Pseudo-Terminal (`m` Herr, `s` Knecht).
fn mit_terminal(mut c: Command, p: &Pty, m: OwnedFd, s: OwnedFd) -> std::io::Result<Lauf> {
    let (tx, rx) = mpsc::channel(64);
    c.env(
        "TERM",
        if p.term.is_empty() {
            "xterm-256color"
        } else {
            &p.term
        },
    );
    let s0 = s.try_clone()?;
    let s1 = s.try_clone()?;
    c.stdin(Stdio::from(s0))
        .stdout(Stdio::from(s1))
        .stderr(Stdio::from(s));
    pty::make_controlling_terminal(&mut c);
    let mut kind = c.spawn()?;
    drop(c);
    // eigene Kopie: bleibt gültig, auch wenn der Schreiber seine Datei schließt
    let mfd = m.try_clone()?;
    let rf = std::fs::File::from(m.try_clone()?);
    let wf = std::fs::File::from(m);
    leser(rf, tx.clone(), false);
    let pid = kind.id() as i32;
    let txe = tx;
    std::thread::spawn(move || {
        let code = kind.wait().ok().and_then(|s| s.code()).unwrap_or(255) as u32;
        let _ = txe.blocking_send(Ereignis::Ende(code));
    });
    Ok(Lauf {
        ein: Some(schreiber(wf)),
        master: Some(mfd),
        pid,
        rx,
        stroeme: 1,
    })
}

/// Startet `c` mit Rohren für Ein- und Ausgabe (ohne Terminal, SFTP).
fn mit_rohren(mut c: Command) -> std::io::Result<Lauf> {
    let (tx, rx) = mpsc::channel(64);
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // eigene Prozessgruppe wie am Terminal (dort durch `setsid`): [`sitzung::baum_beenden`]
    // findet darüber, was das Programm gestartet hat
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut kind = c.spawn()?;
    let ein = kind.stdin.take().map(schreiber);
    if let Some(r) = kind.stdout.take() {
        leser(r, tx.clone(), false);
    }
    if let Some(r) = kind.stderr.take() {
        leser(r, tx.clone(), true);
    }
    let pid = kind.id() as i32;
    std::thread::spawn(move || {
        let code = kind.wait().ok().and_then(|s| s.code()).unwrap_or(255) as u32;
        let _ = tx.blocking_send(Ereignis::Ende(code));
    });
    Ok(Lauf {
        ein,
        master: None,
        pid,
        rx,
        stroeme: 2,
    })
}

/// Kanal bedienen, bis der Prozess endet und seine Ausgabe vollständig übertragen ist; Daten in beide
/// Richtungen halten die Verbindung offen (`zeit`, [`annahme::LEERLAUF`])
async fn bedienen(channel: Channel<Msg>, mut l: Lauf, zeit: annahme::Zeit) {
    let (mut lesen, schreiben) = channel.split();
    let mut ende: Option<u32> = None;
    let mut offen = l.stroeme;
    loop {
        if offen == 0 {
            if let Some(c) = ende {
                let _ = schreiben.exit_status(c).await;
                break;
            }
        }
        tokio::select! {
            m = lesen.wait() => match m {
                Some(ChannelMsg::Data { data }) => {
                    zeit.regt();
                    if let Some(e) = &l.ein {
                        let _ = e.send(data.to_vec());
                    }
                }
                Some(ChannelMsg::Eof) => {
                    // ohne Terminal: Eingabe schließen (cat > datei endet); mit Terminal ignorieren
                    if l.master.is_none() {
                        l.ein = None;
                    }
                }
                Some(ChannelMsg::WindowChange { col_width, row_height, .. }) => {
                    if let Some(m) = &l.master {
                        let _ = pty::set_window_size(m, row_height as u16, col_width as u16);
                    }
                }
                Some(ChannelMsg::Signal { .. }) => {
                    let _ = process::send_signal(l.pid, libc::SIGTERM);
                }
                Some(_) => {}
                None => {
                    // Gegenseite weg: das Programm beenden, mit allem, was es gestartet hat
                    sitzung::baum_beenden(l.pid);
                    return;
                }
            },
            e = l.rx.recv() => match e {
                Some(Ereignis::Aus(d)) => { zeit.regt(); let _ = schreiben.data_bytes(d).await; }
                Some(Ereignis::Err(d)) => { zeit.regt(); let _ = schreiben.extended_data_bytes(1, d).await; }
                Some(Ereignis::Zu) => offen = offen.saturating_sub(1),
                Some(Ereignis::Ende(c)) => {
                    ende = Some(c);
                    if l.master.is_some() {
                        // Terminal: Nachfahren können den Leser offen halten – kurz nachlaufen lassen
                        let frist = tokio::time::sleep(Duration::from_millis(300));
                        tokio::pin!(frist);
                        loop {
                            tokio::select! {
                                _ = &mut frist => break,
                                e = l.rx.recv() => match e {
                                    Some(Ereignis::Aus(d)) => { let _ = schreiben.data_bytes(d).await; }
                                    Some(Ereignis::Zu) | None => break,
                                    _ => {}
                                },
                            }
                        }
                        offen = 0;
                    }
                }
                None => offen = 0,
            },
        }
    }
    let _ = schreiben.eof().await;
    let _ = schreiben.close().await;
    // was das Programm im Hintergrund zurückließ, endet mit dem Kanal: eine spätere Sitzung
    // könnte es nicht beenden (der Kern erlaubt Signale nur an eigene Nachfahren)
    sitzung::baum_beenden(l.pid);
}

async fn text_senden(channel: Channel<Msg>, text: String, code: u32) {
    let _ = channel
        .data_bytes(text.replace("\n", "\r\n").into_bytes())
        .await;
    let _ = channel.exit_status(code).await;
    let _ = channel.eof().await;
    let _ = channel.close().await;
}

// ------------------------------------------------------------------ SSH-Server

/// Das Heim der Sitzungen, beim Start des Dienstes vorbereitet (sonst `/`)
static HEIM: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn heim() -> PathBuf {
    HEIM.get().cloned().unwrap_or_else(|| PathBuf::from("/"))
}

/// Eine Verbindung ([`annahme::annehmen`])
#[derive(Default)]
pub(crate) struct Verbindung {
    adr: String,
    zeit: annahme::Zeit,
    kanaele: Arc<Mutex<HashMap<ChannelId, Channel<Msg>>>>,
    pty: HashMap<ChannelId, Pty>,
    env: HashMap<String, String>,
}

impl Verbindung {
    pub(crate) fn neu(adr: String, zeit: annahme::Zeit) -> Self {
        Verbindung {
            adr,
            zeit,
            ..Default::default()
        }
    }

    async fn nimm(&self, id: ChannelId) -> Option<Channel<Msg>> {
        self.kanaele.lock().await.remove(&id)
    }
}

impl russh::server::Handler for Verbindung {
    type Error = anyhow::Error;

    async fn auth_publickey_offered(
        &mut self,
        _u: &str,
        o: PublicKeyOffer<'_>,
    ) -> Result<Auth, Self::Error> {
        Ok(if schluessel_erlaubt(o.public_key) {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        k: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        if schluessel_erlaubt(k.public_key) {
            self.zeit.anmelden();
            log(&format!(
                "angemeldet: {user} von {} ({})",
                self.adr,
                k.public_key.fingerprint(HashAlg::Sha256)
            ));
            Ok(Auth::Accept)
        } else {
            log(&format!(
                "abgelehnt: {user} von {} ({})",
                self.adr,
                k.public_key.fingerprint(HashAlg::Sha256)
            ));
            Ok(Auth::reject())
        }
    }

    async fn channel_open_session(
        &mut self,
        ch: Channel<Msg>,
        reply: russh::server::ChannelOpenHandle,
        _s: &mut Session,
    ) -> Result<(), Self::Error> {
        self.kanaele.lock().await.insert(ch.id(), ch);
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        id: ChannelId,
        term: &str,
        cols: u32,
        rows: u32,
        _pw: u32,
        _ph: u32,
        _m: &[(russh::Pty, u32)],
        s: &mut Session,
    ) -> Result<(), Self::Error> {
        self.pty.insert(
            id,
            Pty {
                term: term.into(),
                cols: cols as u16,
                rows: rows as u16,
            },
        );
        s.channel_success(id)?;
        Ok(())
    }

    async fn env_request(
        &mut self,
        id: ChannelId,
        k: &str,
        v: &str,
        s: &mut Session,
    ) -> Result<(), Self::Error> {
        self.env.insert(k.into(), v.into());
        s.channel_success(id)?;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        id: ChannelId,
        data: &[u8],
        s: &mut Session,
    ) -> Result<(), Self::Error> {
        let cmd = String::from_utf8_lossy(data).into_owned();
        log(&format!(
            "befehl ({}): {}",
            self.adr,
            cmd.chars().take(200).collect::<String>()
        ));
        let Some(ch) = self.nimm(id).await else {
            return Ok(s.channel_failure(id)?);
        };
        s.channel_success(id)?;
        if let Some((t, code)) = eingebaut(&cmd) {
            tokio::spawn(async move {
                let _ = ch.data_bytes(t.into_bytes()).await;
                let _ = ch.exit_status(code).await;
                let _ = ch.eof().await;
                let _ = ch.close().await;
            });
            return Ok(());
        }
        let pty = self.pty.get(&id).cloned();
        match starten(Some(&cmd), pty.as_ref(), &self.env) {
            Ok(l) => {
                tokio::spawn(bedienen(ch, l, self.zeit.clone()));
            }
            Err(e) => {
                tokio::spawn(text_senden(ch, format!("ultar-sshd: {e}\n"), 127));
            }
        }
        Ok(())
    }

    async fn shell_request(&mut self, id: ChannelId, s: &mut Session) -> Result<(), Self::Error> {
        log(&format!("shell ({})", self.adr));
        let Some(ch) = self.nimm(id).await else {
            return Ok(s.channel_failure(id)?);
        };
        s.channel_success(id)?;
        let pty = self.pty.get(&id).cloned();
        let gruss = format!(
            "Ultar OS – Entwickler-Zugang ({}). „ultar-hilfe“ zeigt die eingebauten Befehle.\r\n",
            if pty.is_some() {
                "Terminal"
            } else {
                "ohne Terminal"
            }
        );
        let _ = ch.data_bytes(gruss.into_bytes()).await;
        match starten(None, pty.as_ref(), &self.env) {
            Ok(l) => {
                tokio::spawn(bedienen(ch, l, self.zeit.clone()));
            }
            Err(e) => {
                tokio::spawn(text_senden(ch, format!("ultar-sshd: {e}\n"), 127));
            }
        }
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        id: ChannelId,
        name: &str,
        s: &mut Session,
    ) -> Result<(), Self::Error> {
        if name != "sftp" {
            return Ok(s.channel_failure(id)?);
        }
        let Some(ch) = self.nimm(id).await else {
            return Ok(s.channel_failure(id)?);
        };
        s.channel_success(id)?;
        log(&format!("sftp ({})", self.adr));
        // ein eigener Prozess der Sitzung (ohne Rechte), nie der Dienst selbst
        let exe = std::env::current_exe()?;
        let heim = heim();
        let mut c = sitzung::befehl(&exe.to_string_lossy(), &heim);
        c.arg("sftp-server").arg(&heim);
        match mit_rohren(c) {
            Ok(l) => {
                tokio::spawn(bedienen(ch, l, self.zeit.clone()));
            }
            Err(e) => {
                tokio::spawn(text_senden(ch, format!("ultar-sshd: {e}\n"), 127));
            }
        }
        Ok(())
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        ch: Channel<Msg>,
        host: &str,
        port: u32,
        _oa: &str,
        _op: u32,
        reply: russh::server::ChannelOpenHandle,
        _s: &mut Session,
    ) -> Result<(), Self::Error> {
        // Fernbild: die Seite antwortet im Tunnel selbst (kein offener Port auf dem Gerät)
        if matches!(host, "127.0.0.1" | "localhost" | "::1") && port == fernbild::PORT {
            reply.accept().await;
            log(&format!("fernbild ({})", self.adr));
            tokio::spawn(fernbild::bedienen(annahme::Bewegt::neu(
                ch.into_stream(),
                self.zeit.clone(),
            )));
            return Ok(());
        }
        // nur Dienste auf dem Gerät selbst (Sprachmodell, Web-Verwaltung …) – kein Sprungbrett ins Netz
        if !matches!(host, "127.0.0.1" | "localhost" | "::1") || port == 0 || port > 65535 {
            reply
                .reject(russh::ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        }
        let ziel = format!("127.0.0.1:{port}");
        match tokio::net::TcpStream::connect(&ziel).await {
            Ok(mut tcp) => {
                reply.accept().await;
                log(&format!("weiterleitung ({}) → {ziel}", self.adr));
                let zeit = self.zeit.clone();
                tokio::spawn(async move {
                    let mut st = annahme::Bewegt::neu(ch.into_stream(), zeit);
                    let _ = tokio::io::copy_bidirectional(&mut st, &mut tcp).await;
                });
            }
            Err(_) => reply.reject(russh::ChannelOpenFailure::ConnectFailed).await,
        }
        Ok(())
    }

    async fn channel_eof(&mut self, id: ChannelId, s: &mut Session) -> Result<(), Self::Error> {
        // Kanäle ohne laufenden Prozess (noch in der Tabelle) schließen
        if self.kanaele.lock().await.remove(&id).is_some() {
            s.close(id)?;
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ Befehlszeile

/// Stand für die Einstellungen (liest nur: erzeugt keinen Wirtsschlüssel)
fn status() -> String {
    let k = wirtsschluessel_lesen()
        .map(|k| k.public_key().fingerprint(HashAlg::Sha256).to_string())
        .unwrap_or_else(|| "?".into());
    let o = Orte::system();
    format!(
        "entwickler-ssh: {}\nport: {}\nwirtsschlüssel: {}\nerlaubte schlüssel: {}\nordner: {}\n",
        if eingeschaltet() { "an" } else { "aus" },
        port(),
        k,
        erlaubte_schluessel().len(),
        o.mangel().unwrap_or_else(|| o.dir.display().to_string())
    )
}

/// Erlaubt einen Schlüssel: nur in den Ordner seines einen Besitzers (eine Sitzung kann es nicht)
fn schluessel_hinzu(z: &str) -> anyhow::Result<()> {
    let k = PublicKey::from_openssh(z.trim())
        .map_err(|e| anyhow::anyhow!("kein gültiger öffentlicher Schlüssel: {e}"))?;
    if schluessel_erlaubt(&k) {
        println!("schon erlaubt: {}", k.fingerprint(HashAlg::Sha256));
        return Ok(());
    }
    Orte::system().hinzu(&k)?;
    println!("erlaubt: {}", k.fingerprint(HashAlg::Sha256));
    Ok(())
}

/// `ultar-sshd aus`: am Ordner, sonst (aus einer Sitzung, die ihn nicht erreicht) beim Dienst angefragt
fn ausschalten() -> anyhow::Result<()> {
    match Orte::system().schalten(false) {
        Ok(()) => println!("Entwickler-Zugang aus; offene Sitzungen enden in wenigen Sekunden."),
        Err(_) => {
            sitzung::aus_anfragen()?;
            println!("Entwickler-Zugang aus (beim Dienst angefragt); offene Sitzungen enden in wenigen Sekunden.");
        }
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(|s| s.as_str()) {
        Some("status") => {
            print!("{}", status());
            return Ok(());
        }
        Some("an") => {
            Orte::system().schalten(true)?;
            println!(
                "Entwickler-Zugang an (Port {}); wirksam nach wenigen Sekunden (Stand: ultar-sshd status).",
                port()
            );
            return Ok(());
        }
        Some("aus") => return ausschalten(),
        Some("sftp-server") => {
            // der SFTP-Teil einer Sitzung, als ihr eigener Prozess (subsystem_request)
            sftp::stdio(a.get(1).map_or("/", String::as_str))?;
            std::process::exit(0);
        }
        Some("schluessel") => {
            let z = a[1..].join(" ");
            if z.is_empty() {
                anyhow::bail!("ultar-sshd schluessel \"ssh-ed25519 AAAA… name\"");
            }
            return schluessel_hinzu(&z);
        }
        Some("schalter") => {
            // der Schalter sharing.ssh am Systembus (OFFEN-PLAN 7.6): ultar-sshd schalter --bus SOCK
            let sock = a
                .iter()
                .position(|x| x == "--bus")
                .and_then(|i| a.get(i + 1))
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/run/ultar/bus/sshd.sock"));
            return schalter::laufen(&sock);
        }
        Some("kernlog") => {
            print!("{}", kernlog());
            return Ok(());
        }
        Some("werkzeug") => {
            // aus den Werkzeug-Skripten: ultar-sshd werkzeug <name> <argumente…>
            let zeile = a[1..]
                .iter()
                .map(|x| {
                    if x.contains(' ') && a[1] != "text" && a[1] != "helfer" {
                        format!("\"{x}\"")
                    } else {
                        x.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            let w: Vec<&str> = a[1..].iter().map(|s| s.as_str()).collect();
            let r = steuern::befehl(&w, &zeile).map(|r| r.map_err(|e| format!("fehler: {e}\n")));
            let (t, code) = match r {
                Some(Ok(t)) => (t, 0),
                Some(Err(t)) => (t, 1),
                None => match eingebaut(&zeile) {
                    Some(x) => x,
                    None => (format!("unbekannt: {zeile}\n"), 2),
                },
            };
            if code == 0 {
                print!("{t}")
            } else {
                eprint!("{t}")
            }
            std::process::exit(code as i32);
        }
        Some("-h") | Some("--help") | Some("hilfe") => {
            println!("ultar-sshd [--immer] [--port N] | status | an | aus | schluessel \"<öffentlicher Schlüssel>\" | kernlog | schalter [--bus SOCK]");
            return Ok(());
        }
        _ => {}
    }
    dienen(&a)
}

/// Der Dienst: hält nur seine Rechte, bereitet das Heim der Sitzungen vor, wartet auf den Schalter und
/// nimmt dann Verbindungen an.
fn dienen(a: &[String]) -> anyhow::Result<()> {
    match sitzung::dienst_rechte() {
        Ok(t) => log(&t),
        Err(e) => anyhow::bail!(e),
    }
    let heim = sitzung::heim_vorbereiten().unwrap_or_else(|e| {
        log(&format!("Heim der Sitzungen: {e}; Sitzungen beginnen in /"));
        PathBuf::from("/")
    });
    let _ = sitzung::aus_angefragt(&heim);
    let _ = HEIM.set(heim.clone());
    let n = sitzung::alle_beenden();
    if n > 0 {
        log(&format!("{n} Prozesse alter Sitzungen beendet"));
    }
    let immer = a.iter().any(|x| x == "--immer");
    let port = a
        .iter()
        .position(|x| x == "--port")
        .and_then(|i| a.get(i + 1))
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(port);
    if immer {
        if erlaubte_schluessel().is_empty() {
            melde_zu();
            return Ok(());
        }
    } else {
        warten_bis_aktiv();
    }
    let key = wirtsschluessel()?;
    let _ = WERKZEUG_DIR.set(werkzeuge_anlegen());
    log(&format!(
        "Port {port}, Wirtsschlüssel {}",
        key.public_key().fingerprint(HashAlg::Sha256)
    ));
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    rt.block_on(async move {
        let id = russh::SshId::Standard("SSH-2.0-UltarOS_Entwickler".into());
        let dienst = annahme::annehmen(Arc::new(annahme::config(key, id)), port);
        if immer {
            return dienst.await;
        }
        tokio::select! {
            r = dienst => r,
            _ = waechter(heim) => Ok(()),
        }
    })?;
    Ok(())
}

/// Zugeschaltet (`aus`, auch aus einer Sitzung angefragt; Schlüssel entfernt): Port und alle Sitzungen
/// schließen – erst wenn zwei Takte hintereinander zu sind, so dass die Sitzung, die `ultar-sshd aus`
/// ausführt, ihre Antwort noch bekommt (sonst traf der Takt sie manchmal mitten in der Ausgabe).
async fn waechter(heim: PathBuf) {
    let mut zu = false;
    loop {
        tokio::time::sleep(PRUEFTAKT).await;
        if sitzung::aus_angefragt(&heim) {
            log("aus, aus einer Sitzung angefragt");
            if let Err(e) = Orte::system().schalten(false) {
                log(&format!("ausschalten: {e}"));
            }
        }
        let jetzt_zu = !aktiv();
        if jetzt_zu && zu {
            melde_zu();
            sitzung::alle_beenden();
            std::process::exit(EXIT_ZU);
        }
        zu = jetzt_zu;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eingebaute_befehle() {
        assert!(eingebaut("ultar-hilfe").unwrap().0.contains("kernlog"));
        assert_eq!(eingebaut("taste quatsch").unwrap().1, 1);
        assert!(eingebaut("info").is_some());
        assert!(eingebaut("ls -la").is_none());
        assert!(
            eingebaut("text a; bildschirm").is_none(),
            "Shell-Zeile geht an /bin/sh"
        );
    }

    #[test]
    fn schluessel_pruefen() {
        let t = std::env::temp_dir().join(format!("ussh-{}", std::process::id()));
        std::fs::create_dir_all(&t).unwrap();
        // the folder counts only closed to others (orte.rs)
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&t, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::env::set_var("ULTAR_ENTWICKLER_DIR", &t);
        let k = PrivateKey::from(Ed25519Keypair::from_seed(&[7u8; 32]));
        let fremd = PrivateKey::from(Ed25519Keypair::from_seed(&[8u8; 32]));
        assert!(!schluessel_erlaubt(k.public_key()));
        schluessel_hinzu(&k.public_key().to_openssh().unwrap()).unwrap();
        assert!(schluessel_erlaubt(k.public_key()));
        assert!(!schluessel_erlaubt(fremd.public_key()));
        assert!(schluessel_hinzu("ssh-ed25519 kaputt").is_err());
        let w1 = wirtsschluessel().unwrap();
        let w2 = wirtsschluessel().unwrap();
        assert_eq!(
            w1.public_key().key_data(),
            w2.public_key().key_data(),
            "Wirtsschlüssel bleibt gleich"
        );
        assert!(t.join(WIRT).exists(), "im Ordner abgelegt");
        // an/aus: „aus“ gewinnt auch gegen /etc/ultar/entwickler; offen nur mit Schlüssel
        std::fs::write(t.join("an"), b"").unwrap();
        assert!(eingeschaltet());
        assert!(aktiv(), "an und ein Schlüssel: offen");
        std::fs::write(t.join("authorized_keys"), b"").unwrap();
        if !std::path::Path::new("/etc/ultar/entwickler.keys").exists() {
            assert!(!aktiv(), "an, aber kein Schlüssel: zu");
        }
        std::fs::write(t.join("aus"), b"").unwrap();
        assert!(!eingeschaltet());
        assert!(!aktiv());

        let _ = std::fs::remove_dir_all(&t);
    }
}
