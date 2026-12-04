//! The incoming-call band of the dialog service: a surface of its own (`Role::CallScreen`)
//! next to the system dialogs, so a ringing call never waits behind a question and no
//! question waits behind a call. It follows `call.state` and asks the call service to
//! answer or decline; the compositor decides where the band lies (above the lock screen).

use super::AppError;
use crate::dialog::call::{self, CallAction, CallBand, Ring, FIRST_SIZE};
use crate::host::{Host, HostEvent};
use crate::ports::bus::{BusPorts, CALL_TIMEOUT};
use crate::view::Look;
use ultar_bus::messages::call::CallState;
use ultar_bus::{Client, TypedSubscription};
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{Role, SurfaceId};
use ultar_ui::event::ActionKind;
use ultar_ui::geom::Size;

/// The band and its surface.
pub(super) struct CallSurface {
    /// The call that rings (tests).
    pub band: CallBand,
    feed: Option<TypedSubscription<CallState>>,
    /// The open surface, the call it shows and the size it was built for.
    shown: Option<(SurfaceId, Ring, Size)>,
    /// The language or the look changed: the band is built again.
    stale: bool,
}

impl CallSurface {
    /// Follows `call.state` over `client` (retained: a call that already rings shows up).
    pub fn new(client: Option<&Client>) -> CallSurface {
        CallSurface {
            band: CallBand::default(),
            feed: client.and_then(|c| c.subscribe::<CallState>().ok()),
            shown: None,
            stale: false,
        }
    }

    /// Takes the call states that arrived.
    pub fn read(&mut self) {
        while let Some(Ok(Some(state))) = self.feed.as_ref().map(|s| s.try_recv()) {
            self.band.set(&state);
        }
    }

    /// The language or the look of the settings changed.
    pub fn restyle(&mut self) {
        self.stale = true;
    }

    /// Handles an event of the band's surface; false when the event is not the band's.
    pub fn event(&mut self, host: &Host, ports: Option<&BusPorts>, event: &HostEvent) -> bool {
        let Some((surface, ..)) = self.shown else {
            return false;
        };
        match event {
            HostEvent::Action(id, action) if *id == surface => {
                let view = host.view(surface);
                let target = view.and_then(|v| v.target(action.node)).cloned();
                if let (Some(target), ActionKind::Activated) = (target, &action.kind) {
                    if let Some(request) = self.band.press(&target) {
                        self.send(ports, request);
                    }
                }
                true
            }
            // `show` builds the band again for the new size.
            HostEvent::Resized(id, _) => *id == surface,
            _ => false,
        }
    }

    /// Asks the call service; a request it did not take brings the band back.
    fn send(&mut self, ports: Option<&BusPorts>, request: CallAction) {
        let client = ports.map(BusPorts::client);
        let (id, done) = match request {
            CallAction::Answer(a) => (
                a.id,
                client.is_some_and(|c| c.call(&a, CALL_TIMEOUT).is_ok()),
            ),
            CallAction::Decline(d) => (
                d.id,
                client.is_some_and(|c| c.call(&d, CALL_TIMEOUT).is_ok()),
            ),
        };
        if !done {
            self.band.failed(id);
        }
    }

    /// Opens, rebuilds or closes the surface so it shows the call that rings.
    pub fn show(&mut self, host: &mut Host, look: Look) -> Result<(), AppError> {
        let Some(ring) = self.band.ring().cloned() else {
            if let Some((surface, ..)) = self.shown.take() {
                host.close(surface)?;
            }
            return Ok(());
        };
        let tr = crate::i18n::translator_or_keys(look.lang);
        match self.shown.take() {
            Some((surface, old, size)) => {
                let now = host.view(surface).map_or(size, |v| v.ui.size());
                if old != ring || now != size || self.stale {
                    host.replace(surface, call::build(&ring, now, look, &tr)?, None);
                }
                self.shown = Some((surface, ring, now));
            }
            None => {
                let view = call::build(&ring, FIRST_SIZE, look, &tr)?;
                let config = WindowConfig::with_role(Role::CallScreen, "", false);
                let surface = host.open(&config, view, None)?;
                self.shown = Some((surface, ring, FIRST_SIZE));
            }
        }
        self.stale = false;
        Ok(())
    }
}
