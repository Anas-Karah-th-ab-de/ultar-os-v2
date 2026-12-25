//! The test mode for one's own applications (OFFEN-PLAN 5.16) on the Ultar kernel: a call of
//! Settings wakes the service, the yes of an administrator (played here) starts the test of the
//! practice target on this machine, and the tool in its cell finds what is wrong there. Without
//! the yes nothing goes out. The cell itself says that it has neither a kernel right nor the
//! network (`ultar-apptest-cell check`).

#[path = "../../../ultar-apptestd/tests/common/target.rs"]
mod target;

use crate::setup::Run;
use crate::wait;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use target::{Kind, Target};
use ultar_bus::messages::apptest::{
    AppToTest, End, ReadReport, Report, StartTest, Started, TestState,
};
use ultar_bus::messages::sysdialog::{AuthResult, Authenticate};
use ultar_bus::{Call, Client};
use ultar_svckit::testkit::dialog_answer;

const CALL: Duration = Duration::from_secs(30);

fn call<C: Call>(client: &Client, c: &C, what: &str) -> Result<C::Reply, String> {
    wait(what, || client.call(c, CALL).ok())
}

/// What the program of a cell says is left to it, asked with `args`.
fn closed(run: &Run, name: &str, args: &[&str]) -> Result<(), String> {
    let said = std::process::Command::new(run.bin.join(name))
        .args(args)
        .output();
    let said = said.map_err(|e| format!("{name}: {e}"))?;
    let text = String::from_utf8_lossy(&said.stdout).replace('\n', " ");
    println!("DIENSTE: {name} {}: {text}", args.join(" "));
    let closed = text.contains(": closed") && said.status.success();
    closed
        .then_some(())
        .ok_or(format!("the cell is open: {text}"))
}

/// The tool of the test mode after it gave everything up, and the cell in which the
/// Code-Werkstatt runs tests a model wrote (11.21): asked in itself, then of a program it became.
fn cells_closed(run: &Run) -> Result<(), String> {
    closed(run, "ultar-apptest-cell", &["check"])?;
    let workshop = "ultar-codewerk-zelle";
    closed(run, workshop, &["check"])?;
    let itself = run.bin.join(workshop);
    closed(run, workshop, &[&itself.to_string_lossy(), "look"])
}

/// The system dialog, played: says yes while `yes` is set.
fn dialog(run: &Run, yes: Arc<AtomicBool>, over: Arc<AtomicBool>) -> Result<(), String> {
    let client = run.client("system.sysdialog")?;
    let endpoint = client
        .register("sysdialog")
        .map_err(|e| format!("sysdialog: {e}"))?;
    std::thread::spawn(move || {
        let _keep = client;
        while !over.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(100)) else {
                continue;
            };
            let Ok(ask) = request.decode::<Authenticate>() else {
                continue;
            };
            let result = match yes.load(Ordering::SeqCst) {
                true => AuthResult::Authorized,
                false => AuthResult::Cancelled,
            };
            let _ = request.reply(&dialog_answer(&ask, result));
        }
    });
    Ok(())
}

/// Tests `shop` once and gives the report when it ended as `end`.
fn tested(settings: &Client, shop: &Target, end: End) -> Result<Report, String> {
    let states = settings
        .subscribe::<TestState>()
        .map_err(|e| e.to_string())?;
    let start = StartTest {
        apps: vec![AppToTest {
            address: shop.addr.to_string(),
            ports: String::new(),
        }],
        rate: 50,
        ..StartTest::default()
    };
    let started = call(settings, &start, "apptest.start")?;
    if started != Started::Asked {
        return Err(format!("not asked: {started:?}"));
    }
    let mut asked = false;
    wait("the test ended", || {
        while let Ok(Some(state)) = states.try_recv() {
            asked |= state.phase == ultar_bus::messages::apptest::Phase::Asking;
            if asked && state.phase == ultar_bus::messages::apptest::Phase::Ended(end) {
                return Some(());
            }
        }
        None
    })?;
    call(settings, &ReadReport {}, "apptest.report")
}

/// The test mode from the wish to the report.
pub fn all(run: &Run) -> Result<(), String> {
    if !run.fake_root {
        cells_closed(run)?;
    }
    let (yes, over) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    dialog(run, yes.clone(), over.clone())?;
    let settings = run.client("app.settings")?;
    let shop = Target::start((IpAddr::V4(Ipv4Addr::LOCALHOST), 0), Kind::Weak);
    tested(&settings, &shop, End::Declined)?;
    if !shop.asked().is_empty() {
        return Err("asked without the yes".into());
    }
    yes.store(true, Ordering::SeqCst);
    let report = tested(&settings, &shop, End::Done)?;
    over.store(true, Ordering::SeqCst);
    let mut found: Vec<&str> = report
        .findings
        .iter()
        .map(|f| f.what.key.as_str())
        .collect();
    found.dedup();
    let exposed = found.contains(&"apptest.found.exposed");
    println!(
        "DIENSTE: test mode, {} requests, found {found:?}",
        report.sent
    );
    let ok = exposed && report.sent > 10 && report.journal.len() as u32 == report.sent + 1;
    ok.then_some(()).ok_or(format!("report {report:?}"))
}
