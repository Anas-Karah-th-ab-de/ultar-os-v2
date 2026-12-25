//! The bus service `devices`: request dispatch for [`Daemon`].

use crate::access::ADMIN_METHODS;
use crate::daemon::Daemon;
use crate::recheck::HEALTH_INTERVAL;
use std::time::Instant;
use ultar_bus::messages::device_external::{
    AllowExternal, External, ExternalDevices, ExternalReply, ForbidExternal,
};
use ultar_bus::messages::device_service::{
    ClearQuarantine, List, Rescan, Rollback, Shutdown, ShutdownReply, Switch, SERVICE,
};
use ultar_bus::messages::devices::DeviceIdentity;
use ultar_bus::{BusError, Client, ErrorCode, IncomingRequest, ServiceEndpoint};
use ultar_service::log::{Level, Record};

/// How often the daemon looks at the kernel's event counter file between requests when the
/// kernel refuses the event socket (`/sys/kernel/uevent_seqnum`; nothing to wait on then). With
/// the socket it waits without a time limit ([`Daemon::serve`]).
pub const KERNEL_EVENT_POLL: std::time::Duration = std::time::Duration::from_secs(1);

/// When a question to the person could not be put (the notification service is still starting), it is
/// tried again after this time.
const ASK_AGAIN: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether the daemon keeps serving after a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// Wait for the next request.
    Continue,
    /// `devices.shutdown` was answered: stop.
    Stop,
}

impl Daemon {
    /// Registers the service `devices` on the bus.
    pub fn register(bus: &Client) -> Result<ServiceEndpoint, BusError> {
        bus.register(SERVICE)
    }

    /// Answers one request. A reply that cannot be sent (caller gone) is not an error of
    /// the daemon; the state change it reports has happened and is published.
    pub fn handle(&mut self, request: IncomingRequest) -> Flow {
        let mut flow = Flow::Continue;
        let method = request.method().to_string();
        if let Some(operation) = ADMIN_METHODS.iter().find(|name| **name == method) {
            if !self.access.is_admin(request.caller()) {
                // Refused before the request is even decoded: a caller
                // without the permission learns nothing about the state.
                self.logger.emit(
                    Record::new(Level::Warn, "devd.admin_refused")
                        .word("op", operation)
                        .id_or_invalid("peer", request.caller()),
                );
                let _ = request.fail(ErrorCode::PermissionDenied);
                return flow;
            }
        }
        let _sent = match method.as_str() {
            "list" => request.respond::<List>(|_| Ok(self.list())),
            "switch" => request.respond::<Switch>(|call| {
                Ok(self.switch(&call.address, &call.driver, &call.version))
            }),
            "rollback" => request.respond::<Rollback>(|call| Ok(self.rollback(&call.address))),
            "clear_quarantine" => {
                request.respond::<ClearQuarantine>(|call| Ok(self.clear_quarantine(call)))
            }
            "rescan" => request.respond::<Rescan>(|call| Ok(self.rescan(call.address.as_deref()))),
            // the bus policy alone decides who may ask (Settings and the phone)
            "identity" => request.respond::<DeviceIdentity>(|_| Ok(self.identity())),
            "external" => request.respond::<External>(|_| {
                Ok(ExternalDevices {
                    devices: self.external.list(),
                })
            }),
            "allow_external" => request.respond::<AllowExternal>(|call| {
                let refused = self.external.allow(&call.id).err();
                self.log_external("devd.external_allowed", &call.id, refused.is_none());
                Ok(ExternalReply { refused })
            }),
            "forbid_external" => request.respond::<ForbidExternal>(|call| {
                let refused = self.external.forbid(&call.id).err();
                self.log_external("devd.external_forbidden", &call.id, refused.is_none());
                Ok(ExternalReply { refused })
            }),
            // Only a well-formed request stops the daemon.
            "shutdown" => request.respond::<Shutdown>(|_| {
                flow = Flow::Stop;
                Ok(ShutdownReply {})
            }),
            _ => request.fail(ErrorCode::UnknownMethod),
        };
        flow
    }

    /// Serves requests until `devices.shutdown` arrives (`Ok`) or the bus connection ends
    /// for good (`Err`), and reads the hardware again when a device came, went or changed its
    /// binding. It waits for the bus endpoint and the kernel's event socket together in one
    /// `poll`; in the quiet the daemon wakes only for the health check of the active drivers
    /// ([`crate::recheck::HEALTH_INTERVAL`]). Without the
    /// event socket (the kernel refuses it) or the endpoint's bell it looks at the event counter
    /// file every [`KERNEL_EVENT_POLL`] between requests.
    pub fn serve(&mut self, endpoint: &ServiceEndpoint) -> Result<(), BusError> {
        let events = ultar_sys::uevent::UeventSocket::open().ok();
        match (events, endpoint.bell()) {
            (Some(events), Ok(bell)) => self.serve_polled(endpoint, bell, &events),
            _ => self.serve_paced(endpoint),
        }
    }

    /// [`Self::serve`] with the endpoint's bell and the event socket in one `poll`.
    fn serve_polled(
        &mut self,
        endpoint: &ServiceEndpoint,
        bell: &ultar_sys::Bell,
        events: &ultar_sys::uevent::UeventSocket,
    ) -> Result<(), BusError> {
        use std::os::fd::AsFd;
        let mut look = Instant::now() + HEALTH_INTERVAL;
        loop {
            // quiet first, then take every waiting request: one that comes after rings again
            bell.quiet();
            while let Some(request) = endpoint.try_recv()? {
                if self.handle(request) == Flow::Stop {
                    return Ok(());
                }
                self.note_kernel_events();
            }
            let again = self.external_step();
            let left = look.saturating_duration_since(Instant::now());
            if left.is_zero() {
                look = Instant::now() + self.recheck();
                continue;
            }
            let left = if again { left.min(ASK_AGAIN) } else { left };
            let mut wait = vec![bell.as_fd(), events.as_fd()];
            wait.extend(self.asker.as_ref().map(|a| a.bell().as_fd()));
            let ready = ultar_sys::poll_readable(&wait, Some(left))
                .map_err(|errno| BusError::Io(std::io::Error::from_raw_os_error(errno.0)))?;
            if ready.get(1) == Some(&true) {
                // every event that is there now, then one look at the hardware for all of them
                let (mut changed, mut broken) = (false, false);
                loop {
                    match events.next(Some(std::time::Duration::ZERO)) {
                        Ok(Some(_)) => changed = true,
                        Ok(None) => break,
                        Err(_) => {
                            broken = true;
                            break;
                        }
                    }
                }
                if changed || broken {
                    let _ = self.rescan(None);
                }
                if broken {
                    // the socket failed for good: the counter file from now on
                    return self.serve_paced(endpoint);
                }
            }
        }
    }

    /// [`Self::serve`] without the event socket: the event counter file between requests.
    fn serve_paced(&mut self, endpoint: &ServiceEndpoint) -> Result<(), BusError> {
        let mut look = Instant::now() + HEALTH_INTERVAL;
        loop {
            if Instant::now() >= look {
                look = Instant::now() + self.recheck();
            }
            self.external_step();
            match endpoint.recv_timeout(KERNEL_EVENT_POLL) {
                Ok(request) => {
                    if self.handle(request) == Flow::Stop {
                        return Ok(());
                    }
                    self.note_kernel_events();
                }
                Err(BusError::Timeout) => {
                    if self.kernel_events_pending() {
                        let _ = self.rescan(None);
                    }
                }
                Err(error) => return Err(error),
            }
        }
    }
}
