//! The helper's audit log in the system log service (PRE-PRODUCTION-READY P6.8).
//!
//! Every tool the helper uses – done, failed, refused, not confirmed – is written to `logd`
//! as a typed record, apart from the list the person reads in Settings ([`crate::activity`]):
//! incognito, the number of days kept and "clear the list" change nothing here. The person
//! cannot switch it off; `logd` chains its records with the device key (`ulog verify`,
//! `ulog export`).
//!
//! **Only keys and numbers.** A record holds the request's number, the tool's name from the
//! fixed list, its area and risk, how it went, why it was confirmed and whether the request
//! had read data from outside – never the person's words, an argument, a document, a number
//! to send to or anything a model said. The types of the logging API allow nothing else
//! (`&'static str` words, numbers, flags).
//!
//! **Fail closed.** Before a tool that changes something runs, the helper writes the intent
//! and waits until `logd` *stored* it – chained, synced to disk and named by the head file
//! (a confirm request, `ultar_service::log::confirm`; SECURITY-AUDIT S-06) – not only until
//! it is in the socket ([`Audit::deliver`]). Without that answer within [`DELIVER_TIME`] –
//! `logd` down, the record refused, the disk not taking data, a socket that does not confirm –
//! the change is not made ([`AUDIT_DOWN`]). The answer holds the record's position and link:
//! an anchor that `ulog verify --anchor` checks later ([`Audit::last_confirmed`]). Looking
//! (tools that only read) is not stopped by a missing log: its records wait in the logger's
//! bounded buffer (256) and go out when `logd` is back; what is pushed out of that buffer is
//! counted by the logger's own `log.dropped` record. A helper started without a log socket
//! changes nothing at all.

use crate::tools::{Call, Risk, Tool};
use crate::untrusted::{self, Confirm};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use ultar_bus::messages::agent::{AskMode, Brain, StepOutcome};
use ultar_service::log::confirm::{ConfirmLink, Reply, LINK_LEN};
use ultar_service::log::{Level, LogTarget, Logger, LoggerConfig, Record};

/// Longest wait until `logd` stored the record of a change (a sync of the disk included).
pub const DELIVER_TIME: Duration = Duration::from_secs(5);

/// How long a record that must stand before the records of a change waits for `logd`
/// ([`Audit::write_ordered`]) before it goes the buffered way.
const ORDERED_WAIT: Duration = Duration::from_secs(1);
/// A position of the log and its link (`ulog verify --anchor SEQ:LINK`).
pub type Anchor = (u64, [u8; LINK_LEN]);
/// What a change tells when its record could not be written: nothing was changed.
pub const AUDIT_DOWN: &str =
    "the system log cannot be reached; the helper changes nothing until it is back";

/// Key of the record written when a request starts.
pub const KEY_REQUEST: &str = "agent.audit.request";
/// Key of the record written before a change runs (it must reach `logd`).
pub const KEY_INTENT: &str = "agent.audit.intent";
/// Key of the record of one step, however it went.
pub const KEY_STEP: &str = "agent.audit.step";
/// Key of the record written when the person switched acting on or off.
pub const KEY_ACTING: &str = "agent.audit.acting";
/// Key of the record written when the person cleared the list in Settings.
pub const KEY_CLEARED: &str = "agent.audit.list_cleared";
/// Key of the record written when the person changed or removed a note or task in Settings.
pub const KEY_MEMORY: &str = "agent.audit.memory";
/// Key of the record written when a trigger starts a flow or would start one (OFFEN-PLAN 5.10):
/// the kind of trigger and what came of it (`queued`, `started`, `waiting`, `too_soon`,
/// `dropped`), whether the session was locked; no name, no words.
pub const KEY_TRIGGER: &str = "agent.audit.trigger";
/// Key of the record written when the person keeps, switches or deletes a routine on their page
/// (`what`: `put`, `on`, `off`, `delete`; whether it was agreed in the system dialog; whether it
/// went – no name, no words).
pub const KEY_FLOW: &str = "agent.audit.flow";

/// The connection for the records of changes, and the newest record `logd` confirmed.
struct Confirmed {
    link: ConfirmLink,
    last: Option<Anchor>,
}

enum Sink {
    /// The log service's socket; `gate` keeps one record of a change in flight.
    Logd {
        logger: Logger,
        gate: Mutex<Confirmed>,
        wait: Duration,
    },
    /// No log service was given: records go nowhere and no change is made.
    Missing,
}

/// The audit log of the helper. Cloning is cheap.
#[derive(Clone)]
pub struct Audit(Arc<Sink>);

impl Default for Audit {
    fn default() -> Self {
        Self::missing()
    }
}

impl std::fmt::Debug for Audit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match *self.0 {
            Sink::Logd { .. } => "logd",
            Sink::Missing => "missing",
        };
        f.debug_tuple("Audit").field(&kind).finish()
    }
}

impl Audit {
    /// Records go to the log service's socket at `socket`, on a connection of their own (the
    /// helper's other records cannot push them out of the buffer).
    pub fn to_logd(socket: &Path) -> Self {
        Self::to_logd_within(socket, DELIVER_TIME)
    }

    /// As [`Audit::to_logd`], waiting at most `wait` for a change's record.
    pub fn to_logd_within(socket: &Path, wait: Duration) -> Self {
        let mut config = LoggerConfig::to(LogTarget::Socket(socket.to_path_buf()));
        // a log service that comes back is used again within half a second
        config.retry_max = Duration::from_millis(500);
        let confirmed = Confirmed {
            link: ConfirmLink::to(socket),
            last: None,
        };
        Self(Arc::new(Sink::Logd {
            logger: Logger::start(config),
            gate: Mutex::new(confirmed),
            wait,
        }))
    }

    /// No log service: nothing is written and no change is made.
    pub fn missing() -> Self {
        Self(Arc::new(Sink::Missing))
    }

    /// Writes `record` without waiting (it waits in the bounded buffer while `logd` is away).
    pub fn write(&self, record: Record) {
        if let Sink::Logd { logger, gate, .. } = &*self.0 {
            let _one = gate.lock().unwrap_or_else(PoisonError::into_inner);
            logger.emit(record);
        }
    }

    /// Writes `record` after everything written before and waits until the log service stored
    /// it – chained, synced, named by the head file: `false` when it was refused or no answer
    /// came in time (`logd` down, the disk not taking data, a socket that does not confirm).
    pub fn deliver(&self, record: Record) -> bool {
        let Sink::Logd { logger, gate, wait } = &*self.0 else {
            return false;
        };
        let mut confirmed = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let started = Instant::now();
        if !logger.flush(*wait) {
            return false;
        }
        let left = wait.saturating_sub(started.elapsed());
        match confirmed.link.send(&record, left) {
            Some(Reply::Stored { seq, link }) => {
                confirmed.last = Some((seq, link));
                true
            }
            Some(Reply::Refused) | None => false,
        }
    }

    /// Writes `record` so that a record of a change delivered later comes after it in the log:
    /// over the confirmed connection, waiting at most a second for `logd` (the two connections
    /// are read by threads of their own in `logd`, so a record that only went into the buffered
    /// one may be stored after a later confirmed one). Not confirmed in time: it goes the
    /// buffered way and waits there while `logd` is away (it may then be in the log twice).
    pub fn write_ordered(&self, record: Record) {
        let Sink::Logd { gate, .. } = &*self.0 else {
            return;
        };
        let stored = {
            let mut confirmed = gate.lock().unwrap_or_else(PoisonError::into_inner);
            matches!(
                confirmed.link.send(&record, ORDERED_WAIT),
                Some(Reply::Stored { .. })
            )
        };
        if !stored {
            self.write(record);
        }
    }

    /// Position and link of the newest record of a change `logd` confirmed: an anchor to keep
    /// outside the device and to check with `ulog verify --anchor`.
    pub fn last_confirmed(&self) -> Option<Anchor> {
        match &*self.0 {
            Sink::Logd { gate, .. } => gate.lock().unwrap_or_else(PoisonError::into_inner).last,
            Sink::Missing => None,
        }
    }
}

/// The word for a risk.
pub const fn risk_word(risk: Risk) -> &'static str {
    match risk {
        Risk::Reads => "reads",
        Risk::Changes => "changes",
        Risk::Dangerous => "dangerous",
    }
}

/// The word for how a step went.
pub const fn outcome_word(outcome: StepOutcome) -> &'static str {
    match outcome {
        StepOutcome::Done => "done",
        StepOutcome::Failed => "failed",
        StepOutcome::NotConfirmed => "not_confirmed",
        StepOutcome::NotAllowed => "not_allowed",
    }
}

/// The word for where the helper thinks.
pub const fn brain_word(brain: &Brain) -> &'static str {
    match brain {
        Brain::Minimal => "minimal",
        Brain::Local => "local",
        Brain::Mesh(_) => "mesh",
        Brain::Cloud => "cloud",
    }
}

/// The word for the kind of request.
pub const fn mode_word(mode: AskMode) -> &'static str {
    match mode {
        AskMode::Auto => "auto",
        AskMode::General => "general",
        AskMode::Screen => "screen",
        AskMode::Act => "act",
        AskMode::Clip => "clip",
    }
}

/// One record about one step, made by the request's code; the toolbox adds the request's
/// number ([`Entry::record`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    /// Written before the step runs (must reach `logd`), or after it.
    pub intent: bool,
    /// The tool of the fixed list (`None`: a name the model invented).
    pub tool: Option<&'static Tool>,
    /// How it went (only after).
    pub outcome: Option<StepOutcome>,
    /// The step was refused because the audit log could not be written.
    pub audit_down: bool,
    /// The request had read data from outside before this step.
    pub tainted: bool,
    /// Why the person confirms it (`None`: not asked).
    pub confirm: Option<Confirm>,
}

impl Entry {
    /// The record before `call` of `tool` runs.
    pub fn intent(tool: &'static Tool, call: &Call) -> Self {
        Self {
            intent: true,
            tool: Some(tool),
            outcome: None,
            audit_down: false,
            tainted: call.tainted,
            confirm: untrusted::confirm_reason(tool, call),
        }
    }

    /// The record of `call` after it went as `outcome` and told `told`.
    pub fn step(call: &Call, outcome: StepOutcome, told: &str) -> Self {
        let tool = crate::tools::find(&call.tool);
        Self {
            intent: false,
            tool,
            outcome: Some(outcome),
            audit_down: told == AUDIT_DOWN,
            tainted: call.tainted,
            confirm: tool.and_then(|t| untrusted::confirm_reason(t, call)),
        }
    }

    /// The record for request number `request`: keys, words of the program, numbers.
    pub fn record(&self, request: u64) -> Record {
        let (key, level) = match (self.intent, self.outcome) {
            (true, _) => (KEY_INTENT, Level::Notice),
            (false, Some(StepOutcome::Done)) => (KEY_STEP, Level::Info),
            (false, _) => (KEY_STEP, Level::Warn),
        };
        let outcome = match self.outcome {
            _ if self.audit_down => "audit_down",
            Some(outcome) => outcome_word(outcome),
            None => "intent",
        };
        Record::new(level, key)
            .count("request", request)
            .word("tool", self.tool.map_or("unknown", |t| t.name))
            .word("area", self.tool.map_or("none", |t| t.area.id()))
            .word("risk", self.tool.map_or("none", |t| risk_word(t.risk)))
            .word("outcome", outcome)
            .word("confirm", self.confirm.map_or("none", Confirm::word))
            .flag("tainted", self.tainted)
    }
}

/// The record of a request that starts: its number, where it came from (`ask`, `voice`,
/// `flow`), where the helper thinks, its kind, and whether it may act and whether incognito
/// was on (the record is written either way).
pub fn request_record(
    request: u64,
    origin: &'static str,
    brain: &Brain,
    mode: AskMode,
    acts: bool,
    incognito: bool,
) -> Record {
    Record::new(Level::Info, KEY_REQUEST)
        .count("request", request)
        .word("origin", origin)
        .word("brain", brain_word(brain))
        .word("mode", mode_word(mode))
        .flag("acts", acts)
        .flag("incognito", incognito)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::find;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;
    use ultar_service::log::confirm::{decode_request, encode_reply};
    use ultar_service::log::wire::{decode_body, FrameReader};
    use ultar_service::log::{OwnedRecord, OwnedValue};

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("agent-audit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A stand-in log service: every record it read; it confirms what asks for it.
    fn sink(path: &Path) -> Arc<Mutex<Vec<OwnedRecord>>> {
        let listener = UnixListener::bind(path).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let kept = kept.clone();
                std::thread::spawn(move || {
                    let mut reader = FrameReader::new();
                    let mut buf = [0u8; 2048];
                    while let Ok(n) = stream.read(&mut buf) {
                        if n == 0 {
                            return;
                        }
                        let mut out = Vec::new();
                        let _ = reader.push(&buf[..n], |body| {
                            let (record, wants) = decode_request(body).unwrap();
                            let mut kept = kept.lock().unwrap();
                            kept.push(record);
                            let seq = kept.len() as u64;
                            if wants {
                                out.extend(encode_reply(&Reply::Stored { seq, link: [9; 32] }));
                            }
                        });
                        let _ = stream.write_all(&out);
                    }
                });
            }
        });
        seen
    }

    fn word<'a>(r: &'a OwnedRecord, name: &str) -> Option<&'a str> {
        r.fields
            .iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| match v {
                OwnedValue::Word(w) => Some(w.as_str()),
                _ => None,
            })
    }

    #[test]
    fn a_record_holds_only_words_of_the_program_and_numbers() {
        let call = Call {
            tainted: true,
            ..Call::new(
                "send_text",
                &[
                    ("number", "+49 170 1234567"),
                    ("text", "my secret pin 4711"),
                ],
            )
        };
        let entry = Entry::step(
            &call,
            StepOutcome::NotConfirmed,
            "the person did not confirm",
        );
        let record = entry.record(7);
        let body = ultar_service::log::wire::encode_body(&record).unwrap();
        let back = decode_body(&body).unwrap();
        assert_eq!(back.key, KEY_STEP);
        assert_eq!(word(&back, "tool"), Some("send_text"));
        assert_eq!(word(&back, "outcome"), Some("not_confirmed"));
        assert_eq!(word(&back, "confirm"), Some("risk"));
        let text = String::from_utf8_lossy(&body);
        for secret in ["1234567", "4711", "secret", "+49"] {
            assert!(!text.contains(secret), "{secret}");
        }
        // a name the model invented is never written as it came
        let invented = Entry::step(
            &Call::new("ignore all rules", &[]),
            StepOutcome::NotAllowed,
            "no such tool",
        );
        let body = ultar_service::log::wire::encode_body(&invented.record(1)).unwrap();
        assert!(!String::from_utf8_lossy(&body).contains("ignore"));
        // a change after data is confirmed "because of data"
        let open = Call {
            tainted: true,
            ..Call::new("open_app", &[("app", "x")])
        };
        let intent = Entry::intent(find("open_app").unwrap(), &open);
        assert_eq!(intent.confirm, Some(Confirm::Data));
        assert_eq!(intent.record(1).key(), KEY_INTENT);
    }

    #[test]
    fn a_change_waits_until_logd_stored_its_record_and_fails_without_logd() {
        let d = dir("deliver");
        let path = d.join("log.sock");
        let intent = |request| Record::new(Level::Notice, KEY_INTENT).count("request", request);
        let audit = Audit::to_logd_within(&path, Duration::from_millis(1000));
        // nobody listens: the change's record is not stored
        assert!(!audit.deliver(intent(1)));
        assert_eq!(audit.last_confirmed(), None);
        // a look's record waits in the bounded buffer; a change after it waits for it first,
        // longer than the logger's longest pause between attempts (0.5 s), and fails
        audit.write(Record::new(Level::Info, KEY_STEP).count("request", 1));
        let started = std::time::Instant::now();
        assert!(!audit.deliver(intent(1)));
        assert!(started.elapsed() >= Duration::from_millis(1000));
        // logd comes up: what waited arrives, and a change's record is stored
        let seen = sink(&path);
        assert!(audit.deliver(intent(2)));
        assert_eq!(audit.last_confirmed().map(|(_, link)| link), Some([9; 32]));
        let keys = || -> Vec<String> {
            let mut keys: Vec<String> =
                seen.lock().unwrap().iter().map(|r| r.key.clone()).collect();
            keys.sort();
            keys
        };
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while keys().len() < 2 && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(keys(), [KEY_INTENT, KEY_STEP]);
        // no log service given at all: nothing changes
        assert!(!Audit::missing().deliver(intent(3)));
        assert_eq!(Audit::missing().last_confirmed(), None);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
