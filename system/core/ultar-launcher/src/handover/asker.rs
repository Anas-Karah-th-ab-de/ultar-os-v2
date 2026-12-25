//! Who waits for the person's choice: an app on the bus, or one in a cell without a bus whose
//! bridge asked over the files channel ([`crate::cellfiles`]). Both get the same thing.

use super::*;
use std::os::unix::net::UnixStream;
use ultar_bus::cellfiles::{answer, Answer};
use ultar_bus::messages::filepick::Choice;

/// Where the answer of a cell's question goes.
pub struct CellAsker {
    /// The launcher's end of the channel; it does not block.
    pub stream: UnixStream,
    /// The question's number.
    pub id: u32,
}

impl CellAsker {
    /// The same question once more, for another answer to it (`None`: no descriptor is free).
    pub(crate) fn again(&self) -> Option<Self> {
        let (stream, id) = (self.stream.try_clone().ok()?, self.id);
        Some(Self { stream, id })
    }

    /// Answers; `false`: the cell is gone or reads nothing.
    pub fn say(&self, what: &Answer, file: Option<&File>) -> bool {
        answer(&self.stream, self.id, what, file.map(AsFd::as_fd)).is_ok()
    }
}

/// A caller of `launcher.pick`, `pick_ticket` or `pick_place`.
pub(super) enum Asker {
    Bus(IncomingRequest),
    Cell(CellAsker),
}

impl Asker {
    pub(super) fn fail(self, refusal: Refusal) {
        match self {
            Self::Bus(request) => {
                let _ = request.fail(refusal.code());
            }
            Self::Cell(cell) => {
                cell.say(&Answer::Refused, None);
            }
        }
    }

    /// Nothing was chosen.
    pub(super) fn cancel(self, want: &Want) {
        let _ = match (self, want) {
            (Self::Cell(cell), _) => {
                cell.say(&Answer::Cancelled, None);
                return;
            }
            (Self::Bus(r), Want::Descriptor(_) | Want::Path(_)) => r.reply(&PickReply {
                name: None,
                path: None,
            }),
            (Self::Bus(r), Want::Ticket(_)) => r.reply(&PickTicketReply { chosen: None }),
            (Self::Bus(r), Want::Place(_)) => r.reply(&PickPlaceReply { choice: None }),
        };
    }

    /// The chosen file, open; `false`: it did not arrive.
    pub(super) fn chosen(self, name: String, file: &File) -> bool {
        match self {
            Self::Bus(request) => {
                let reply = PickReply {
                    name: Some(name),
                    path: None,
                };
                request.reply_with_fds(&reply, &[file.as_fd()]).is_ok()
            }
            Self::Cell(cell) => cell.say(&Answer::Chosen { name }, Some(file)),
        }
    }

    /// The chosen file as the caller's own cell shows it; a cell without a bus never gets one.
    pub(super) fn path(self, name: String, path: String) {
        match self {
            Self::Bus(request) => {
                let (name, path) = (Some(name), Some(path));
                let _ = request.reply(&PickReply { name, path });
            }
            cell @ Self::Cell(_) => cell.fail(Refusal::Invalid),
        }
    }

    /// The chosen place, for a setting; a cell never gets one.
    pub(super) fn place(self, choice: Choice) {
        match self {
            Self::Bus(request) => {
                let choice = Some(choice);
                let _ = request.reply(&PickPlaceReply { choice });
            }
            cell @ Self::Cell(_) => cell.fail(Refusal::Invalid),
        }
    }

    /// The ticket for the sending service; a cell never gets one.
    pub(super) fn ticket(self, ticket: Ticket) {
        match self {
            Self::Bus(request) => {
                let chosen = Some(ticket);
                let _ = request.reply(&PickTicketReply { chosen });
            }
            cell @ Self::Cell(_) => cell.fail(Refusal::Invalid),
        }
    }
}
