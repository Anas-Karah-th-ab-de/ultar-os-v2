//! `sysdialog` on the bus, offered only while it is needed (OFFEN-PLAN 3.6): a dialog program
//! ends when nobody has asked anything for its quiet, and the next question (or a change of the
//! display settings that waits for "keep?", or a call that rings) starts it again.
//!
//! The order at the start matters. The topics are followed before the name is offered, and what
//! they already said is looked at before the first question: a pairing that is not running *any
//! more* closes a question about it, one that is not running *yet* must not
//! ([`crate::Dialogs::pairing_over`]).

use crate::Question;
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use ultar_bus::messages::settings::{ItemInfo, ListRequest};
use ultar_bus::messages::sysdialog::SERVICE;
use ultar_bus::{Client, IncomingRequest, ServiceEndpoint};
use ultar_svckit::quiet::{give_back, Quiet};

/// The panel of the settings whose changes wait for "keep?".
const DISPLAY: &str = "display";
/// How long the settings service may take to say what waits.
const CALL: Duration = Duration::from_secs(3);

/// The name `sysdialog` as this program offers it.
pub struct Offer {
    client: Client,
    endpoint: Option<ServiceEndpoint>,
    /// Questions that were on their way when the name was given back.
    late: VecDeque<IncomingRequest>,
    quiet: Quiet,
}

impl Offer {
    /// Offers the name on `client`; the topics are followed already. The service manager gives
    /// the quiet (`idle_stop` of the service file; without one the program stays).
    pub fn new(client: &Client) -> Self {
        Self::with_quiet(client, Quiet::from_env())
    }

    /// [`Offer::new`] with a given quiet (tests).
    pub fn with_quiet(client: &Client, quiet: Quiet) -> Self {
        Self {
            endpoint: client.register(SERVICE).ok(),
            client: client.clone(),
            late: VecDeque::new(),
            quiet,
        }
    }

    /// The next question, if one waits.
    pub fn next_question(&mut self) -> Option<IncomingRequest> {
        let waits = |e: &ServiceEndpoint| e.try_recv().ok().flatten();
        let next = (self.late.pop_front()).or_else(|| self.endpoint.as_ref().and_then(waits));
        if next.is_some() {
            self.quiet.used(Instant::now());
        }
        next
    }

    /// Whether the program ends now: it is not `busy` (a question is open, a password is being
    /// checked, a call rings), and nobody needed it for its quiet. The name is given back then,
    /// and no question was lost; one that came in the last moment is
    /// the [`Offer::next_question`].
    pub fn ends(&mut self, busy: bool) -> bool {
        let now = Instant::now();
        if busy {
            self.quiet.used(now);
        }
        if busy || !self.quiet.due(now) {
            return false;
        }
        self.quiet.used(now);
        let late = &mut self.late;
        let given = (self.endpoint.as_ref())
            .map(|endpoint| give_back(&self.client, endpoint, SERVICE, |q| late.push_back(q)));
        match given {
            // (the name was never offered: whoever asks next starts a program that has it)
            None | Some(Some(0)) => true,
            Some(None) => false,
            Some(Some(_)) => {
                self.endpoint = self.client.register(SERVICE).ok();
                false
            }
        }
    }
}

/// The changes of the display settings that wait for "keep?" now. A change is told once
/// (`settings.pending`); a program that this woke hears nothing of it any more and asks.
pub fn waiting_changes(client: &Client) -> Vec<Question> {
    let ask = ListRequest {
        panel: Some(DISPLAY.to_owned()),
    };
    let panels = client.call(&ask, CALL).map(|r| r.panels);
    let items = panels.unwrap_or_default().into_iter().flat_map(|p| p.items);
    items.filter_map(keep).collect()
}

/// The question for one setting, if it waits.
fn keep(item: ItemInfo) -> Option<Question> {
    (item.pending && !item.template).then_some(Question::Keep {
        key: item.key,
        value: item.value,
    })
}
