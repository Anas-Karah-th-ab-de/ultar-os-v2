//! What another device offered, on this side: the question to the person and the start of the
//! app that goes on with it.

use super::{MeshService, CALL_TIME};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{Resolve, Role, Start};
use ultar_bus::messages::mesh::HandoffIncoming;
use ultar_bus::messages::mesh_dialog::AskHandoff;
use ultar_bus::messages::sysdialog;
use ultar_bus::Client;
use ultar_svckit::Bus;

impl MeshService {
    /// Asks the person in the system dialog whether to take the offer. Where no dialog
    /// service answers, the offer stays open for the shell (`mesh.handoff_answer`) and
    /// expires by itself.
    pub(super) fn ask(&mut self, incoming: HandoffIncoming, bus: &Bus<'_, Self>) {
        let offer = incoming.offer;
        let question = AskHandoff {
            from_name: incoming.from_name,
            from_kind: incoming.from_kind,
            title: incoming.title,
            app: incoming.app,
            size: incoming.size,
            stage: incoming.stage,
            draft: incoming.draft,
        };
        let _ = bus.later(move |client| {
            let wait = Duration::from_millis(sysdialog::CALL_TIMEOUT_MS);
            let decision = client.call(&question, wait).ok();
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                if let Some(decision) = decision {
                    let (node, now) = (&mut service.runtime.node, Instant::now());
                    node.pressed(offer, decision.activation_token);
                    let (_, effects) = node.answer(offer, decision.accept, now);
                    service.act(effects, bus);
                }
            })
        });
    }

    /// Opens what arrived with `app`. Empty: a file. One that was sent as such is shown by the
    /// default app (Files); one the person went on with in an app this device lacks – a letter of
    /// the phone's word processor on a computer with Ultar Office – opens in the app that opens
    /// such files here, and so does a file of a paired device the person opened in Files. The app
    /// takes the keyboard with the person's press on Accept, or with that double click.
    pub(super) fn open(
        &mut self,
        offer: u64,
        app: String,
        uri: Option<String>,
        bus: &Bus<'_, Self>,
    ) {
        let node = &mut self.runtime.node;
        let note = crate::arrived::file_received(node, offer, &app, uri.as_deref());
        let goes_on = app.is_empty() && node.goes_on(offer);
        let token = node.pressed(offer, None);
        let shows = self.listen.opener.clone();
        let started = bus.later(move |client| {
            let found = uri.as_deref().filter(|_| goes_on);
            let found = found.and_then(|uri| app_for(client, uri));
            let found = found.filter(|found| *found != shows);
            if let Some(note) = note.filter(|_| found.is_none()) {
                let _ = client.publish(&note);
            }
            let start = Start {
                app: found.unwrap_or(if app.is_empty() { shows } else { app }),
                role: Role::Ui,
                activation_token: token,
                uri,
                new_window: false,
            };
            let ok = client.call(&start, CALL_TIME).is_ok_and(|r| r.opened);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                let effects = service.runtime.node.opened(offer, ok);
                let left = service.runtime.apply(effects);
                service.host(left, bus);
            })
        });
        if !started {
            let effects = self.runtime.node.opened(offer, false);
            let left = self.runtime.apply(effects);
            self.host(left, bus);
        }
    }
}

/// The app that opens the file `uri` on this device, when there is one for its kind.
fn app_for(client: &Client, uri: &str) -> Option<String> {
    let uri = uri.to_owned();
    client.call(&Resolve { uri }, CALL_TIME).ok()?.app
}
