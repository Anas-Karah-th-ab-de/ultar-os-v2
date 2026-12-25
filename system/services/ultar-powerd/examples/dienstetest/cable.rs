//! `--cable DIR`: the sign-in at a cable (802.1X, OFFEN-PLAN 8.5) on the Ultar kernel, against a
//! switch that is played outside (`tools/kern-test/eap-kabel.py`) with the tests' own server. In
//! `DIR`: the server's authority (`ca.pem`), a stranger's (`other.pem`), the device's certificate.
//!
//! Every way that must fail comes first; after each the switch still lets nothing through.

use crate::setup::Run;
use crate::{rechte, running, wait};
use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{
    LinkState, NetOutcome, NetState, SetWiredSignIn, SignIn, SignInMethod, SignInPhase,
    SignInProblem, WiredSignIn,
};
use ultar_bus::{Client, TypedSubscription};

const CALL: Duration = Duration::from_secs(30);

/// The state of the sign-in as the bus tells it, followed from one step to the next.
struct Watch {
    states: TypedSubscription<WiredSignIn>,
    settings: Client,
}

impl Watch {
    /// Sets `sign_in` and waits until it ended as `want` says.
    fn try_with(
        &mut self,
        what: &str,
        sign_in: SignIn,
        want: (SignInPhase, Option<SignInProblem>),
    ) -> Result<(), String> {
        while let Ok(Some(_)) = self.states.try_recv() {}
        let ask = SetWiredSignIn {
            sign_in: Some(sign_in),
        };
        let reply = self.settings.call(&ask, CALL).map_err(|e| e.to_string())?;
        if reply.outcome != NetOutcome::Done {
            return Err(format!("{what}: not taken, {:?}", reply.outcome));
        }
        let mut seen = Vec::new();
        let ended = wait(what, || {
            while let Ok(Some(s)) = self.states.try_recv() {
                seen.push((s.phase, s.problem));
            }
            let last = *seen.last()?;
            matches!(last.0, SignInPhase::Done | SignInPhase::Failed).then_some(last)
        })
        .map_err(|e| format!("{e}: {seen:?}"))?;
        println!("KABEL: {what}: {ended:?}");
        (ended == want)
            .then_some(())
            .ok_or(format!("{what}: {ended:?}, not {want:?}"))
    }

    fn address(&self) -> Option<String> {
        let sub = self.settings.subscribe::<NetState>().ok()?;
        let mut last: Option<NetState> = None;
        std::thread::sleep(Duration::from_millis(300));
        while let Ok(Some(s)) = sub.try_recv() {
            last = Some(s);
        }
        let up = |l: &&ultar_bus::messages::net::NetLink| l.state == LinkState::Connected;
        last?.ethernet.iter().find(up)?.address.clone()
    }
}

fn text(dir: &Path, name: &str) -> Result<String, String> {
    std::fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"))
}

/// The sign-in the switch accepts.
fn right(dir: &Path, method: &str) -> Result<SignIn, String> {
    Ok(SignIn {
        method: match method {
            "tls" => SignInMethod::Certificate,
            "ttls" => SignInMethod::TtlsPap,
            _ => SignInMethod::Peap,
        },
        identity: "mona@firma.example".into(),
        password: Some(Secret::new("Sesam \u{f6}ffne dich".into())),
        authority: Some(text(dir, "ca.pem")?),
        domain: Some("firma.example".into()),
        certificate: Some(text(dir, "device.pem")?),
        key: Some(Secret::new(text(dir, "device.key")?)),
        ..SignIn::default()
    })
}

/// The checks; `method`: `peap`, `ttls` or `tls`.
pub fn check(run: &Run, admin: &Client, dir: &Path, method: &str) -> Result<(), String> {
    let settings = run.client("app.settings")?;
    let states = settings.subscribe().map_err(|e| e.to_string())?;
    let mut w = Watch { states, settings };
    let right = right(dir, method)?;
    let failed = |p| (SignInPhase::Failed, Some(p));
    let stranger = SignIn {
        authority: Some(text(dir, "other.pem")?),
        ..right.clone()
    };
    w.try_with(
        "a stranger's server",
        stranger,
        failed(SignInProblem::Untrusted),
    )?;
    // the service that spoke TLS with it woke up, and runs as its file says: no right, no network
    let eapd = running(admin)
        .into_iter()
        .find(|(name, _, _)| name == "eapd");
    println!("KABEL: {:?}", eapd.ok_or("eapd does not run")?);
    rechte::now(admin)?;
    let elsewhere = SignIn {
        domain: Some("anderswo.example".into()),
        ..right.clone()
    };
    w.try_with("another name", elsewhere, failed(SignInProblem::WrongName))?;
    if method != "tls" {
        let wrong = SignIn {
            password: Some(Secret::new("falsch".into())),
            ..right.clone()
        };
        w.try_with("a wrong password", wrong, failed(SignInProblem::Refused))?;
    }
    if let Some(a) = w.address() {
        return Err(format!("the switch let {a} in without a sign-in"));
    }
    w.try_with("the right sign-in", right, (SignInPhase::Done, None))?;
    let begun = std::time::Instant::now();
    let address = wait("an address after the sign-in", || w.address())?;
    println!("KABEL: {address} after {} ms", begun.elapsed().as_millis());
    if begun.elapsed() > Duration::from_secs(15) {
        return Err("the address came only at DHCP's next turn".into());
    }
    let off = SetWiredSignIn { sign_in: None };
    let reply = w.settings.call(&off, CALL).map_err(|e| e.to_string())?;
    (reply.outcome == NetOutcome::Done)
        .then_some(())
        .ok_or("the sign-in cannot be taken away".into())
}
