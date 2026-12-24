//! Dragging data between windows for an app (`proto::drag`, OFFEN-PLAN 3.21): what it drags out
//! of its window, and what is dragged over its window and let go there.
//!
//! The app starts a drag with [`UiWindow::start_drag`] while the person holds the press (a list
//! that is dragged out of the window); its own window is one of those the drag may end on. An app
//! that takes drops reads [`UiWindow::take_drag_events`] after every
//! [`dispatch`](UiWindow::dispatch), answers [`DragInput::Over`] with
//! [`UiWindow::accept_drag`] and asks with [`UiWindow::read_drop`] for the data of a
//! [`DragInput::Dropped`].

use super::{point, UiWindow, MAX_UNHANDLED};
use crate::client::ClientError;
use crate::proto::{DragEvent, Event, Request, TransferId, MAX_CHUNK};
use ultar_ui::event::{Action, Event as UiEvent, PointerButton};
use ultar_ui::Point;

/// Most data an app takes from one drop, and gives to one.
pub const MAX_DROP: usize = 16 << 20;

/// What a drag means for the app, in the order it happened.
#[derive(Clone, Debug, PartialEq)]
pub enum DragInput {
    /// Data of these types is over the window at `pos`; the app says with
    /// [`UiWindow::accept_drag`] whether it takes it there.
    Over {
        /// Where (points in the window).
        pos: Point,
        /// The offered types.
        mimes: Vec<String>,
        /// From this app itself: only then may a private type be believed
        /// ([`DragEvent::Enter`]).
        own_app: bool,
    },
    /// It left the window, or the drag ended without a drop here.
    Left,
    /// The person let go of it here.
    Dropped {
        /// Where (points in the window).
        pos: Point,
        /// The offered types.
        mimes: Vec<String>,
        /// From this app itself, as with [`DragInput::Over`].
        own_app: bool,
    },
    /// The data [`UiWindow::read_drop`] asked for; `None`: there is none (its app is gone, it
    /// is more than [`MAX_DROP`]).
    Data(Option<Vec<u8>>),
    /// The app's own drag: whether the window under the pointer takes it.
    Taken(bool),
    /// The app's own drag is over; `true`: let go over a window that may read it now.
    Ended(bool),
}

/// Data dragged over the window.
struct Over {
    surface: crate::proto::SurfaceId,
    mimes: Vec<String>,
    own_app: bool,
}

/// The drags of a window.
#[derive(Default)]
pub(super) struct Drags {
    /// What the app hears next.
    heard: Vec<DragInput>,
    /// What is over the window now.
    over: Option<Over>,
    /// What the app drags, by type.
    offered: Vec<(String, Vec<u8>)>,
    /// The transfer that reads it, and how far it got.
    sending: Option<(TransferId, usize)>,
    /// The types of the last drop, until the app reads it.
    dropped: Vec<String>,
    /// The type of a drop the app wants to read, until the clipboard is not being read.
    wanted: Option<String>,
    /// The data of a drop as it comes in.
    reading: Option<Vec<u8>>,
}

impl Drags {
    fn hear(&mut self, input: DragInput) {
        // only the last place counts
        let over = |i: &DragInput| matches!(i, DragInput::Over { .. });
        if over(&input) && self.heard.last().is_some_and(over) {
            self.heard.pop();
        }
        if self.heard.len() < MAX_UNHANDLED {
            self.heard.push(input);
        }
    }

    fn moved(&mut self, pos: Point) {
        if let Some(Over { mimes, own_app, .. }) = &self.over {
            let (mimes, own_app) = (mimes.clone(), *own_app);
            self.hear(DragInput::Over {
                pos,
                mimes,
                own_app,
            });
        }
    }

    /// The next chunk for `transfer`, and whether it is the last.
    fn chunk(&mut self, transfer: TransferId, mime: &str) -> (Vec<u8>, bool) {
        let data = self.offered.iter().find(|(m, _)| m == mime);
        let data = data.map_or(&[][..], |(_, d)| d.as_slice());
        let from = match self.sending {
            Some((t, sent)) if t == transfer => sent.min(data.len()),
            _ => 0,
        };
        let to = (from + MAX_CHUNK).min(data.len());
        self.sending = Some((transfer, to));
        (data[from..to].to_vec(), to == data.len())
    }

    /// The app reads a drop: a paste waits.
    pub(super) fn reading(&self) -> bool {
        self.reading.is_some()
    }
}

impl UiWindow {
    /// Drags `data` (each with its type, the best first) out of the window, from the press the
    /// person still holds. The press is over for the widget tree. How it goes on comes with
    /// [`UiWindow::take_drag_events`]; a press that was let go in the meantime ends it at once.
    /// Returns what the widget tree still had to say.
    pub fn start_drag(
        &mut self,
        data: Vec<(String, Vec<u8>)>,
    ) -> Result<Vec<Action>, ClientError> {
        let size: usize = data.iter().map(|(_, d)| d.len()).sum();
        if data.is_empty() || size > MAX_DROP {
            return Err(ClientError::InvalidSize);
        }
        let mimes = data.iter().map(|(m, _)| m.clone()).collect();
        self.app.drags.offered = data;
        self.app.drags.sending = None;
        let serial = self.serial;
        self.client.send(&Request::StartDrag { serial, mimes })?;
        // let go far outside: nothing is pressed or dropped inside the window
        let pos = Point::new(-1.0e6, -1.0e6);
        let button = PointerButton::Primary;
        self.app.held = false;
        let mut actions = self.ui.handle(UiEvent::PointerUp { pos, button }).actions;
        actions.extend(self.ui.handle(UiEvent::PointerLeave).actions);
        Ok(actions)
    }

    /// Whether the app takes a drop where the data is now; until it says so, it does not. Said
    /// again whenever the answer changes with the place.
    pub fn accept_drag(&mut self, accept: bool) -> Result<(), ClientError> {
        let Some(surface) = self.app.drags.over.as_ref().map(|o| o.surface) else {
            return Ok(());
        };
        self.client.send(&Request::AcceptDrag { surface, accept })
    }

    /// Asks for the data of the last drop as `mime`; it comes as [`DragInput::Data`]. A drop is
    /// read once, and within seconds.
    pub fn read_drop(&mut self, mime: &str) -> Result<(), ClientError> {
        let offered = std::mem::take(&mut self.app.drags.dropped);
        if !offered.iter().any(|m| m == mime) {
            self.app.drags.hear(DragInput::Data(None));
            return Ok(());
        }
        self.app.drags.wanted = Some(mime.to_owned());
        self.ask_for_drop()
    }

    /// What the drags mean for the app since the last call, oldest first.
    pub fn take_drag_events(&mut self) -> Vec<DragInput> {
        std::mem::take(&mut self.app.drags.heard)
    }

    /// Sends the request for a drop's data as soon as no paste is under way (a client reads one
    /// thing at a time).
    pub(super) fn ask_for_drop(&mut self) -> Result<(), ClientError> {
        if self.pasting.is_some() || self.app.drags.reading() {
            return Ok(());
        }
        let Some(mime) = self.app.drags.wanted.take() else {
            return Ok(());
        };
        self.app.drags.reading = Some(Vec::new());
        self.client.send(&Request::ReadDrop { mime })
    }

    /// Takes the events of drags; `true` when `event` was one.
    pub(super) fn dragged(&mut self, event: &Event) -> Result<bool, ClientError> {
        let drags = &mut self.app.drags;
        match event {
            Event::Drag(drag) => {
                self.drag_event(drag);
                if let DragEvent::Enter { surface, .. } = *drag {
                    // an app that knows nothing of drags takes none, and the pointer says so
                    let accept = false;
                    self.client.send(&Request::AcceptDrag { surface, accept })?;
                }
            }
            Event::DropOffer { x, y, mimes, .. } => {
                let own_app = drags.over.take().is_some_and(|o| o.own_app);
                drags.dropped = mimes.clone();
                let (pos, mimes) = (point(*x, *y), mimes.clone());
                drags.hear(DragInput::Dropped {
                    pos,
                    mimes,
                    own_app,
                });
            }
            Event::SendRequest { transfer, mime }
                if drags.sending.is_some_and(|(t, _)| t == *transfer) =>
            {
                let (data, last) = drags.chunk(*transfer, mime);
                let transfer = *transfer;
                self.client.send(&Request::SendData {
                    transfer,
                    data,
                    last,
                })?;
            }
            Event::Data { data, last, .. } if drags.reading() => {
                let mut all = drags.reading.take().unwrap_or_default();
                all.extend_from_slice(data);
                if *last {
                    let whole = (all.len() <= MAX_DROP).then_some(all);
                    drags.hear(DragInput::Data(whole));
                } else {
                    // more than it takes is not kept, only counted
                    all.truncate(MAX_DROP + 1);
                    drags.reading = Some(all);
                }
            }
            Event::TransferCancelled { .. } if drags.reading() => {
                drags.reading = None;
                drags.hear(DragInput::Data(None));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn drag_event(&mut self, drag: &DragEvent) {
        let drags = &mut self.app.drags;
        match drag {
            DragEvent::Enter {
                surface,
                x,
                y,
                mimes,
                own_app,
            } => {
                drags.over = Some(Over {
                    surface: *surface,
                    mimes: mimes.clone(),
                    own_app: *own_app,
                });
                drags.moved(point(*x, *y));
            }
            DragEvent::Motion { x, y, .. } => drags.moved(point(*x, *y)),
            DragEvent::Leave { .. } => {
                drags.over = None;
                drags.hear(DragInput::Left);
            }
            DragEvent::Taken { taken } => drags.hear(DragInput::Taken(*taken)),
            DragEvent::Ended { dropped } => drags.hear(DragInput::Ended(*dropped)),
            DragEvent::Read { transfer } => drags.sending = Some((*transfer, 0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_goes_out_in_chunks_and_only_for_its_transfer() {
        let long = vec![7u8; MAX_CHUNK + 3];
        let mut drags = Drags {
            offered: vec![("a".into(), long), ("b".into(), b"x".to_vec())],
            sending: Some((TransferId(4), 0)),
            ..Drags::default()
        };
        let (first, last) = drags.chunk(TransferId(4), "a");
        assert_eq!((first.len(), last), (MAX_CHUNK, false));
        let (rest, last) = drags.chunk(TransferId(4), "a");
        assert_eq!((rest.len(), last), (3, true));
        // the next reader starts at the beginning, an unknown type is empty
        assert_eq!(drags.chunk(TransferId(5), "b"), (b"x".to_vec(), true));
        assert_eq!(drags.chunk(TransferId(6), "c"), (Vec::new(), true));
    }

    #[test]
    fn only_the_last_place_is_kept_and_nothing_else_is_lost() {
        let mut drags = Drags::default();
        let over = |x| DragInput::Over {
            pos: Point::new(x, 0.0),
            mimes: vec!["a".into()],
            own_app: false,
        };
        drags.hear(over(1.0));
        drags.hear(over(2.0));
        drags.hear(DragInput::Left);
        drags.hear(over(3.0));
        assert_eq!(drags.heard, vec![over(2.0), DragInput::Left, over(3.0)]);
    }
}
