//! Der Schalter des Entwicklerzugangs über den Systembus (OFFEN-PLAN 7.6): `ultar-sshd schalter`.
//!
//! Läuft als eigener Dienst unter ultar-init mit eigener Bus-Kennung (`system.sshd`, eigener
//! Benutzer, ohne Kern-Rechte) – nicht im root-Prozess, der die Sitzungen bedient. Er
//!
//! * folgt der Einstellung `sharing.ssh`: `true` ist der Wunsch einzuschalten. Er fragt dann im
//!   Systemdialog nach dem Kennwort eines Verwalters (`sysdialog.authenticate` Version 2, Subjekt
//!   [`ACTION_ON`] mit dem Port) und schreibt `an` erst, wenn der Grant genau diese Aktion bestätigt,
//!   frisch ist und seine Nonce noch nicht verbraucht war (`sysdialog::grant::Ledger`). Ohne
//!   Bestätigung setzt er die Einstellung zurück. `false` schaltet ohne Frage aus (`aus`);
//! * ändert die Schlüsselliste (`ssh.add_key`, `ssh.remove_key`) ebenso nur nach einem Grant für
//!   genau diesen Schlüssel (Fingerabdruck im Subjekt);
//! * meldet den Stand (`ssh.state`, gehalten) – ultar-init nimmt ihn in `security.state` auf, der
//!   Sperrbildschirm zeigt „SSH-Zugang an“.
//!
//! Die Dateien bleiben die Wahrheit (`ultar-sshd an|aus` an der Konsole wirkt weiter): weicht die
//! Einstellung ab, wird sie dem Stand der Dateien angeglichen.

use crate::Orte;
use russh::keys::ssh_key::HashAlg;
use russh::keys::PublicKey;
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::messages::settings::{Changed, Get, Set, SettingValue};
use ultar_bus::messages::ssh::{
    AddKey, KeyDone, KeyInfo, Keys, KeysReply, RemoveKey, SshError, SshState, ACTION_ADD_KEY,
    ACTION_ON, ACTION_REMOVE_KEY, MAX_KEYS, MAX_KEY_LINE, SERVICE, SETTING,
};
use ultar_bus::messages::sysdialog::grant::{now_ms, Ledger};
use ultar_bus::messages::sysdialog::{
    ActionSubject, AuthResult, Authenticate, Grant, CALL_TIMEOUT_MS,
};
use ultar_bus::{BusError, Client, ClientOptions, ErrorCode, IncomingRequest};

/// Der Weg zum Systemdialog.
pub trait Dialog {
    /// Fragt einen Verwalter, ob `subject` geschehen darf (`wer` hat darum gebeten); der Grant
    /// der Antwort, wenn bestätigt.
    fn bestaetigen(&mut self, wer: &str, subject: &ActionSubject) -> Option<Grant>;
}

/// Der Schalter: Dateien, Systemdialog und die verbrauchten Grants.
pub struct Schalter<D: Dialog> {
    orte: Orte,
    dialog: D,
    ledger: Ledger,
}

/// Was nach einem Wunsch der Einstellung zu tun bleibt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folge {
    /// Nichts: die Dateien stimmen mit dem Wunsch überein.
    Fertig,
    /// Nicht bestätigt: die Einstellung zurück auf diesen Wert.
    Zurueck(bool),
}

fn fehler(e: SshError) -> ErrorCode {
    ErrorCode::Service(e.code())
}

impl<D: Dialog> Schalter<D> {
    /// Ein Schalter über die Dateien in `orte`.
    pub fn new(orte: Orte, dialog: D) -> Self {
        Self {
            orte,
            dialog,
            ledger: Ledger::new(),
        }
    }

    /// Der Stand jetzt.
    pub fn stand(&self) -> SshState {
        self.orte.zustand()
    }

    /// Fragt und prüft den Grant: `true` nur, wenn er genau `subject` bestätigt, nach der Frage
    /// ausgestellt, höchstens eine Minute alt und noch nicht verbraucht ist.
    fn bestaetigt(&mut self, wer: &str, subject: &ActionSubject) -> bool {
        let asked = now_ms();
        let grant = self.dialog.bestaetigen(wer, subject);
        self.ledger
            .spend(grant.as_ref(), subject, asked, now_ms())
            .is_ok()
    }

    /// Die Einstellung wünscht `an`.
    pub fn wunsch(&mut self, an: bool, wer: &str) -> Folge {
        if an == self.orte.eingeschaltet() {
            return Folge::Fertig;
        }
        if !an {
            // ausschalten braucht keine Frage – die sichere Richtung
            return match self.orte.schalten(false) {
                Ok(()) => Folge::Fertig,
                Err(_) => Folge::Zurueck(true),
            };
        }
        let port = self.orte.port().to_string();
        let subject = ActionSubject::new(ACTION_ON, &[("port", &port)]);
        if self.bestaetigt(wer, &subject) && self.orte.schalten(true).is_ok() {
            Folge::Fertig
        } else {
            Folge::Zurueck(false)
        }
    }

    /// Die erlaubten Schlüssel.
    pub fn liste(&self) -> KeysReply {
        KeysReply {
            keys: self
                .orte
                .schluessel()
                .into_iter()
                .map(|(k, fixed)| KeyInfo {
                    fingerprint: k.fingerprint(HashAlg::Sha256).to_string(),
                    comment: k.comment().to_string(),
                    fixed,
                })
                .collect(),
        }
    }

    /// Erlaubt einen Schlüssel nach dem Grant.
    pub fn hinzu(&mut self, line: &str, wer: &str) -> Result<SshState, SshError> {
        if line.len() > MAX_KEY_LINE {
            return Err(SshError::BadKey);
        }
        let k = PublicKey::from_openssh(line.trim()).map_err(|_| SshError::BadKey)?;
        let alle = self.orte.schluessel();
        if alle.iter().any(|(e, _)| e.key_data() == k.key_data()) {
            return Err(SshError::Known);
        }
        if alle.len() >= MAX_KEYS {
            return Err(SshError::Full);
        }
        let fp = k.fingerprint(HashAlg::Sha256).to_string();
        let comment = k.comment().to_string();
        let subject = ActionSubject::new(
            ACTION_ADD_KEY,
            &[("fingerprint", &fp), ("comment", &comment)],
        );
        if !self.bestaetigt(wer, &subject) {
            return Err(SshError::NotConfirmed);
        }
        self.orte.hinzu(&k).map_err(|_| SshError::Storage)?;
        Ok(self.stand())
    }

    /// Nimmt einen Schlüssel der Datenpartition nach dem Grant zurück.
    pub fn weg(&mut self, fingerprint: &str, wer: &str) -> Result<SshState, SshError> {
        let da =
            self.orte.schluessel().into_iter().any(|(k, fixed)| {
                !fixed && k.fingerprint(HashAlg::Sha256).to_string() == fingerprint
            });
        if !da {
            return Err(SshError::UnknownKey);
        }
        let subject = ActionSubject::new(ACTION_REMOVE_KEY, &[("fingerprint", fingerprint)]);
        if !self.bestaetigt(wer, &subject) {
            return Err(SshError::NotConfirmed);
        }
        self.orte.weg(fingerprint).map_err(|_| SshError::Storage)?;
        Ok(self.stand())
    }
}

/// Der Systemdialog über den Bus.
pub struct BusDialog(pub Client);

impl Dialog for BusDialog {
    fn bestaetigen(&mut self, wer: &str, subject: &ActionSubject) -> Option<Grant> {
        let ask = Authenticate {
            app_id: wer.to_owned(),
            app_name: wer.to_owned(),
            action: subject.text(),
            subject: Some(subject.clone()),
        };
        let reply = self
            .0
            .call(&ask, Duration::from_millis(CALL_TIMEOUT_MS))
            .ok()?;
        (reply.result == AuthResult::Authorized)
            .then_some(reply.grant)
            .flatten()
    }
}

/// Die Bus-Kennung, die der Schalter im Dialog nennt, wenn die Einstellung den Wunsch trägt.
pub const SELBST: &str = "system.sshd";
/// So oft sieht der Dienst nach den Dateien (Konsole: `ultar-sshd an|aus`).
const TAKT: Duration = Duration::from_secs(2);
/// Wartezeit auf settingsd.
const KURZ: Duration = Duration::from_secs(3);

/// Der Dienst auf dem Bus: ein Schritt nach dem anderen ([`Dienst::schritt`]).
pub struct Dienst {
    client: Client,
    schalter: Schalter<BusDialog>,
    endpoint: ultar_bus::ServiceEndpoint,
    changes: ultar_bus::TypedSubscription<Changed>,
    gemeldet: Option<SshState>,
    einstellung: Option<bool>,
    zuletzt: Instant,
}

fn flag(v: Option<&SettingValue>) -> Option<bool> {
    match v {
        Some(SettingValue::Flag(b)) => Some(*b),
        // nicht gesetzt: der Vorgabewert des Schemas (aus)
        None => Some(false),
        Some(_) => None,
    }
}

impl Dienst {
    /// Verbindet sich mit dem Bus `sock` und meldet sich als Dienst `ssh` an.
    pub fn start(sock: &Path, orte: Orte) -> Result<Self, BusError> {
        let client = Client::connect(sock, ClientOptions::named("ultar-sshd-schalter"))?;
        let endpoint = client.register(SERVICE)?;
        let changes = client.subscribe::<Changed>()?;
        let schalter = Schalter::new(orte, BusDialog(client.clone()));
        Ok(Self {
            client,
            schalter,
            endpoint,
            changes,
            gemeldet: None,
            einstellung: None,
            zuletzt: Instant::now() - TAKT,
        })
    }

    fn setzen(&mut self, an: bool) {
        let set = Set {
            key: SETTING.to_owned(),
            value: SettingValue::Flag(an),
        };
        if self.client.call(&set, KURZ).is_ok() {
            self.einstellung = Some(an);
        }
    }

    /// Meldet den Stand, wenn er sich geändert hat, und gleicht die Einstellung den Dateien an.
    fn abgleichen(&mut self) {
        let stand = self.schalter.stand();
        if self.gemeldet != Some(stand) && self.client.publish(&stand).is_ok() {
            self.gemeldet = Some(stand);
        }
        if self.einstellung.is_none() {
            let get = Get {
                key: SETTING.to_owned(),
            };
            self.einstellung = self
                .client
                .call(&get, KURZ)
                .ok()
                .and_then(|r| flag(r.value.as_ref()));
        }
        if self.einstellung.is_some_and(|e| e != stand.on) {
            self.setzen(stand.on);
        }
    }

    fn anfrage(&mut self, req: IncomingRequest) {
        let wer = req.caller().to_owned();
        let s = &mut self.schalter;
        let _ = match req.method() {
            "keys" => req.respond::<Keys>(|_| Ok(s.liste())),
            "add_key" => req.respond::<AddKey>(|a| {
                s.hinzu(&a.line, &wer)
                    .map(|state| KeyDone { state })
                    .map_err(fehler)
            }),
            "remove_key" => req.respond::<RemoveKey>(|r| {
                s.weg(&r.fingerprint, &wer)
                    .map(|state| KeyDone { state })
                    .map_err(fehler)
            }),
            _ => req.fail(ErrorCode::UnknownMethod),
        };
    }

    /// Ein Schritt: Anfragen, Änderungen der Einstellung, Blick auf die Dateien.
    pub fn schritt(&mut self) -> Result<(), BusError> {
        match self.endpoint.recv_timeout(Duration::from_millis(200)) {
            Ok(req) => self.anfrage(req),
            Err(BusError::Timeout) => {}
            Err(e) => return Err(e),
        }
        while let Ok(Some(c)) = self.changes.try_recv() {
            if c.key != SETTING {
                continue;
            }
            let Some(an) = flag(Some(&c.value)) else {
                continue;
            };
            self.einstellung = Some(an);
            if let Folge::Zurueck(wert) = self.schalter.wunsch(an, SELBST) {
                self.setzen(wert);
            }
            self.abgleichen();
        }
        if self.zuletzt.elapsed() >= TAKT {
            self.zuletzt = Instant::now();
            self.abgleichen();
        }
        Ok(())
    }
}

/// `ultar-sshd schalter --bus SOCK`: läuft, bis der Bus endet.
pub fn laufen(sock: &Path) -> anyhow::Result<()> {
    let mut d = Dienst::start(sock, Orte::system())
        .map_err(|e| anyhow::anyhow!("Bus {}: {e}", sock.display()))?;
    crate::log("Schalter sharing.ssh am Bus (system.sshd)");
    loop {
        d.schritt()
            .map_err(|e| anyhow::anyhow!("Bus {}: {e}", sock.display()))?;
    }
}

#[cfg(test)]
#[path = "schalter_tests.rs"]
mod tests;
