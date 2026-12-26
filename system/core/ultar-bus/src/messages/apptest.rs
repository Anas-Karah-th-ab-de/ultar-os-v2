//! Contract of the test mode for one's own applications (`ultar-apptestd`, OFFEN-PLAN 5.16,
//! `docs/archiv/integration/ultar-prueffreigabe.md`).
//!
//! [`StartTest`] names the applications. The service looks up where their names lead and shows an
//! administrator exactly that in the system dialog – names, addresses, ports, pace, number, time;
//! nothing goes out before their password. Then every request passes the gate
//! (`ultar-prueffreigabe`), and an application on the internet is tested only when it shows the
//! person's code at [`PROOF_PATH`]. [`TestState`] follows the test, [`ReadReport`] gives what was
//! found and the journal. Only Settings and the helper call; a test and its report belong to the
//! person in front.

use crate::message::{Call, Message, Text, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "apptest";
/// The texts of the question, the findings and the ends.
pub const PART: ultar_i18n::Part = ultar_i18n::part!("ultar-bus-apptest", "locales/apptest");
/// The action an administrator confirms, a text of [`PART`]: the applications, requests a
/// second, requests in all, minutes.
pub const ACTION: &str = "apptest.ask";
/// Where an application on the internet shows the person's code.
pub const PROOF_PATH: &str = "/.well-known/ultar-test.txt";
/// Most applications of one test.
pub const MAX_APPS: usize = 8;
/// Requests a second when the caller names none.
pub const USUAL_RATE: u32 = 10;
/// Requests in all when the caller names none.
pub const USUAL_REQUESTS: u32 = 2_000;
/// Minutes when the caller names none.
pub const USUAL_MINUTES: u32 = 15;

/// One application to test.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AppToTest {
    /// Its address: `https://shop.example`, `http://127.0.0.1:8080`.
    pub address: String,
    /// More ports to look at, `22,8000-8009`; empty: only the address' own.
    pub ports: String,
}

/// `apptest.start` – ask an administrator and test. 0 in a number: the usual one.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct StartTest {
    /// The applications.
    pub apps: Vec<AppToTest>,
    /// Requests a second.
    pub rate: u32,
    /// Requests in all.
    pub requests: u32,
    /// How long the approval holds, in minutes.
    pub minutes: u32,
}

/// Answer to [`StartTest`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum Started {
    /// The administrator is asked now; [`TestState`] tells how it goes on.
    Asked,
    /// It cannot be asked for: the reason, a text of [`PART`].
    Refused(Text),
}

/// `apptest.stop` – ends the test, or takes the question back. At once and for good.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StopTest {}

/// Answer to [`StopTest`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stopped {
    /// There was one.
    pub ok: bool,
}

/// How a test ended.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// Everything was looked at.
    Done,
    /// Somebody stopped it.
    Stopped,
    /// The administrator said no, or nobody answered.
    Declined,
    /// The approved time was over.
    Over,
    /// The approved number of requests was used up.
    UsedUp,
    /// The tool or the journal failed.
    Failed,
}

impl End {
    /// Its words, a text of [`PART`].
    pub fn text(self) -> Text {
        Text::key(match self {
            End::Done => "apptest.end.done",
            End::Stopped => "apptest.end.stopped",
            End::Declined => "apptest.end.declined",
            End::Over => "apptest.end.over",
            End::UsedUp => "apptest.end.used_up",
            End::Failed => "apptest.end.failed",
        })
    }
}

/// Where a test stands.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    /// There was none for this person.
    #[default]
    None,
    /// The administrator is asked.
    Asking,
    /// It runs.
    Running,
    /// It ended; the report is there.
    Ended(End),
}

/// `apptest.state` – the test of the person in front (retained). Names no application: whoever
/// may know them reads the report.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TestState {
    /// Where it stands.
    pub phase: Phase,
    /// Requests that went out.
    pub sent: u32,
    /// Requests approved.
    pub approved: u32,
    /// What was found so far.
    pub findings: u32,
}

/// How much a finding matters.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Weight {
    /// Only to know.
    Info,
    /// A protection more.
    Low,
    /// Should be changed.
    Medium,
    /// Should be changed now.
    High,
}

/// One thing that was found.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Finding {
    /// How much it matters.
    pub weight: Weight,
    /// Where: `https://shop.example:8443/login` (data from outside, shown verbatim).
    pub place: String,
    /// What, a text of [`PART`].
    pub what: Text,
    /// What helps, a text of [`PART`].
    pub advice: Text,
}

/// One decision of the gate.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct JournalLine {
    /// Milliseconds since the test began.
    pub at_ms: u64,
    /// Host and port asked for.
    pub place: String,
    /// The decision, a text of [`PART`].
    pub decision: Text,
}

/// `apptest.report` – the last test of the person in front.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReadReport {}

/// Answer to [`ReadReport`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Report {
    /// When it began (Unix seconds; 0: there was none).
    pub at: u64,
    /// What was approved, one line an application.
    pub apps: Vec<String>,
    /// How it ended (`None`: it runs).
    pub end: Option<End>,
    /// Requests that went out.
    pub sent: u32,
    /// What was found, the weightiest first.
    pub findings: Vec<Finding>,
    /// The last decisions of the gate, oldest first.
    pub journal: Vec<JournalLine>,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(StartTest, Started, StopTest, Stopped, TestState, ReadReport, Report);

impl Call for StartTest {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "start";
    type Reply = Started;
}

impl Call for StopTest {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "stop";
    type Reply = Stopped;
}

impl Call for ReadReport {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "report";
    type Reply = Report;
}

impl Topic for TestState {
    const TOPIC: &'static str = "apptest.state";
    const RETAINED: bool = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_end_has_its_words_in_each_language() {
        for lang in ["ar", "en", "de"] {
            let mut tr = ultar_i18n::Translator::new(ultar_i18n::Lang::parse(lang).unwrap());
            tr.add_part(&PART).unwrap();
            assert!(tr.t(ACTION).contains("{arg3}"), "{lang}");
            for end in [
                End::Done,
                End::Stopped,
                End::Declined,
                End::Over,
                End::UsedUp,
                End::Failed,
            ] {
                assert!(tr.has(&end.text().key), "{lang} {end:?}");
            }
        }
    }

    /// The dialog gets its numbers as text; each noun stands in the form of its number.
    #[test]
    fn the_question_counts_its_requests_and_minutes() {
        use ultar_i18n::{Arg, Lang, Translator};
        let german = include_str!("../../locales/apptest/de.ftl");
        for (lang, source, numbers, wanted) in [
            (Lang::De, german, ["1", "50", "1"], "höchstens 1 Anfrage je"),
            (
                Lang::De,
                german,
                ["1", "50", "1"],
                "insgesamt, 1 Minute lang.",
            ),
            (
                Lang::De,
                german,
                ["5", "50", "10"],
                "höchstens 5 Anfragen je",
            ),
            (
                Lang::De,
                german,
                ["5", "50", "10"],
                "50 insgesamt, 10 Minuten",
            ),
            (
                Lang::En,
                PART.en,
                ["1", "50", "1"],
                "at most 1 request a second",
            ),
            (Lang::En, PART.en, ["5", "50", "1"], "in all, for 1 minute."),
            (
                Lang::Ar,
                PART.ar,
                ["5", "50", "10"],
                "أقصى 5 طلبات في الثانية",
            ),
            (Lang::Ar, PART.ar, ["5", "50", "10"], "لمدة 10 دقائق."),
            (
                Lang::Ar,
                PART.ar,
                ["20", "50", "2"],
                "أقصى 20 طلبًا في الثانية",
            ),
            (Lang::Ar, PART.ar, ["20", "50", "2"], "لمدة دقيقتين."),
        ] {
            let mut tr = Translator::new(lang);
            tr.add_source(lang, source).unwrap();
            let [rate, all, minutes] = numbers.map(Arg::Str);
            let app = Arg::Str("shop");
            let args = [
                ("arg0", app),
                ("arg1", rate),
                ("arg2", all),
                ("arg3", minutes),
            ];
            let said = tr.t_args(ACTION, &args);
            let said = said.replace(['\u{2068}', '\u{2069}'], "");
            assert!(said.contains(wanted), "{wanted}: {said}");
        }
    }
}
