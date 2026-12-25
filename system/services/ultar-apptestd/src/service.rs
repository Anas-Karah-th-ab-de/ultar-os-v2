//! The bus side: one test at a time, asked for by Settings or the helper, confirmed by an
//! administrator, kept for the person in front. A person who leaves takes their test and its
//! report along: the test ends, and whoever comes next finds only their own.

use crate::plan::{self, refused, Plan, Wish};
use crate::run::{self, Order, Shared};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::apptest::{
    End, Phase, ReadReport, Report, StartTest, Started, StopTest, Stopped, TestState, ACTION,
    SERVICE,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::sysdialog::grant::{now_ms, Ledger};
use ultar_bus::messages::sysdialog::{ActionSubject, AuthResult, Authenticate, CALL_TIMEOUT_MS};
use ultar_bus::{Call, Client, ErrorCode, IncomingRequest, RawEvent, Text, Topic};
use ultar_prueffreigabe::Stop;
use ultar_service::log::{Level, Record};
use ultar_svckit::person::{forget_removed, own_folder, InFront};
use ultar_svckit::{store, Bus, Service};

/// The files of a person.
const REPORT: &str = "report";
/// See [`REPORT`].
const JOURNAL: &str = "journal";
/// See [`REPORT`].
const SECRET: &str = "code";
/// How often the state is told while a test runs.
const TELL: Duration = Duration::from_millis(500);

/// What the service does now.
enum Now {
    Quiet,
    /// The administrator is asked.
    Asking,
    Running {
        stop: Stop,
        shared: Arc<Mutex<Shared>>,
        approved: u32,
    },
}

/// The test mode.
pub struct AppTest {
    state: PathBuf,
    cell: PathBuf,
    front: InFront,
    /// The folder of the person in front.
    own: Option<PathBuf>,
    now: Now,
    phase: Phase,
    report: Report,
    ledger: Arc<Ledger>,
    /// Which test this is: what an earlier one still brings is not taken.
    number: u64,
}

/// The person's secret, made at the first test; the code of a host comes from it.
fn secret(own: &Path) -> Option<[u8; 32]> {
    let file = own.join(SECRET);
    if let Ok(kept) = store::load::<[u8; 32]>(&file) {
        return Some(kept);
    }
    let mut new = [0u8; 32];
    getrandom::getrandom(&mut new).ok()?;
    store::save(&file, &new).ok()?;
    Some(new)
}

/// What an application at `host` has to show: the same for this person and host every time, and
/// worthless for any other.
fn code(secret: &[u8; 32], host: &str) -> String {
    let digest = Sha256::new()
        .chain_update(secret)
        .chain_update(host)
        .finalize();
    let hex: String = digest.iter().take(10).map(|b| format!("{b:02x}")).collect();
    format!("ultar-{hex}")
}

/// Asks an administrator for exactly `plan`; the plan comes back with a yes.
fn confirmed(client: &Client, ledger: &Ledger, caller: &str, plan: Plan) -> Option<Plan> {
    let limits = plan.grant.draft();
    let number = |n: u32| n.to_string();
    let subject = ActionSubject::new(
        ACTION,
        &[
            ("apps", &plan.grant.lines().join(", ")),
            ("rate", &number(limits.rate)),
            ("requests", &number(limits.requests)),
            ("minutes", &number(limits.minutes)),
        ],
    );
    let ask = Authenticate {
        app_id: caller.to_owned(),
        app_name: caller.to_owned(),
        action: subject.text(),
        subject: Some(subject.clone()),
    };
    let asked = now_ms();
    let answer = client
        .call(&ask, Duration::from_millis(CALL_TIMEOUT_MS))
        .ok()?;
    let grant = answer
        .grant
        .filter(|_| answer.result == AuthResult::Authorized);
    let spent = ledger.spend(grant.as_ref(), &subject, asked, now_ms());
    spent.is_ok().then_some(plan)
}

impl AppTest {
    /// Keeps each person's report below `state`; `cell` is the program of the tool.
    pub fn new(state: PathBuf, cell: PathBuf) -> Self {
        let mut service = Self {
            state,
            cell,
            front: InFront::default(),
            own: None,
            now: Now::Quiet,
            phase: Phase::None,
            report: Report::default(),
            ledger: Arc::default(),
            number: 0,
        };
        service.turn();
        service
    }

    /// Turns to what is kept for the person in front.
    fn turn(&mut self) {
        self.own = own_folder(&self.state, self.front.user(), &[]);
        let kept = self
            .own
            .as_ref()
            .and_then(|own| store::load(&own.join(REPORT)).ok());
        self.report = kept.unwrap_or_default();
        self.phase = self.report.end.map_or(Phase::None, Phase::Ended);
    }

    fn publish(&self, bus: &Bus<'_, Self>) {
        let approved = match &self.now {
            Now::Running { approved, .. } => *approved,
            _ => 0,
        };
        bus.retain(&TestState {
            phase: self.phase,
            sent: self.report.sent,
            approved,
            findings: u32::try_from(self.report.findings.len()).unwrap_or(u32::MAX),
        });
    }

    fn save(&self, report: &Report) {
        if let Some(own) = &self.own {
            let _ = store::save(&own.join(REPORT), report);
        }
    }

    /// The wish as far as it can be read without the network, and the person's secret.
    fn read(&self, start: &StartTest) -> Result<(Vec<Wish>, [u8; 32]), Text> {
        if !matches!(self.now, Now::Quiet) {
            return Err(refused("busy", None));
        }
        let own = self.own.as_ref().filter(|_| self.front.user().is_some());
        let own = own.ok_or_else(|| refused("person", None))?;
        let wishes = plan::read(start)?;
        let secret = secret(own).ok_or_else(|| refused("unusable", None))?;
        Ok((wishes, secret))
    }

    /// Reads the wish, looks the names up and asks the administrator, on a helper thread.
    fn start_test(&mut self, start: StartTest, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let answer = |request: IncomingRequest, started: &Started| {
            let _ = request.reply(started);
        };
        let (wishes, secret) = match self.read(&start) {
            Ok(read) => read,
            Err(why) => return answer(request, &Started::Refused(why)),
        };
        self.number += 1;
        let (number, ledger) = (self.number, self.ledger.clone());
        let before = std::mem::replace(&mut self.phase, Phase::Asking);
        let asks = bus.later(move |client| {
            let code = |host: &str| code(&secret, host);
            let plan = match plan::settle(&start, &wishes, &run::look_up, &code) {
                Ok(plan) => plan,
                Err(why) => {
                    answer(request, &Started::Refused(why));
                    return Box::new(move |s: &mut Self, bus| s.back(number, before, bus));
                }
            };
            let caller = request.caller().to_owned();
            answer(request, &Started::Asked);
            let plan = confirmed(client, &ledger, &caller, plan);
            Box::new(move |service: &mut Self, bus| service.answered(number, plan, bus))
        });
        if asks {
            self.now = Now::Asking;
        } else {
            self.phase = before;
        }
        self.publish(bus);
    }

    /// Nothing came of the wish: as before.
    fn back(&mut self, number: u64, phase: Phase, bus: &Bus<'_, Self>) {
        if number == self.number && matches!(self.now, Now::Asking) {
            self.now = Now::Quiet;
            self.phase = phase;
            self.publish(bus);
        }
    }

    /// The administrator answered.
    fn answered(&mut self, number: u64, plan: Option<Plan>, bus: &Bus<'_, Self>) {
        if number != self.number || !matches!(self.now, Now::Asking) {
            return;
        }
        match plan {
            Some(plan) => self.begin(plan, bus),
            None => self.back(number, Phase::Ended(End::Declined), bus),
        }
    }

    /// Starts the confirmed test on a thread of its own.
    fn begin(&mut self, plan: Plan, bus: &Bus<'_, Self>) {
        let Some(own) = self.own.clone() else { return };
        let began = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let approved = plan.grant.draft().requests;
        self.report = Report {
            at: began,
            apps: plan.grant.lines(),
            ..Report::default()
        };
        // (what is on the disk while it runs is true when the service is torn away)
        self.save(&Report {
            end: Some(End::Failed),
            ..self.report.clone()
        });
        let order = Order {
            grant: plan.grant,
            apps: plan.apps,
            cell: self.cell.clone(),
            journal: own.join(JOURNAL),
            patience: run::PATIENCE,
        };
        let shared: Arc<Mutex<Shared>> = Arc::default();
        let Ok(gate) = run::gate(&order, &shared) else {
            return self.ended(self.number, End::Failed, bus);
        };
        let (stop, seen) = (gate.stop(), shared.clone());
        let (poster, number) = (bus.poster(), self.number);
        let started = std::thread::Builder::new().spawn(move || {
            let last = std::cell::Cell::new(None::<Instant>);
            let tell = || {
                if last.get().is_none_or(|at| at.elapsed() >= TELL) {
                    last.set(Some(Instant::now()));
                    poster.post(Box::new(move |s: &mut Self, bus| s.goes_on(number, bus)));
                }
            };
            let end = run::conduct(order, gate, &seen, &tell);
            poster.post(Box::new(move |s: &mut Self, bus| s.ended(number, end, bus)));
        });
        self.now = Now::Running {
            stop,
            shared,
            approved,
        };
        self.phase = Phase::Running;
        bus.log(Record::new(Level::Notice, "apptest.began").count("approved", approved.into()));
        if started.is_err() {
            return self.ended(self.number, End::Failed, bus);
        }
        self.publish(bus);
    }

    /// Takes over what the running test has brought.
    fn look(&mut self) {
        if let Now::Running { shared, .. } = &self.now {
            if let Ok(shared) = shared.lock() {
                self.report.sent = shared.sent;
                self.report.findings = shared.findings.clone();
                self.report.journal = shared.journal.iter().cloned().collect();
            }
            self.report
                .findings
                .sort_by_key(|f| std::cmp::Reverse(f.weight));
        }
    }

    fn goes_on(&mut self, number: u64, bus: &Bus<'_, Self>) {
        if number == self.number {
            self.look();
            self.publish(bus);
        }
    }

    fn ended(&mut self, number: u64, end: End, bus: &Bus<'_, Self>) {
        if number != self.number {
            return;
        }
        self.look();
        self.now = Now::Quiet;
        self.phase = Phase::Ended(end);
        self.report.end = Some(end);
        self.save(&self.report);
        let sent = u64::from(self.report.sent);
        bus.log(Record::new(Level::Notice, "apptest.ended").count("sent", sent));
        self.publish(bus);
    }

    /// Ends what is asked or runs, at once: `true` when there was something.
    fn stop(&mut self, bus: &Bus<'_, Self>) -> bool {
        match &self.now {
            Now::Quiet => return false,
            // a yes that still comes counts for nothing
            Now::Asking => {
                self.back(self.number, Phase::Ended(End::Stopped), bus);
                self.number += 1;
            }
            Now::Running { stop, .. } => {
                stop.now();
                self.ended(self.number, End::Stopped, bus);
                self.number += 1;
            }
        }
        true
    }
}

impl Service for AppTest {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![SessionState::TOPIC, RemovedAccounts::TOPIC]
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        self.publish(bus);
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        // (the report, the journal and the secret of a removed account)
        if forget_removed(Some(&self.state), &event) {
            return;
        }
        let Ok(state) = event.decode::<SessionState>() else {
            return;
        };
        if state.user.as_deref() == self.front.user() {
            return;
        }
        self.stop(bus);
        self.front.follow(state);
        self.turn();
        self.publish(bus);
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        match request.method() {
            StartTest::METHOD => match request.decode::<StartTest>() {
                Ok(start) => self.start_test(start, request, bus),
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            },
            StopTest::METHOD => {
                let ok = self.stop(bus);
                let _ = request.reply(&Stopped { ok });
            }
            ReadReport::METHOD => {
                self.look();
                let _ = request.reply(&self.report);
            }
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
    }

    fn in_use(&self) -> bool {
        !matches!(self.now, Now::Quiet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_the_persons_and_the_hosts() {
        let (a, b) = ([1u8; 32], [2u8; 32]);
        let shop = code(&a, "shop.example");
        assert_eq!(shop, code(&a, "shop.example"));
        assert!(shop.len() == 26 && shop.starts_with("ultar-"), "{shop}");
        assert_ne!(shop, code(&a, "other.example"));
        assert_ne!(shop, code(&b, "shop.example"));
    }
}
