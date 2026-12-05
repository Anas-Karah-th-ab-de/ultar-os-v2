//! The bus side of `security.state` ([`crate::security`]): a thread of its own that follows
//! the services' reports and publishes the facts (retained) whenever they change. Its
//! connection is separate from the `init` service's, so control of the services never waits
//! for a report.

use crate::security::{Gather, UNSIGNED};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;
use ultar_bus::messages::firewall::FirewallState;
use ultar_bus::messages::settings::{Changed, Get};
use ultar_bus::messages::ssh::SshState;
use ultar_bus::messages::update::Progress;
use ultar_bus::{Client, RawEvent, Topic};
use ultar_service::{BusSession, Lifecycle, SessionOptions, StopCause};

/// Pause before the bus is tried again.
const RETRY: Duration = Duration::from_secs(1);
/// How long settingsd may take to answer.
const ASK_WAIT: Duration = Duration::from_secs(2);
/// While the setting is unknown (settingsd not there yet), how often it is asked again.
const ASK_AGAIN: Duration = Duration::from_secs(30);
/// Otherwise the thread sleeps until a report comes.
const QUIET: Duration = Duration::from_secs(3600);
/// What the facts are made of.
pub const FOLLOWED: [&str; 4] = [
    FirewallState::TOPIC,
    Progress::TOPIC,
    Changed::TOPIC,
    SshState::TOPIC,
];

/// The thread that publishes `security.state`.
pub struct SecurityLink {
    lifecycle: Lifecycle,
    client: Arc<Mutex<Option<Client>>>,
    thread: Option<thread::JoinHandle<()>>,
}

fn set_client(slot: &Mutex<Option<Client>>, client: Option<Client>) {
    *slot.lock().unwrap_or_else(PoisonError::into_inner) = client;
}

/// Hands every event of `topic` to `tx`; `None` when the subscription ends.
fn follow(client: &Client, topic: &str, tx: Sender<Option<RawEvent>>) -> bool {
    let Ok(sub) = client.subscribe_pattern(topic) else {
        return false;
    };
    thread::Builder::new()
        .name("ultar-init-facts".into())
        .stack_size(64 * 1024)
        .spawn(move || loop {
            let event = sub.recv().ok();
            let end = event.is_none();
            if tx.send(event).is_err() || end {
                return;
            }
        })
        .is_ok()
}

/// One connection: follows, publishes, until the connection or the thread ends.
fn serve_once(session: &BusSession, gather: &mut Gather, lifecycle: &Lifecycle) {
    let (tx, rx) = channel();
    if !FOLLOWED
        .iter()
        .all(|t| follow(session.client(), t, tx.clone()))
    {
        return;
    }
    drop(tx);
    let mut sent = None;
    while !lifecycle.is_stopping() {
        if gather.facts().unsigned_allowed.is_none() {
            let get = Get {
                key: UNSIGNED.to_owned(),
            };
            if let Ok(reply) = session.client().call(&get, ASK_WAIT) {
                gather.unsigned(reply.value.as_ref());
            }
        }
        if sent != Some(gather.facts()) && session.publish_retained(&gather.facts()).is_ok() {
            sent = Some(gather.facts());
        }
        let wait = if gather.facts().unsigned_allowed.is_none() {
            ASK_AGAIN
        } else {
            QUIET
        };
        match rx.recv_timeout(wait) {
            Ok(Some(event)) => {
                gather.event(&event);
            }
            Ok(None) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn serve(socket: &Path, lifecycle: &Lifecycle, slot: &Mutex<Option<Client>>, mut gather: Gather) {
    while !lifecycle.is_stopping() {
        let mut options = SessionOptions::named("ultar-init-facts");
        options.connect_wait = RETRY;
        options.stop = Some(lifecycle.clone());
        let Ok(session) = BusSession::connect(socket, options) else {
            continue;
        };
        set_client(slot, Some(session.client().clone()));
        serve_once(&session, &mut gather, lifecycle);
        session.close();
        set_client(slot, None);
        lifecycle.wait_for_timeout(ultar_service::State::Stopping, RETRY);
    }
}

impl SecurityLink {
    /// Starts publishing at `socket`, beginning with what the start proved (`boot`).
    pub fn start(socket: PathBuf, boot: Gather) -> std::io::Result<Self> {
        let lifecycle = Lifecycle::new();
        let client = Arc::new(Mutex::new(None));
        let (life, slot) = (lifecycle.clone(), client.clone());
        let thread = thread::Builder::new()
            .name("ultar-init-security".into())
            .spawn(move || serve(&socket, &life, &slot, boot))?;
        Ok(Self {
            lifecycle,
            client,
            thread: Some(thread),
        })
    }

    /// Leaves the bus and ends the thread.
    pub fn stop(mut self) {
        self.lifecycle.request_stop(StopCause::Request);
        if let Some(client) = self
            .client
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            client.close();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
