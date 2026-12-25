//! Addresses for an app that runs already (OFFEN-PLAN 6.13 b, 2.7). An app whose data belongs to
//! one process says `[open] running = true` in its manifest; when somebody opens an address with
//! it while it runs, the launcher keeps the address, says on `launcher.opening` only for which
//! app one waits, and gives it to that app alone (`launcher.take_opening`).
//!
//! The waiting is done by a thread of its own, so that a window that sleeps until something
//! happens can wait for an address together with its other descriptors ([`Openings::fd`]).

use rustix::pipe::PipeFlags;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use ultar_bus::messages::launcher::{launcher_id, OpeningWaits, TakeOpening, TakeOpeningReply};
use ultar_bus::{Client, TypedSubscription};

/// The launcher answers at once.
const TIME: Duration = Duration::from_secs(5);

/// What the launcher has for this app.
pub struct Openings {
    arrived: Receiver<TakeOpeningReply>,
    /// Readable while something may have arrived.
    bell: OwnedFd,
}

/// The thread's side of [`Openings`].
struct Waiter {
    bus: Client,
    app: String,
    waits: TypedSubscription<OpeningWaits>,
    out: Sender<TakeOpeningReply>,
    bell: OwnedFd,
}

impl Waiter {
    /// Fetches what waits; `false`: nobody listens any more.
    fn fetch(&self) -> bool {
        let Ok(opening) = self.bus.call(&TakeOpening {}, TIME) else {
            return true;
        };
        if opening.uri.is_none() {
            return true;
        }
        // a full pipe rings already
        self.out.send(opening).is_ok() && {
            let _ = rustix::io::write(&self.bell, b"!");
            true
        }
    }

    fn run(self) {
        // an address may have come between the end of the app before and this start
        let mut heard = self.fetch();
        while heard {
            match self.waits.recv() {
                Ok(said) if said.app == self.app => heard = self.fetch(),
                Ok(_) => {}
                Err(_) => return,
            }
        }
    }
}

impl Openings {
    /// Follows the launcher for `app` (its id as the launcher knows it, or its full id); `None`
    /// when it may not.
    pub fn follow(bus: Client, app: &str) -> Option<Openings> {
        let waits = bus.subscribe::<OpeningWaits>().ok()?;
        let flags = PipeFlags::CLOEXEC | PipeFlags::NONBLOCK;
        let (bell, ring) = rustix::pipe::pipe_with(flags).ok()?;
        let (out, arrived) = channel();
        let waiter = Waiter {
            app: launcher_id(app).to_owned(),
            bell: ring,
            bus,
            waits,
            out,
        };
        let thread = std::thread::Builder::new().name("ultar-openings".into());
        thread.spawn(move || waiter.run()).ok()?;
        Some(Openings { arrived, bell })
    }

    /// The next address that arrived, with the token of the action that asked for it.
    pub fn take(&mut self) -> Option<TakeOpeningReply> {
        let mut rung = [0u8; 16];
        while rustix::io::read(&self.bell, &mut rung).is_ok_and(|n| n > 0) {}
        self.arrived.try_recv().ok()
    }

    /// Readable when an address arrived.
    pub fn fd(&self) -> BorrowedFd<'_> {
        self.bell.as_fd()
    }
}
