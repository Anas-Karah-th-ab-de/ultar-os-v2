//! The parts in which the system dialog asks: the publisher's key, an administrator with a password,
//! signed in.

use super::{Run, RUN};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;
use ultar_bus::messages::launcher::{PersonFront, PersonOutcome, PERSON_CALL_SECONDS};
use ultar_bus::Client;

/// The administrator of the Store's part and the password (digits: the same keys in every layout;
/// a throw-away value of this test, as in `desktoptest`).
const ADMIN: (&str, &str) = ("tester", "739104826153");
/// The person's user id (the first the account service gives).
const PERSON: u32 = 1000;
/// The user the authentication service runs as.
const AUTHD_UID: u32 = 813;
const SESSIOND_UID: u32 = 820;

impl Run {
    /// Whether a part runs in which the system dialog asks an administrator.
    pub(super) fn asks(&self) -> bool {
        self.publisher.is_some() || self.behind || self.foreign
    }

    /// What the parts that ask need before the start: the publisher's key, the administrator.
    pub(super) fn prepare(&self) -> Result<(), String> {
        if let Some(key) = &self.publisher {
            self.trust(key)?;
        }
        if self.asks() {
            self.administrator()?;
            self.signed_in()?;
        }
        Ok(())
    }

    /// The Store's part: the publisher's key trusted by the launcher.
    fn trust(&self, key: &Path) -> Result<(), String> {
        let name = key.file_name().ok_or("publisher key without a name")?;
        std::fs::copy(key, self.at("etc/trusted-keys").join(name))
            .map(|_| ())
            .map_err(|e| format!("publisher key {e}"))
    }

    /// The administrator with a password (typed on standard input, never an argument).
    fn administrator(&self) -> Result<(), String> {
        let dir = self.at("data/auth");
        std::fs::create_dir_all(&dir).map_err(|e| format!("auth {e}"))?;
        let mut child = Command::new(self.bin.join("ultar-authd"))
            .arg("--dir")
            .arg(&dir)
            .args(["passwd", ADMIN.0, "--display", "Tester", "--lang", "en"])
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("authd passwd {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            writeln!(stdin, "{0}\n{0}", ADMIN.1).map_err(|e| format!("authd passwd {e}"))?;
        }
        let status = child.wait().map_err(|e| format!("authd passwd {e}"))?;
        if !status.success() {
            return Err(format!("authd passwd ended {status}"));
        }
        own_tree(&dir, AUTHD_UID).map_err(|e| format!("auth {e}"))
    }

    /// The session service finds the administrator signed in, as after a restart of the service
    /// (this run has no lock screen that reports a sign-in).
    fn signed_in(&self) -> Result<(), String> {
        let dir = Path::new(RUN).join("session");
        std::fs::create_dir_all(&dir).map_err(|e| format!("session {e}"))?;
        // who is signed in and who is in front, as `ultar_sessiond::sessions::Sessions` stores it
        // (a service is a layer above this crate)
        let sessions = (vec![ADMIN.0.to_owned()], Some(ADMIN.0.to_owned()));
        ultar_svckit::store::save(&dir.join("sessions"), &sessions)
            .map_err(|e| format!("session {e}"))?;
        own_tree(&dir, SESSIOND_UID).map_err(|e| format!("session {e}"))
    }
}

/// Apps belong to somebody's session (OFFEN-PLAN 1.6): the person of this run signs in, as the
/// session service would have it.
pub fn sign_in(admin: &Client) -> Result<(), String> {
    let person = PersonFront {
        user: ADMIN.0.into(),
        uid: Some(PERSON),
        owner: Some(PERSON),
    };
    let wait = Duration::from_secs(PERSON_CALL_SECONDS);
    match admin.call(&person, wait).map(|r| r.outcome) {
        Ok(PersonOutcome::Done) => Ok(()),
        other => Err(format!("sign in: {other:?}")),
    }
}

fn own_tree(path: &Path, uid: u32) -> std::io::Result<()> {
    std::os::unix::fs::chown(path, Some(uid), Some(uid))?;
    if path.is_dir() {
        for entry in std::fs::read_dir(path)? {
            own_tree(&entry?.path(), uid)?;
        }
    }
    Ok(())
}
