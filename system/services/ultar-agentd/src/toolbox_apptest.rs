//! The test mode for one's own applications (OFFEN-PLAN 5.16) for the helper: `test_app` asks
//! the test mode's service to look at an application of the person's, and tells what the last
//! test found when it is used without an address. The helper decides nothing: the service asks
//! an administrator for every test in the system dialog, holds the gate and makes every
//! connection. What was found names places outside – it goes to the model as data.

use crate::toolbox::{done, BusTools, CALL_TIME};
use crate::tools::{Call, Outcome};
use std::time::Duration;
use ultar_bus::messages::apptest::{
    AppToTest, ReadReport, Report, StartTest, Started, Weight, PART,
};
use ultar_bus::{Text, TextArg};
use ultar_i18n::{Lang, Translator};

/// The tool.
pub const TEST_APP: &str = "test_app";
/// Told once the service took the wish.
pub const ASKED: &str = "an administrator is asked in the system dialog now; after the yes the \
     test runs by itself and its result stands in Settings, Sharing, Test your application; \
     test_app with an empty address tells it later";
/// How long the service may take to look the name up.
const LOOK_UP: Duration = Duration::from_secs(30);
/// Findings told to the model at most.
const MAX_TOLD: usize = 40;

/// A text of the contract in English, for the model.
fn words(text: &Text, tr: &Translator) -> String {
    let mut said = tr.t(&text.key).into_owned();
    for (i, arg) in text.args.iter().enumerate() {
        let value = match arg {
            TextArg::Verbatim(v) => v.clone(),
            TextArg::Number(n) => n.to_string(),
            TextArg::Key(k) => tr.t(k).into_owned(),
        };
        said = said.replace(&format!("{{arg{i}}}"), &value);
    }
    said
}

fn english() -> Translator {
    let mut tr = Translator::new(Lang::En);
    let _ = tr.add_part(&PART);
    tr
}

/// The report in lines for the model.
fn told(report: &Report, tr: &Translator) -> String {
    let Some(end) = report.end.filter(|_| report.at != 0) else {
        return match report.at {
            0 => "no application was tested yet".to_owned(),
            _ => format!("the test runs: {} requests so far", report.sent),
        };
    };
    let mut lines = vec![
        format!("tested: {}", report.apps.join(", ")),
        format!("{}, {} requests", words(&end.text(), tr), report.sent),
    ];
    if report.findings.is_empty() {
        lines.push("nothing was found; that is no proof that it is safe".to_owned());
    }
    for f in report.findings.iter().take(MAX_TOLD) {
        let weight = match f.weight {
            Weight::High => "urgent",
            Weight::Medium => "important",
            Weight::Low => "advisable",
            Weight::Info => "note",
        };
        let (what, advice) = (words(&f.what, tr), words(&f.advice, tr));
        lines.push(format!("[{weight}] {}: {what}. {advice}", f.place));
    }
    lines.join("\n")
}

impl BusTools<'_> {
    fn last_test(&self) -> Outcome {
        match self.client.call(&ReadReport {}, CALL_TIME) {
            Ok(report) => done(true, &told(&report, &english())),
            Err(_) => done(false, "this device has no test mode"),
        }
    }

    fn test_app(&self, address: &str, ports: &str) -> Outcome {
        let wish = StartTest {
            apps: vec![AppToTest {
                address: address.trim().to_owned(),
                ports: ports.trim().to_owned(),
            }],
            ..StartTest::default()
        };
        match self.client.call(&wish, LOOK_UP) {
            Ok(Started::Asked) => done(true, ASKED),
            Ok(Started::Refused(why)) => done(false, &words(&why, &english())),
            Err(_) => done(false, "this device has no test mode"),
        }
    }

    /// The tool of the test mode; `None` for every other tool.
    pub(crate) fn run_apptest(&self, name: &str, call: &Call) -> Option<Outcome> {
        let address = call.arg("address");
        (name == TEST_APP).then(|| match address.trim() {
            "" => self.last_test(),
            address => self.test_app(address, call.arg("ports")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::apptest::{End, Finding};

    #[test]
    fn the_model_hears_what_was_found_in_whole_sentences() {
        let tr = english();
        assert!(told(&Report::default(), &tr).contains("no application"));
        let mut report = Report {
            at: 1,
            apps: vec!["shop.test (10.0.0.7) :80".into()],
            sent: 12,
            ..Report::default()
        };
        assert!(told(&report, &tr).contains("runs: 12 requests"));
        report.end = Some(End::Done);
        assert!(told(&report, &tr).contains("no proof that it is safe"));
        report.findings = vec![Finding {
            weight: Weight::High,
            place: "http://shop.test/.env".into(),
            what: Text::key("apptest.found.exposed").with(TextArg::Verbatim("/.env".into())),
            advice: Text::key("apptest.advice.exposed"),
        }];
        let said = told(&report, &tr);
        let line = "[urgent] http://shop.test/.env: Everyone can read /.env. Take the file out";
        assert!(said.contains(line), "{said}");
        assert!(said.contains("shop.test (10.0.0.7) :80\nThe test is complete, 12 requests"));
        assert!(
            !said.contains("apptest.") && !said.contains("{arg"),
            "{said}"
        );
    }
}
