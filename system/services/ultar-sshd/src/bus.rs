//! The remote control's way over the bus, for devices whose surface is the desktop shell
//! (PC): read a setting (`zustand KEY`), the state of a service (`zustand dienst NAME`, from
//! the service manager), open a page of Settings or an app through the launcher (`oeffne`),
//! and read the text on the screen with the system's own text recognition (`lesen`).
//!
//! The developer access acts as the shell would on the person's click: it connects to the
//! shell's bus socket ([`BUS_OBERFLAECHE`], identity `system.shell`) and uses only calls the
//! bus policy grants that identity (`settings.get`, `shell.sign`, `launcher.start`,
//! `capture.text`). It changes no setting and opens no port; every command needs the
//! remote-control switch (checked in `steuern` before anything here runs).

use crate::eingabe::{belegungen, Belegung};
use crate::msg::{BUS_OBERFLAECHE, DIENSTE};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::capture::{Text, TextOutcome};
use ultar_bus::messages::launcher::{Role, Start};
use ultar_bus::messages::ocr::TextLine;
use ultar_bus::messages::settings::{Get, SettingValue};
use ultar_bus::{BusError, Client, ClientOptions};

/// Longest wait for an answer (a start waits for the app's cell, reading for the models).
const WARTEN: Duration = Duration::from_secs(20);
/// Longest wait for a setting.
const KURZ: Duration = Duration::from_secs(3);

fn verbinden(sock: &Path) -> Result<Client, String> {
    let mut o = ClientOptions::named("ultar-sshd");
    o.reconnect = false;
    o.io_timeout = KURZ;
    Client::connect(sock, o).map_err(|e| format!("Bus {}: {e}", sock.display()))
}

fn fehler(e: BusError) -> String {
    format!("Bus: {e}")
}

/// The shell's bus socket (`ULTAR_BUS_SOCKET` overrides it, as for `usettings`).
pub fn socket() -> std::path::PathBuf {
    std::env::var_os("ULTAR_BUS_SOCKET")
        .map(Into::into)
        .unwrap_or_else(|| BUS_OBERFLAECHE.into())
}

/// Whether the shell's bus socket is there (a desktop or phone shell runs with the bus).
pub fn da() -> bool {
    socket().exists()
}

/// A setting value as one line of text (lists comma separated, unset: empty).
pub fn wert_text(v: Option<&SettingValue>) -> String {
    match v {
        None => String::new(),
        Some(SettingValue::Flag(b)) => b.to_string(),
        Some(SettingValue::Integer(i)) => i.to_string(),
        Some(SettingValue::Decimal(d)) => d.to_string(),
        Some(SettingValue::Text(t)) => t.clone(),
        Some(SettingValue::List(l)) => l.join(","),
    }
}

fn get(c: &Client, key: &str) -> Result<Option<SettingValue>, String> {
    c.call(&Get { key: key.into() }, KURZ)
        .map(|r| r.value)
        .map_err(fehler)
}

/// `zustand KEY`: `KEY = value` of one setting.
pub fn einstellung(sock: &Path, key: &str) -> Result<String, String> {
    let c = verbinden(sock)?;
    let v = get(&c, key)?;
    Ok(format!("{key} = {}\n", wert_text(v.as_ref())))
}

/// The keyboard layouts to switch through and the active one, as the shell gives them to the
/// compositor (`None`: no bus or no usable value).
pub fn tastatur(sock: &Path) -> Option<(Vec<Belegung>, Belegung)> {
    let c = verbinden(sock).ok()?;
    let text = |k: &str| match get(&c, k) {
        Ok(Some(SettingValue::Text(t))) => Some(t),
        _ => None,
    };
    let eigene = match get(&c, "keyboard.input_languages") {
        Ok(Some(SettingValue::List(l))) => l,
        _ => Vec::new(),
    };
    let liste = belegungen(&eigene, &text("region.keyboard.layouts")?);
    let aktiv = text("region.keyboard.active")
        .and_then(|a| Belegung::von(&a))
        .filter(|a| liste.contains(a))
        .or_else(|| liste.first().copied())?;
    Some((liste, aktiv))
}

/// What `oeffne WORT` starts: (app, uri). `settings`/`einstellungen` → Settings,
/// `app:ID` → that app, `x://…` → the app of the scheme, any other word → that page of
/// Settings (`settings://WORT`).
pub fn ziel(wort: &str) -> (String, Option<String>) {
    if let Some(app) = wort.strip_prefix("app:") {
        return (app.into(), None);
    }
    if let Some((schema, _)) = wort.split_once("://") {
        return (schema.into(), Some(wort.into()));
    }
    match wort {
        "settings" | "einstellungen" => ("settings".into(), None),
        seite => ("settings".into(), Some(format!("settings://{seite}"))),
    }
}

/// `oeffne WORT` through the launcher, like a click in the shell: with the shell's sign, so that
/// the window comes to the front with the keyboard.
pub fn oeffne(sock: &Path, wort: &str) -> Result<String, String> {
    let (app, uri) = ziel(wort);
    let c = verbinden(sock)?;
    let start = Start {
        app: app.clone(),
        role: Role::Ui,
        activation_token: None,
        uri: uri.clone(),
        new_window: false,
    };
    let start = start.signed(&c);
    let r = c.call(&start, WARTEN).map_err(fehler)?;
    Ok(format!(
        "geoeffnet: {app} {} ({}, pid {}, offen {})\n",
        uri.unwrap_or_default(),
        r.state.word(),
        r.pid,
        r.opened
    ))
}

/// One recognised line: `x y w h sure text`.
pub fn zeile(l: &TextLine) -> String {
    format!("{} {} {} {} {} {}\n", l.x, l.y, l.w, l.h, l.sure, l.text)
}

/// `lesen`: the lines of text on the primary screen, from the top down.
pub fn lesen(sock: &Path) -> Result<String, String> {
    let c = verbinden(sock)?;
    match c
        .call(&Text { output: None }, WARTEN)
        .map_err(fehler)?
        .outcome
    {
        TextOutcome::Lines(l) => Ok(l.iter().map(zeile).collect()),
        anders => Err(format!("Texterkennung: {anders:?}")),
    }
}

/// The row of `name` in the service manager's table (`SERVICE STATE PID …`) as
/// `name = STATE`.
pub fn dienst_zeile(tabelle: &str, name: &str) -> Option<String> {
    tabelle.lines().find_map(|l| {
        let mut w = l.split_whitespace();
        (w.next() == Some(name)).then(|| format!("{name} = {}\n", w.next().unwrap_or("?")))
    })
}

/// `zustand dienst NAME`: the state of one service from the service manager.
pub fn dienst(ctl: &Path, name: &str) -> Result<String, String> {
    let mut s = std::os::unix::net::UnixStream::connect(ctl)
        .map_err(|e| format!("{}: {e}", ctl.display()))?;
    let _ = s.set_read_timeout(Some(KURZ));
    s.write_all(b"status\n").map_err(|e| e.to_string())?;
    let _ = s.shutdown(std::net::Shutdown::Write);
    let mut t = String::new();
    s.read_to_string(&mut t).map_err(|e| e.to_string())?;
    dienst_zeile(&t, name).ok_or_else(|| format!("Dienst {name} unbekannt"))
}

/// `zustand …` dispatched: `dienst NAME` or one setting key.
pub fn zustand(w: &[&str]) -> Result<String, String> {
    match w {
        ["dienst", name] | ["service", name] => dienst(Path::new(DIENSTE), name),
        [key] => einstellung(&socket(), key),
        _ => Err("zustand SCHLUESSEL | zustand dienst NAME".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use ultar_bus::messages::capture::TextReply;
    use ultar_bus::messages::launcher::{InstanceState, StartReply};
    use ultar_bus::messages::settings::GetReply;
    use ultar_bus::{Broker, FixedIdentity, Identity, Policy};

    /// A broker on a temporary socket with fake settings, launcher and capture services.
    struct Welt {
        sock: std::path::PathBuf,
        _broker: Broker,
        _dienste: Client,
        gestartet: Arc<std::sync::Mutex<Vec<Start>>>,
    }

    fn welt(name: &str) -> Welt {
        let dir = std::env::temp_dir().join(format!("ussh-bus-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("desktop.sock");
        let id = Arc::new(FixedIdentity::new(Identity::new("system.shell").unwrap()));
        let broker = Broker::builder(Policy::allow_all())
            .listen(&sock, id)
            .start()
            .unwrap();
        let dienste = Client::connect(&sock, ClientOptions::named("fakes")).unwrap();
        let gestartet = Arc::new(std::sync::Mutex::new(Vec::new()));
        fake_settings(&dienste);
        fake_launcher(&dienste, gestartet.clone());
        fake_capture(&dienste);
        Welt {
            sock,
            _broker: broker,
            _dienste: dienste,
            gestartet,
        }
    }

    fn fake_settings(c: &Client) {
        let settings = c.register("settings").unwrap();
        std::thread::spawn(move || {
            while let Ok(req) = settings.recv() {
                let _ = req.respond::<Get>(|g| {
                    let value = match g.key.as_str() {
                        "appearance.theme" => Some(SettingValue::Text("dark".into())),
                        "region.keyboard.layouts" => Some(SettingValue::Text("ar_en".into())),
                        "region.keyboard.active" => Some(SettingValue::Text("en".into())),
                        "sharing.remote_control" => Some(SettingValue::Flag(true)),
                        _ => None,
                    };
                    Ok(GetReply { value })
                });
            }
        });
    }

    fn fake_launcher(c: &Client, log: Arc<std::sync::Mutex<Vec<Start>>>) {
        let launcher = c.register("launcher").unwrap();
        std::thread::spawn(move || {
            while let Ok(req) = launcher.recv() {
                let _ = req.respond::<Start>(|s| {
                    log.lock().unwrap().push(s);
                    Ok(StartReply {
                        state: InstanceState::Running,
                        pid: 42,
                        already: false,
                        opened: true,
                    })
                });
            }
        });
    }

    fn fake_capture(c: &Client) {
        let capture = c.register("capture").unwrap();
        std::thread::spawn(move || {
            while let Ok(req) = capture.recv() {
                let _ = req.respond::<Text>(|_| {
                    let l = TextLine {
                        text: "\u{627}\u{644}\u{645}\u{638}\u{647}\u{631}".into(),
                        x: 10,
                        y: 20,
                        w: 300,
                        h: 24,
                        sure: 93,
                        ..TextLine::default()
                    };
                    Ok(TextReply {
                        outcome: TextOutcome::Lines(vec![l]),
                    })
                });
            }
        });
    }

    #[test]
    fn zustand_liest_die_einstellung_ueber_den_bus() {
        let w = welt("get");
        assert_eq!(
            einstellung(&w.sock, "appearance.theme").unwrap(),
            "appearance.theme = dark\n"
        );
        assert_eq!(
            einstellung(&w.sock, "gibt.es.nicht").unwrap(),
            "gibt.es.nicht = \n"
        );
        assert_eq!(
            tastatur(&w.sock),
            Some((vec![Belegung::Ar, Belegung::En], Belegung::En))
        );
        assert!(einstellung(Path::new("/nirgends/bus.sock"), "x").is_err());
    }

    #[test]
    fn oeffne_startet_die_seite_ueber_den_launcher() {
        let w = welt("start");
        let t = oeffne(&w.sock, "appearance").unwrap();
        assert!(
            t.starts_with("geoeffnet: settings settings://appearance"),
            "{t}"
        );
        oeffne(&w.sock, "app:editor").unwrap();
        let s = w.gestartet.lock().unwrap().clone();
        assert_eq!(s[0].app, "settings");
        assert_eq!(s[0].uri.as_deref(), Some("settings://appearance"));
        assert_eq!(s[0].role, Role::Ui);
        assert_eq!((s[1].app.as_str(), s[1].uri.as_deref()), ("editor", None));
    }

    #[test]
    fn lesen_gibt_die_zeilen_der_texterkennung() {
        let w = welt("lesen");
        assert_eq!(
            lesen(&w.sock).unwrap(),
            "10 20 300 24 93 \u{627}\u{644}\u{645}\u{638}\u{647}\u{631}\n"
        );
    }

    #[test]
    fn ziele_und_werte() {
        assert_eq!(ziel("settings"), ("settings".into(), None));
        assert_eq!(
            ziel("wifi"),
            ("settings".into(), Some("settings://wifi".into()))
        );
        assert_eq!(
            ziel("trash:///"),
            ("trash".into(), Some("trash:///".into()))
        );
        assert_eq!(wert_text(Some(&SettingValue::Flag(true))), "true");
        assert_eq!(
            wert_text(Some(&SettingValue::List(vec!["a".into(), "b".into()]))),
            "a,b"
        );
    }

    #[test]
    fn dienst_aus_der_tabelle() {
        let t = "SERVICE   STATE    PID  RESTARTS UPTIME\nnetd      running  120  0  5m\nbtd  stopped - 0 -\n";
        assert_eq!(dienst_zeile(t, "netd").unwrap(), "netd = running\n");
        assert_eq!(dienst_zeile(t, "btd").unwrap(), "btd = stopped\n");
        assert!(dienst_zeile(t, "net").is_none());
    }
}
