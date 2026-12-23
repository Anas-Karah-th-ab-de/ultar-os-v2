//! Asking the person through the Files window and answering the waiting app (moved unchanged out of `handover.rs`).

use super::*;

impl Handover {
    /// Answers every waiting app whose time is over: nothing was chosen.
    pub(super) fn expire(picks: &mut Vec<Waiting>, now: Instant) {
        let mut i = 0;
        while i < picks.len() {
            if picks[i].until <= now {
                picks.swap_remove(i).cancel();
            } else {
                i += 1;
            }
        }
    }

    pub(super) fn take_pick(&self, ticket: &str) -> Option<Waiting> {
        let mut picks = lock(&self.picks);
        Self::expire(&mut picks, Instant::now());
        let found = picks.iter().position(|w| w.ticket == ticket)?;
        Some(picks.swap_remove(found))
    }

    /// What `request` (`pick`, `pick_ticket` or `pick_place`) wants, and where the window starts.
    pub(super) fn asked(request: &IncomingRequest) -> Result<(Want, String), ErrorCode> {
        match request.method() {
            PickTicket::METHOD => {
                decoded::<PickTicket>(request).map(|call| (Want::Ticket(call.service), call.start))
            }
            PickPlace::METHOD => match decoded::<PickPlace>(request)? {
                // a setting names what is there: never a new file, nothing is written
                PickPlace { purpose, start }
                    if matches!(purpose, Purpose::File | Purpose::Folder) =>
                {
                    Ok((Want::Place(purpose), start))
                }
                _ => Err(Refusal::Invalid.code()),
            },
            // no folder is ever handed over
            _ => match decoded::<Pick>(request)? {
                call if call.purpose == Purpose::Folder => Err(Refusal::Invalid.code()),
                call => Ok((Want::Descriptor(call.purpose), call.start)),
            },
        }
    }

    /// The picker request for `purpose` at `start`: its ticket and the URI that starts
    /// Files with it.
    pub(super) fn pick_request(purpose: Purpose, start: &str) -> Result<(String, String), Refusal> {
        let start = if start.is_empty() { PICK_START } else { start };
        if start.len() > MAX_PLACE || start.chars().any(char::is_control) {
            return Err(Refusal::Invalid);
        }
        let ticket = random_ticket().ok_or(Refusal::Storage)?;
        let uri = filepick::request_uri(start, purpose, &ticket).ok_or(Refusal::Invalid)?;
        Ok((ticket, uri))
    }

    /// `launcher.pick`, `launcher.pick_ticket` and `launcher.pick_place`: starts the Files window
    /// as the picker (`start_picker` gets the URI and says whether it started) and keeps
    /// `request` until [`Self::picked`].
    pub fn pick(&self, request: IncomingRequest, start_picker: &dyn Fn(&str) -> bool) {
        let asked = Self::asked(&request).and_then(|(want, start)| {
            Self::pick_request(want.shown(), &start)
                .map(|r| (want, r))
                .map_err(Refusal::code)
        });
        let (want, (ticket, uri)) = match asked {
            Ok(asked) => asked,
            Err(code) => {
                let _ = request.fail(code);
                return;
            }
        };
        let caller = request.caller().to_owned();
        {
            let mut picks = lock(&self.picks);
            let now = Instant::now();
            Self::expire(&mut picks, now);
            // an app waits for one choice: its older request ends as cancelled
            if let Some(old) = picks.iter().position(|w| w.caller == caller) {
                picks.swap_remove(old).cancel();
            }
            if picks.len() >= MAX_PICKS {
                let _ = request.fail(Refusal::Limit.code());
                return;
            }
            picks.push(Waiting {
                caller,
                ticket: ticket.clone(),
                want,
                request,
                until: now + Duration::from_secs(PICK_SECONDS),
            });
        }
        if !start_picker(&uri) {
            if let Some(waiting) = self.take_pick(&ticket) {
                let _ = waiting.request.fail(Refusal::Start.code());
            }
        }
    }

    /// What Files said (`files.picked`): the caller that waits with this ticket gets the
    /// chosen file as an open descriptor (or a ticket for its sender), or "cancelled".
    /// Any other ticket is ignored.
    pub fn picked(&self, picked: &Picked) {
        let Some(waiting) = self.take_pick(&picked.ticket) else {
            return;
        };
        let Some(choice) = &picked.choice else {
            return waiting.cancel();
        };
        let Waiting {
            want,
            request,
            caller,
            ..
        } = waiting;
        if let Want::Place(_) = want {
            // only Files says what was chosen; the service that follows the setting checks it
            let choice = Some(choice.clone());
            let _ = request.reply(&PickPlaceReply { choice });
            return;
        }
        let Some(place) = self.place_of(&choice.path) else {
            let _ = request.fail(Refusal::Invalid.code());
            return;
        };
        let _ = match want {
            Want::Descriptor(purpose) => match self.open_for(purpose, &place, picked.replace) {
                Ok((file, made)) => {
                    // what was handed over is what this app may offer or save into
                    self.remember(&caller, &place, made);
                    let name = Some(place.name);
                    request.reply_with_fds(&PickReply { name }, &[file.as_fd()])
                }
                Err(refusal) => request.fail(refusal.code()),
            },
            Want::Place(_) => return,
            Want::Ticket(service) => match self.issue(&service, &place) {
                Ok(ticket) => request.reply(&PickTicketReply {
                    chosen: Some(ticket),
                }),
                Err(refusal) => request.fail(refusal.code()),
            },
        };
    }
}
