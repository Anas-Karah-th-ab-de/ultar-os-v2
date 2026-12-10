use super::*;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

const K1: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB pc-ليلى";
const K2: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgIC laptop";
const K3: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMD abbild";

/// Wie der Dialog antwortet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Art {
    /// Bestätigt, mit einem Grant für genau die Aktion.
    Echt,
    /// Bestätigt, der Grant gilt einer anderen Aktion.
    Fremd,
    /// Abgebrochen.
    Nein,
    /// Bestätigt, aber immer mit derselben Nonce.
    Wieder,
}

struct Fake {
    art: Art,
    gefragt: Vec<(String, ActionSubject)>,
    nonce: u8,
}

impl Dialog for Fake {
    fn bestaetigen(&mut self, wer: &str, subject: &ActionSubject) -> Option<Grant> {
        self.gefragt.push((wer.to_owned(), subject.clone()));
        if self.art != Art::Wieder {
            self.nonce += 1;
        }
        let nonce = [self.nonce; 16];
        match self.art {
            Art::Echt | Art::Wieder => Some(Grant::new(subject, nonce, now_ms())),
            Art::Fremd => Some(Grant::new(
                &ActionSubject::new(ACTION_ON, &[("port", "1")]),
                nonce,
                now_ms(),
            )),
            Art::Nein => None,
        }
    }
}

fn schalter(name: &str, art: Art) -> (Schalter<Fake>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("schalter-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // the folder counts only closed to others (orte.rs)
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let fake = Fake {
        art,
        gefragt: Vec::new(),
        nonce: 0,
    };
    (Schalter::new(Orte::unter(&dir), fake), dir)
}

#[test]
fn einschalten_nur_mit_dem_grant_fuer_genau_diese_aktion() {
    for (art, an) in [(Art::Echt, true), (Art::Fremd, false), (Art::Nein, false)] {
        let (mut s, dir) = schalter(&format!("an-{art:?}"), art);
        let folge = s.wunsch(true, SELBST);
        assert_eq!(s.stand().on, an, "{art:?}");
        assert_eq!(
            folge,
            if an {
                Folge::Fertig
            } else {
                Folge::Zurueck(false)
            }
        );
        let (wer, subject) = &s.dialog.gefragt[0];
        assert_eq!(wer, SELBST);
        assert_eq!(*subject, ActionSubject::new(ACTION_ON, &[("port", "2222")]));
        assert_eq!(dir.join("an").exists(), an);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn ausschalten_ohne_frage_und_aus_gewinnt() {
    let (mut s, dir) = schalter("aus", Art::Nein);
    std::fs::write(dir.join("abbild-an"), b"").unwrap();
    assert!(s.stand().on, "Entwicklungsabbild");
    assert_eq!(s.wunsch(false, SELBST), Folge::Fertig);
    assert!(!s.stand().on);
    assert!(s.dialog.gefragt.is_empty(), "aus braucht keine Frage");
    // schon im gewünschten Stand: keine Frage
    assert_eq!(s.wunsch(false, SELBST), Folge::Fertig);
    assert!(s.dialog.gefragt.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schluessel_nur_nach_grant_und_jeder_grant_nur_einmal() {
    let (mut s, dir) = schalter("schluessel", Art::Echt);
    std::fs::write(dir.join("abbild.keys"), format!("{K3}\n")).unwrap();
    let state = s.hinzu(K1, "app.settings").unwrap();
    assert_eq!(state.keys, 2);
    let (wer, subject) = s.dialog.gefragt.last().unwrap().clone();
    assert_eq!(wer, "app.settings");
    assert_eq!(subject.tool, ACTION_ADD_KEY);
    assert!(subject.args[0].1.starts_with("SHA256:"));
    assert_eq!(subject.args[1].1, "pc-ليلى");
    assert_eq!(s.hinzu(K1, "app.settings"), Err(SshError::Known));
    assert_eq!(s.hinzu("ssh-ed25519 kaputt", "x"), Err(SshError::BadKey));
    let liste = s.liste();
    assert_eq!(liste.keys.len(), 2);
    assert!(!liste.keys[0].fixed && liste.keys[1].fixed);
    // der Schlüssel des Abbilds lässt sich hier nicht zurücknehmen
    assert_eq!(
        s.weg(&liste.keys[1].fingerprint, "x"),
        Err(SshError::UnknownKey)
    );
    // ein abgebrochener Dialog ändert nichts
    s.dialog.art = Art::Nein;
    assert_eq!(s.hinzu(K2, "x"), Err(SshError::NotConfirmed));
    assert_eq!(
        s.weg(&liste.keys[0].fingerprint, "x"),
        Err(SshError::NotConfirmed)
    );
    assert_eq!(s.stand().keys, 2);
    // eine wiederholte Nonce gilt nur einmal
    s.dialog.art = Art::Wieder;
    assert!(s.hinzu(K2, "x").is_ok());
    assert_eq!(
        s.weg(&liste.keys[0].fingerprint, "x"),
        Err(SshError::NotConfirmed),
        "derselbe Grant noch einmal"
    );
    s.dialog.art = Art::Echt;
    assert_eq!(s.weg(&liste.keys[0].fingerprint, "x").unwrap().keys, 2);
    let rest = std::fs::read_to_string(dir.join("authorized_keys")).unwrap();
    assert!(rest.contains("laptop") && !rest.contains("pc-"));
    let _ = std::fs::remove_dir_all(dir);
}

/// Ein Systemdialog am Bus `path`, der jede Frage bestätigt (Grant mit neuer Nonce) und behält.
fn systemdialog(path: &std::path::Path) -> (Arc<Mutex<Vec<Authenticate>>>, Client) {
    use ultar_bus::messages::sysdialog::{AuthenticateReply, SERVICE as DIALOG};
    let gefragt = Arc::new(Mutex::new(Vec::<Authenticate>::new()));
    let dialog = Client::connect(path, ClientOptions::named("dialog")).unwrap();
    let ep = dialog.register(DIALOG).unwrap();
    let (g, n) = (gefragt.clone(), Arc::new(AtomicU8::new(0)));
    std::thread::spawn(move || loop {
        match ep.recv_timeout(Duration::from_millis(20)) {
            Ok(req) => {
                let _ = req.respond::<Authenticate>(|ask| {
                    g.lock().unwrap().push(ask.clone());
                    let nonce = [n.fetch_add(1, Ordering::SeqCst); 16];
                    Ok(AuthenticateReply::to(
                        &ask,
                        AuthResult::Authorized,
                        nonce,
                        now_ms(),
                    ))
                });
            }
            Err(BusError::Timeout) => {}
            Err(_) => return,
        }
    });
    (gefragt, dialog)
}

/// Über einen echten Vermittler: `ssh.add_key` fragt den Systemdialog im Namen des Aufrufers und
/// antwortet erst danach; `ssh.state` wird gehalten.
#[test]
fn ueber_den_bus() {
    use ultar_bus::messages::ssh::SshState;
    use ultar_bus::{Broker, FixedIdentity, Identity, Policy};
    let path = std::env::temp_dir().join(format!("schalter-bus-{}.sock", std::process::id()));
    let dir = std::env::temp_dir().join(format!("schalter-bus-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let auth = Arc::new(FixedIdentity::new(Identity::new("app.settings").unwrap()));
    let _broker = Broker::builder(Policy::allow_all())
        .listen(&path, auth)
        .start()
        .unwrap();
    let (gefragt, _dialog) = systemdialog(&path);
    let mut dienst = Dienst::start(&path, Orte::unter(&dir)).unwrap();
    std::thread::spawn(move || while dienst.schritt().is_ok() {});
    let app = Client::connect(&path, ClientOptions::named("settings")).unwrap();
    let state = app.subscribe::<SshState>().unwrap();
    let done = app
        .call(
            &AddKey {
                line: K2.to_owned(),
            },
            Duration::from_secs(10),
        )
        .unwrap();
    assert_eq!(done.state.keys, 1);
    let ask = gefragt.lock().unwrap()[0].clone();
    assert_eq!(
        ask.app_name, "app.settings",
        "der Dialog nennt den Aufrufer"
    );
    assert_eq!(ask.subject.unwrap().tool, ACTION_ADD_KEY);
    let mut zuletzt = None;
    for _ in 0..100 {
        if let Ok(s) = state.recv_timeout(Duration::from_millis(50)) {
            zuletzt = Some(s);
            if s.keys == 1 {
                break;
            }
        }
    }
    assert_eq!(zuletzt, Some(SshState { on: false, keys: 1 }));
    let _ = std::fs::remove_dir_all(dir);
}
