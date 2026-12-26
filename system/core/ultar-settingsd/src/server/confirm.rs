//! An administrator's password for the Settings app (15.12.2026, G1): the app holds no
//! `settings.admin`, so an `AdminOnly` setting it changes (`set`, `reset`) waits here for the
//! system dialog – `sysdialog.authenticate` version 2 with a subject naming exactly the key and
//! the value. The dialog asks on its own thread; the answer comes back to the service thread as
//! [`super::Input::Confirmed`], where the grant is checked (digest of this very subject, issued
//! after the question, at most a minute old, nonce used once – `sysdialog::grant::Ledger`) before
//! the request runs with administrator rights. Without a grant the request is refused
//! (`NotPermitted`), nothing changes. The helper and other apps never get here
//! ([`crate::access::Caller::needs_confirmation`]).

use super::{decode, spawn, Input};
use crate::access::{Access, Caller};
use crate::core::Core;
use std::sync::mpsc::SyncSender;
use std::time::Duration;
use ultar_bus::messages::settings::{Reset, Set, SettingValue};
use ultar_bus::messages::settings::{ACTION_RESET, ACTION_SET};
use ultar_bus::messages::sysdialog::grant::now_ms;
use ultar_bus::messages::sysdialog::{
    ActionSubject, AuthResult, Authenticate, Grant, CALL_TIMEOUT_MS,
};
use ultar_bus::{Client, IncomingRequest};

/// A request that waited for the dialog, with what it answered.
pub(super) struct Answer {
    pub request: Box<IncomingRequest>,
    pub subject: ActionSubject,
    pub grant: Option<Grant>,
    pub asked_ms: u64,
}

/// The subject the dialog must confirm before `request` may run, or `None` when it needs none.
pub(super) fn subject_for(
    core: &Core,
    access: &dyn Access,
    request: &IncomingRequest,
) -> Option<ActionSubject> {
    let caller = Caller::new(request.caller(), access);
    let (key, value) = match request.method() {
        "set" => {
            let call = decode::<Set>(request).ok()?;
            // a switch says so: the dialog then names it as on or off
            let switch = matches!(call.value, SettingValue::Flag(_));
            let value: crate::value::Value = call.value.into();
            let name = if switch { "on" } else { "value" };
            (call.key, Some((name, value.to_string())))
        }
        "reset" => (decode::<Reset>(request).ok()?.key, None),
        _ => return None,
    };
    let resolved = core.registry().resolve(&key).ok()?;
    if !caller.needs_confirmation(resolved.def) {
        return None;
    }
    // where the person finds it (the dialog names the panel and the setting as the app does)
    let (key, panel) = (("key", key.as_str()), ("panel", resolved.def.panel.id()));
    Some(match &value {
        Some((name, value)) => {
            ActionSubject::new(ACTION_SET, &[key, (*name, value.as_str()), panel])
        }
        None => ActionSubject::new(ACTION_RESET, &[key, panel]),
    })
}

/// Asks the system dialog on a thread of its own and hands the answer to the service thread.
pub(super) fn ask(
    bus: &Client,
    inputs: &SyncSender<Input>,
    request: IncomingRequest,
    subject: ActionSubject,
) {
    let (bus, inputs) = (bus.clone(), inputs.clone());
    let started = spawn("settingsd-confirm", move || {
        let who = request.caller().to_owned();
        let asked_ms = now_ms();
        let question = Authenticate {
            app_id: who.clone(),
            app_name: who,
            action: subject.text(),
            subject: Some(subject.clone()),
        };
        let grant = bus
            .call(&question, Duration::from_millis(CALL_TIMEOUT_MS))
            .ok()
            .filter(|reply| reply.result == AuthResult::Authorized)
            .and_then(|reply| reply.grant);
        let _ = inputs.send(Input::Confirmed(Box::new(Answer {
            request: Box::new(request),
            subject,
            grant,
            asked_ms,
        })));
    });
    // no thread: the request was moved into the closure and is dropped with it – the caller's
    // call ends without an answer (its timeout), nothing changes
    let _ = started;
}

#[cfg(test)]
mod tests {
    use ultar_bus::messages::settings::{ACTION_RESET, ACTION_SET};
    use ultar_bus::messages::sysdialog::grant::Ledger;
    use ultar_bus::messages::sysdialog::{ActionSubject, Grant};

    /// A grant for one key and value is good for exactly that change, once.
    #[test]
    fn a_grant_is_bound_to_the_key_and_the_value() {
        let asked = 1_000;
        let subject = ActionSubject::new(
            ACTION_SET,
            &[("key", "sharing.remote_control"), ("value", "true")],
        );
        let grant = Grant::new(&subject, [7; 16], asked + 10);
        let other = ActionSubject::new(
            ACTION_SET,
            &[("key", "sharing.remote_control"), ("value", "false")],
        );
        let reset = ActionSubject::new(ACTION_RESET, &[("key", "sharing.remote_control")]);
        let ledger = Ledger::new();
        assert!(ledger
            .spend(Some(&grant), &other, asked, asked + 20)
            .is_err());
        assert!(ledger
            .spend(Some(&grant), &reset, asked, asked + 20)
            .is_err());
        assert!(ledger.spend(None, &subject, asked, asked + 20).is_err());
        assert!(ledger
            .spend(Some(&grant), &subject, asked, asked + 20)
            .is_ok());
        // used once
        assert!(ledger
            .spend(Some(&grant), &subject, asked, asked + 30)
            .is_err());
    }
}
