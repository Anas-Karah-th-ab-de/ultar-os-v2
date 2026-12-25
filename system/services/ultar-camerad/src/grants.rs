//! Which of the system's own apps the person allowed the camera (OFFEN-PLAN 7.10).
//!
//! An app of the system that declares the camera gets the service's socket from the launcher,
//! but no pictures until the person said yes for this app: the service asks in the system
//! dialog (`sysdialog.permission`, [`Permission::Camera`]) when the app wakes it
//! (`camera.prepare`). "Always" is kept in a file of the service (one launcher id per line);
//! "this time" lasts until the app's last stream ends; "no" and no answer keep nothing – the
//! app may ask again with "Try again". The answers are those of the person in front: each has a
//! file of their own ([`ultar_svckit::person`], OFFEN-PLAN 1.6).
//!
//! [`Permission::Camera`]: ultar_bus::messages::sysdialog::Permission::Camera

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::sysdialog::Decision;
use ultar_svckit::person::{own_file, InFront};

/// Most apps kept as "always".
pub const MAX_KEPT: usize = 256;
/// Longest launcher id in the file.
const MAX_ID: usize = 64;

/// Whether `id` is a launcher id as the file keeps it (no line breaks, no path parts).
pub fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

/// The answers of the person in front for the system's own apps.
#[derive(Debug, Default, Clone)]
pub struct Grants {
    /// The file of the device as a whole, beside which everybody's own lies.
    device: Option<PathBuf>,
    /// Whose answers these are.
    front: InFront,
    /// Where "always" is kept (`None`: only while the service runs – tests, development).
    file: Option<PathBuf>,
    always: BTreeSet<String>,
    once: BTreeSet<String>,
}

impl Grants {
    /// The answers kept in `device`, nobody being in front yet.
    pub fn load(device: Option<PathBuf>) -> Grants {
        Grants::of(device, InFront::default())
    }

    /// Follows `session.state`; `true` when somebody else is in front now: from here on the
    /// answers are theirs, nothing of the person before counts, not even "this time".
    pub fn follow(&mut self, state: SessionState) -> bool {
        let changed = self.front.follow(state);
        if changed {
            *self = Grants::of(self.device.take(), self.front.clone());
        }
        changed
    }

    /// The folder in which everybody's own answers lie.
    pub fn folder(&self) -> Option<&Path> {
        self.device.as_deref()?.parent()
    }

    /// Whose answers these are.
    pub fn person(&self) -> &InFront {
        &self.front
    }

    /// The answers of `front` (a missing file: nobody yet; lines that are no launcher id are
    /// left out).
    fn of(device: Option<PathBuf>, front: InFront) -> Grants {
        let file = device.as_deref().and_then(|d| own_file(d, front.user()));
        let always = file
            .as_deref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|text| {
                text.lines()
                    .map(str::trim)
                    .filter(|l| id_ok(l))
                    .take(MAX_KEPT)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Grants {
            device,
            front,
            file,
            always,
            once: BTreeSet::new(),
        }
    }

    /// Whether the app `id` may have pictures now.
    pub fn allows(&self, id: &str) -> bool {
        self.always.contains(id) || self.once.contains(id)
    }

    /// Takes the person's `decision` for `id` (`None`: no answer). `true` when the app may
    /// have pictures now.
    pub fn decide(&mut self, id: &str, decision: Option<Decision>) -> bool {
        if !id_ok(id) {
            return false;
        }
        match decision {
            Some(Decision::AllowAlways) if self.always.len() < MAX_KEPT => {
                self.always.insert(id.to_owned());
                // kept in memory even when the file cannot be written: the person said yes
                let _ = self.save();
                true
            }
            Some(Decision::AllowAlways | Decision::AllowOnce) => {
                self.once.insert(id.to_owned());
                true
            }
            Some(Decision::Deny) | None => false,
        }
    }

    /// The app's last stream ended: "this time" is over.
    pub fn ended(&mut self, id: &str) {
        self.once.remove(id);
    }

    /// The apps allowed "always", sorted.
    pub fn always(&self) -> Vec<String> {
        self.always.iter().cloned().collect()
    }

    /// The person takes the camera of `id` back. `false`: no launcher id, or it could not be
    /// written down – the app has it no more now, but would again after a restart.
    pub fn forget(&mut self, id: &str) -> bool {
        self.once.remove(id);
        let kept = self.always.remove(id);
        id_ok(id) && (!kept || self.save().is_ok())
    }

    /// Writes "always" whole (a new file, then renamed over the old one).
    fn save(&self) -> std::io::Result<()> {
        let Some(file) = self.file.as_deref() else {
            return Ok(());
        };
        let next = with_suffix(file);
        {
            let mut out = std::fs::File::create(&next)?;
            for id in &self.always {
                writeln!(out, "{id}")?;
            }
            out.sync_all()?;
        }
        std::fs::rename(&next, file)
    }
}

fn with_suffix(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".neu");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_is_kept_and_this_time_ends_with_the_stream() {
        let dir = std::env::temp_dir().join(format!("camerad-grants-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("apps");
        let mut g = Grants::load(Some(file.clone()));
        assert!(!g.allows("camera"), "nobody before the person said yes");
        assert!(!g.decide("camera", Some(Decision::Deny)));
        assert!(!g.decide("camera", None), "no answer is no");
        assert!(!g.allows("camera"));
        assert!(g.decide("scanner", Some(Decision::AllowOnce)));
        assert!(g.allows("scanner"));
        g.ended("scanner");
        assert!(!g.allows("scanner"), "this time only");
        assert!(g.decide("camera", Some(Decision::AllowAlways)));
        g.ended("camera");
        assert!(g.allows("camera"));
        let again = Grants::load(Some(file.clone()));
        assert!(again.allows("camera") && !again.allows("scanner"), "kept");
        std::fs::write(&file, "camera\n../x\n\nA\nweb\n").unwrap();
        let read = Grants::load(Some(file));
        assert!(read.allows("camera") && read.allows("web") && !read.allows("../x"));
        assert!(!read.allows("A"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_was_taken_back_stays_taken_back() {
        let dir = std::env::temp_dir().join(format!("camerad-forget-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("apps");
        let mut g = Grants::load(Some(file.clone()));
        g.decide("camera", Some(Decision::AllowAlways));
        g.decide("scanner", Some(Decision::AllowAlways));
        g.decide("web", Some(Decision::AllowOnce));
        assert_eq!(g.always(), ["camera", "scanner"]);
        assert!(g.forget("camera") && g.forget("web") && g.forget("never-asked"));
        assert!(!g.allows("camera") && !g.allows("web") && g.allows("scanner"));
        assert_eq!(Grants::load(Some(file)).always(), ["scanner"]);
        assert!(!g.forget("../x"));
        // it cannot be written down: said, and gone at least for now
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!g.forget("scanner") && !g.allows("scanner"));
    }

    /// Everybody answers for themselves (OFFEN-PLAN 1.6); what was allowed before people were
    /// told apart is the first person's.
    #[test]
    fn each_person_has_their_own_answers() {
        let front = |user: Option<&str>| SessionState {
            user: user.map(str::to_owned),
            signed_in: Vec::new(),
        };
        let dir = std::env::temp_dir().join(format!("camerad-people-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("apps");
        std::fs::write(&file, "camera\n").unwrap();
        let mut g = Grants::load(Some(file));
        assert!(g.follow(front(Some("anna"))) && g.allows("camera"));
        assert!(g.decide("web", Some(Decision::AllowOnce)));
        assert!(!g.follow(front(Some("anna"))), "still she");
        assert!(g.follow(front(None)) && !g.allows("camera") && !g.allows("web"));
        assert!(g.follow(front(Some("bert"))));
        assert!(!g.allows("camera"), "bert was never asked");
        assert!(g.decide("scanner", Some(Decision::AllowAlways)));
        assert!(g.follow(front(Some("anna"))));
        assert!(g.allows("camera") && !g.allows("scanner") && !g.allows("web"));
        assert!(g.follow(front(Some("bert"))));
        assert_eq!(g.always(), ["scanner"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn launcher_ids_only() {
        assert!(id_ok("camera") && id_ok("foreign.apk-scan"));
        for bad in ["", "a/b", "a\nb", "Camera", &"x".repeat(65)] {
            assert!(!id_ok(bad), "{bad:?}");
        }
        let mut g = Grants::default();
        assert!(!g.decide("a\nb", Some(Decision::AllowAlways)));
    }
}
