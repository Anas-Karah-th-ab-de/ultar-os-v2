//! The helper's tools for system updates: say the state, look for a newer release.
//!
//! The updater's contract lives in `system/core/ultar-update/src/contract.rs`. The few
//! messages used here are field-for-field copies with the same versions, so they encode
//! identically (postcard, field order) – as `apps/ultar-settings` does; the test below holds
//! the reference bytes of the answer. The helper only looks and asks to look: downloading and
//! installing stay with the person in the settings (an administrator's decision there).

use crate::toolbox::{done, BusTools, CALL_TIME};
use crate::tools::Outcome;
use serde::{Deserialize, Serialize};
use ultar_bus::{Call, Message};

/// Phase of the updater (same order as `ultar_update::contract::Phase`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Nothing runs, nothing is known.
    Idle,
    /// Looking for a newer release.
    Checking,
    /// A newer release exists.
    Available,
    /// It is being downloaded.
    Downloading,
    /// The download waits.
    Paused,
    /// Downloaded and checked, not installed.
    Staged,
    /// Being installed.
    Applying,
    /// Installed; takes effect at the next start.
    RebootRequired,
    /// The new version runs and is being confirmed.
    Verifying,
}

impl Phase {
    /// The phase in words for the model.
    pub fn words(self) -> &'static str {
        match self {
            // nobody looked: "the device is up to date" would be a false comfort
            Phase::Idle => {
                "no newer release is known, but this is what the last look found: whether there is \
                 one now is told by update_check, then updates again"
            }
            Phase::Checking => "looking for a newer release now",
            Phase::Available => "a newer release is available",
            Phase::Downloading => "a newer release is being downloaded",
            Phase::Paused => "the download of a newer release is paused",
            Phase::Staged => "a newer release is downloaded and waits to be installed",
            Phase::Applying => "a newer release is being installed",
            Phase::RebootRequired => {
                "a newer release is installed and takes effect at the next start"
            }
            Phase::Verifying => "the new version runs and is being confirmed",
        }
    }
}

/// The updater's state (`update.progress`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Progress {
    /// Phase.
    pub phase: Phase,
    /// Bytes done.
    pub done: u64,
    /// Bytes in total.
    pub total: u64,
    /// The release the phase is about.
    pub version: Option<String>,
    /// The release closes a serious hole.
    pub critical: bool,
    /// i18n key of the release notes.
    pub notes_key: Option<String>,
    /// i18n key of the last failure.
    pub error_key: Option<String>,
}

/// `update.status`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Status {}

/// Answer to [`Status`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct StatusReply {
    /// The current state.
    pub progress: Progress,
    /// Running version.
    pub current_version: String,
    /// Running slot.
    pub slot: String,
    /// Channel.
    pub channel: String,
    /// Stored rollback floor.
    pub rollback_floor: u64,
    /// The previous version can be started.
    pub previous_startable: bool,
    /// Version in the other slot.
    pub previous_version: Option<String>,
    /// Whether the connection is metered, when known.
    pub metered: Option<bool>,
}

/// `update.check`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Check {}

/// Answer to [`Check`]: accepted, the result follows on `update.progress`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Accepted {}

impl Message for Status {
    const VERSION: u16 = 1;
}
impl Message for StatusReply {
    const VERSION: u16 = 1;
}
impl Message for Check {
    const VERSION: u16 = 1;
}
impl Message for Accepted {
    const VERSION: u16 = 1;
}
impl Call for Status {
    const SERVICE: &'static str = "update";
    const METHOD: &'static str = "status";
    type Reply = StatusReply;
}
impl Call for Check {
    const SERVICE: &'static str = "update";
    const METHOD: &'static str = "check";
    type Reply = Accepted;
}

/// The state in one sentence for the model.
pub fn sentence(s: &StatusReply) -> String {
    let p = &s.progress;
    let mut text = format!(
        "running version {} (channel {}): {}",
        s.current_version,
        s.channel,
        p.phase.words()
    );
    if let Some(version) = &p.version {
        text += &format!(", release {version}");
    }
    if p.critical {
        text += ", it closes a serious security hole";
    }
    if p.total > 0 && matches!(p.phase, Phase::Downloading | Phase::Paused) {
        text += &format!(", {} of {} MB", p.done / 1_000_000, p.total / 1_000_000);
    }
    if p.error_key.is_some() {
        text += "; the last attempt failed";
    }
    text
}

impl BusTools<'_> {
    pub(crate) fn updates(&self) -> Outcome {
        match self.client.call(&Status {}, CALL_TIME) {
            Ok(status) => done(true, &sentence(&status)),
            Err(_) => done(false, "the update service is not reachable"),
        }
    }

    pub(crate) fn update_check(&self) -> Outcome {
        match self.client.call(&Check {}, CALL_TIME) {
            Ok(_) => done(
                true,
                "looking for a newer release; ask for the state of the updates in a moment",
            ),
            Err(_) => done(
                false,
                "the update service did not take the request (busy or not reachable)",
            ),
        }
    }

    pub(crate) fn run_update(&self, tool: &str) -> Option<Outcome> {
        Some(match tool {
            "updates" => self.updates(),
            "update_check" => self.update_check(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::TextArg;

    fn status() -> StatusReply {
        StatusReply {
            progress: Progress {
                phase: Phase::Downloading,
                done: 30_000_000,
                total: 90_000_000,
                version: Some("0.9.1".into()),
                critical: true,
                notes_key: None,
                error_key: None,
            },
            current_version: "0.9.0".into(),
            slot: "a".into(),
            channel: "stable".into(),
            rollback_floor: 9000,
            previous_startable: true,
            previous_version: None,
            metered: Some(false),
        }
    }

    #[test]
    fn the_state_in_words() {
        let text = sentence(&status());
        assert!(text.starts_with(
            "running version 0.9.0 (channel stable): a newer release is being downloaded"
        ));
        assert!(
            text.contains("release 0.9.1")
                && text.contains("serious security hole")
                && text.contains("30 of 90 MB")
        );
        // nobody looked for one: the model must not read "up to date" there
        let mut idle = status();
        idle.progress.phase = Phase::Idle;
        let text = sentence(&idle);
        assert!(text.contains("update_check") && !text.contains("up to date"));
    }

    /// A small model only asks again (test VM, 25.12.2026): the person then reads their own
    /// language, not the sentence for the model.
    #[test]
    fn the_person_reads_every_phase_in_their_language() {
        let key = |phase: Phase| {
            let mut now = status();
            now.progress.phase = phase;
            let text = crate::plain::said("updates", &sentence(&now));
            assert!(text
                .iter()
                .all(|t| t.args == [TextArg::Verbatim("0.9.0".to_owned())]));
            text.map(|t| t.key.replace("agent.tells.update_", ""))
        };
        use Phase::*;
        assert_eq!(key(Idle).as_deref(), Some("none"));
        for new in [Available, Downloading, Paused, Staged, Applying] {
            assert_eq!(key(new).as_deref(), Some("new"), "{new:?}");
        }
        assert_eq!(key(RebootRequired).as_deref(), Some("restart"));
        // on its way: the model says it
        assert_eq!((key(Checking), key(Verifying)), (None, None));
    }

    /// The copy encodes exactly as the updater's own type does.
    #[test]
    fn the_copy_encodes_as_the_updaters_contract() {
        use ultar_update::contract as real;
        let mine = status();
        let theirs = real::StatusReply {
            progress: real::Progress {
                phase: real::Phase::Downloading,
                done: 30_000_000,
                total: 90_000_000,
                version: Some("0.9.1".into()),
                critical: true,
                notes_key: None,
                error_key: None,
            },
            current_version: "0.9.0".into(),
            slot: "a".into(),
            channel: "stable".into(),
            rollback_floor: 9000,
            previous_startable: true,
            previous_version: None,
            metered: Some(false),
        };
        // same fields of the same kinds in the same order (the bus encodes by position)
        assert_eq!(
            serde_json::to_string(&mine).unwrap(),
            serde_json::to_string(&theirs).unwrap()
        );
        assert_eq!(Phase::Verifying as u8, real::Phase::Verifying as u8);
        assert_eq!(Phase::Paused as u8, real::Phase::Paused as u8);
        assert_eq!(<Status as Call>::METHOD, <real::Status as Call>::METHOD);
        assert_eq!(<Check as Call>::SERVICE, <real::Check as Call>::SERVICE);
    }
}
