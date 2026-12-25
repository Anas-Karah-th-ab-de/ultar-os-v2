//! The bus side of the screen service: the mesh says a session begins, ends, or brings
//! the viewer's input; this service streams the screen, or the one window the person chose,
//! back through `mesh.view_picture`.
//!
//! The stream runs on a helper thread of the service loop ([`Bus::later`]); the loop only
//! passes commands to it, and shows the notification with the Stop button.

use crate::diff::Rect;
use crate::engine::{Engine, Sink, Step};
use crate::notice;
use crate::screen::{Compositor, Screen};
use crate::seat::Seat;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use ultar_bus::messages::mesh::{MeshState, Peer, Right};
use ultar_bus::messages::mesh_view::{
    RemoteInput, ServeEvent, ViewLocked, ViewPicture, ViewReady, ViewStop,
};
use ultar_bus::messages::notify::{Dismiss, InvokedHint, TakeInvoked};
use ultar_bus::messages::session::SessionState;
use ultar_bus::{Client, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_service::log::{Level, Record};
use ultar_svckit::{Bus, Service};

/// Name of the service on the bus (it offers no calls).
pub const SERVICE: &str = "screend";
/// Longest wait for the mesh to answer one call.
const CALL: Duration = Duration::from_secs(5);
/// Input events kept for the next look; more are dropped (a flood cannot pile up).
const MAX_QUEUED: usize = 256;

enum Cmd {
    Input(RemoteInput),
    End,
    /// The person in front changed or left: the screen is not the viewed person's any more.
    Locked,
}

struct Worker {
    id: u64,
    tx: Sender<Cmd>,
}

/// The screen service.
pub struct ScreendService {
    compositor: PathBuf,
    worker: Option<Worker>,
    note: Option<u64>,
    seat: Seat,
    /// A paired device may ask to see this screen at any moment ([`may_watch`]).
    may_watch: bool,
}

/// Whether a paired device may ask for the screen of this one: the mesh is on, and the person
/// gave a device the right to control it ([`Right::Control`], off after pairing).
pub fn may_watch(state: &MeshState) -> bool {
    let may = |p: &Peer| p.paired && p.rights.contains(&Right::Control);
    state.enabled && state.peers.iter().any(may)
}

/// The mesh as the engine's sink: a rectangle is taken when the mesh says so.
struct MeshSink<'a> {
    client: &'a Client,
    id: u64,
}

impl Sink for MeshSink<'_> {
    fn size(&mut self, width: u32, height: u32) -> bool {
        ready(self.client, self.id, (width, height))
    }

    fn picture(&mut self, rect: Rect, data: Vec<u8>) -> bool {
        let call = ViewPicture {
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: rect.h,
            data,
        };
        self.client.call(&call, CALL).is_ok_and(|r| r.taken)
    }
}

/// Tells the mesh the size of the picture (0 x 0: there is none); `true` when it goes on.
fn ready(client: &Client, id: u64, (width, height): (u32, u32)) -> bool {
    let call = ViewReady { id, width, height };
    client.call(&call, CALL).is_ok_and(|r| r.ok)
}

impl ScreendService {
    /// Shows and operates the screen of the compositor at `compositor`.
    pub fn new(compositor: PathBuf) -> Self {
        Self {
            compositor,
            worker: None,
            note: None,
            seat: Seat::default(),
            may_watch: false,
        }
    }

    fn begin(&mut self, id: u64, viewer: String, window: Option<u32>, bus: &Bus<'_, Self>) {
        if self.worker.is_some() {
            return;
        }
        if !self.seat.begin() {
            // nobody is in front (sign-in screen): there is no screen to show
            self.seat.end();
            let _ = bus.call(&ViewLocked {}, CALL);
            return;
        }
        let (tx, rx) = channel();
        let compositor = self.compositor.clone();
        let started = bus.later(move |client| {
            stream(client, id, (&compositor, window), &rx);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| service.stopped(id, bus))
        });
        if !started {
            ready(bus.client(), id, (0, 0));
            return;
        }
        self.worker = Some(Worker { id, tx });
        bus.log(Record::new(Level::Info, "screend.begin"));
        let post = notice::watched(&viewer);
        let _ = bus.later(move |client| {
            let note = client.call(&post, CALL).ok().map(|r| r.id);
            Box::new(move |service: &mut Self, _: &Bus<'_, Self>| service.note = note)
        });
    }

    fn stopped(&mut self, id: u64, bus: &Bus<'_, Self>) {
        if self.worker.as_ref().is_some_and(|w| w.id == id) {
            self.worker = None;
            self.seat.end();
        }
        if let Some(note) = self.note.take() {
            let _ = bus.later(move |client| {
                let _ = client.call(&Dismiss { id: note }, CALL);
                Box::new(|_: &mut Self, _: &Bus<'_, Self>| {})
            });
        }
        bus.log(Record::new(Level::Info, "screend.end"));
    }

    fn command(&self, id: u64, cmd: Cmd) {
        if let Some(w) = self.worker.as_ref().filter(|w| w.id == id) {
            let _ = w.tx.send(cmd);
        }
    }

    /// The person pressed Stop in the notification.
    fn invoked(&mut self, bus: &Bus<'_, Self>) {
        let note = self.note;
        let _ = bus.later(move |client| {
            let taken = client
                .call(&TakeInvoked {}, CALL)
                .map(|r| r.invoked)
                .unwrap_or_default();
            let stop = taken
                .iter()
                .any(|i| Some(i.id) == note && i.action == notice::STOP);
            if stop {
                let _ = client.call(&ViewStop {}, CALL);
            }
            Box::new(|_: &mut Self, _: &Bus<'_, Self>| {})
        });
    }
}

/// Streams the screen (or the window) of session `id` until it ends; the mesh is told how.
fn stream(
    client: &Client,
    id: u64,
    (compositor, window): (&Path, Option<u32>),
    rx: &Receiver<Cmd>,
) {
    let begun = Compositor::open(compositor, window).and_then(Engine::begin);
    let Ok((engine, size)) = begun else {
        ready(client, id, (0, 0));
        return;
    };
    if ready(client, id, size) {
        run(engine, MeshSink { client, id }, rx);
    }
}

/// Looks until the session ends. The engine ends before the mesh hears of it: with the
/// connection to the compositor everything the viewer held is let go.
fn run<S: Screen>(mut engine: Engine<S>, mut sink: MeshSink<'_>, rx: &Receiver<Cmd>) {
    let mut queue: VecDeque<RemoteInput> = VecDeque::new();
    let client = sink.client;
    let locked = loop {
        let mut wait = match engine.step(&mut || queue.pop_front(), &mut sink) {
            Step::Wait(wait) => wait,
            Step::Locked => break true,
            Step::Gone => {
                drop(engine);
                let _ = client.call(&ViewStop {}, CALL);
                return;
            }
        };
        let end = loop {
            match rx.recv_timeout(wait) {
                Ok(Cmd::Input(i)) => {
                    if queue.len() < MAX_QUEUED {
                        queue.push_back(i);
                    }
                    wait = Duration::ZERO; // input is looked after at once
                }
                Ok(Cmd::Locked) => break Some(true),
                Ok(Cmd::End) | Err(RecvTimeoutError::Disconnected) => break Some(false),
                Err(RecvTimeoutError::Timeout) => break None,
            }
        };
        if let Some(locked) = end {
            break locked;
        }
    };
    drop(engine);
    if locked {
        let _ = client.call(&ViewLocked {}, CALL);
    }
}

impl Service for ScreendService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![
            ServeEvent::TOPIC,
            InvokedHint::TOPIC,
            SessionState::TOPIC,
            MeshState::TOPIC,
        ]
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn request(&mut self, request: IncomingRequest, _bus: &Bus<'_, Self>) {
        let _ = request.fail(ErrorCode::UnknownMethod);
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        if event.topic == SessionState::TOPIC {
            if let Ok(state) = event.decode::<SessionState>() {
                if self.seat.observe(state.user) {
                    if let Some(w) = self.worker.as_ref() {
                        let _ = w.tx.send(Cmd::Locked);
                    }
                }
            }
            return;
        }
        if event.topic == MeshState::TOPIC {
            if let Ok(state) = event.decode::<MeshState>() {
                self.may_watch = may_watch(&state);
            }
            return;
        }
        if event.topic == InvokedHint::TOPIC {
            if let Ok(hint) = event.decode::<InvokedHint>() {
                if hint.sender == bus.client().identity() {
                    self.invoked(bus);
                }
            }
            return;
        }
        match event.decode::<ServeEvent>() {
            Ok(ServeEvent::Begin { id, viewer, window }) => self.begin(id, viewer, window, bus),
            Ok(ServeEvent::Input { id, input }) => self.command(id, Cmd::Input(input)),
            Ok(ServeEvent::End { id }) => self.command(id, Cmd::End),
            Err(_) => {}
        }
    }

    /// A session runs, or could begin: the mesh begins one with an event that a service asleep
    /// would not hear. The mesh's state (a device got the right) wakes it before that.
    fn in_use(&self) -> bool {
        self.worker.is_some() || self.may_watch
    }
}
