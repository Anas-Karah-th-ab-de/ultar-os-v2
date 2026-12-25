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
            // no folder is ever handed over; the answer carries one file
            _ => match decoded::<Pick>(request)? {
                call if matches!(call.purpose, Purpose::Folder | Purpose::Several) => {
                    Err(Refusal::Invalid.code())
                }
                call if call.by_path => Ok((Want::Path(call.purpose), call.start)),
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
    /// as the picker (`start_picker` gets the URI, whether only the caller's own areas are of
    /// use, and says whether it started) and keeps `request` until [`Self::picked`].
    pub fn pick(&self, request: IncomingRequest, start_picker: &StartPicker<'_>) {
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
        self.park(
            caller,
            want,
            (ticket, uri),
            Asker::Bus(request),
            start_picker,
        );
    }

    /// The same for an app in a cell without a bus ([`crate::cellfiles`]): `purpose` is never a
    /// folder, `name` the one suggested for a new file.
    pub fn pick_from_cell(
        &self,
        caller: &str,
        (purpose, name): (Purpose, &str),
        asker: CellAsker,
        start_picker: &StartPicker<'_>,
    ) {
        let start = match name {
            "" => String::new(),
            name => format!("{PICK_START}{}", percent_encode(name)),
        };
        let asker = Asker::Cell(asker);
        if purpose == Purpose::Folder {
            return asker.fail(Refusal::Invalid);
        }
        match Self::pick_request(purpose, &start) {
            Ok(request) => {
                let want = Want::Descriptor(purpose);
                self.park(caller.to_owned(), want, request, asker, start_picker);
            }
            Err(refusal) => asker.fail(refusal),
        }
    }

    /// The cell of `caller` is gone: nobody waits for its choice any more. Without this a late
    /// "save" would leave an empty file nobody asked for.
    pub fn cell_gone(&self, caller: &str) {
        lock(&self.picks).retain(|w| w.caller != caller);
    }

    /// Keeps `asker` until [`Self::picked`] and starts the picker with the request's URI.
    fn park(
        &self,
        caller: String,
        want: Want,
        (ticket, uri): (String, String),
        asker: Asker,
        start_picker: &StartPicker<'_>,
    ) {
        let own = want.own_places();
        {
            let mut picks = lock(&self.picks);
            let now = Instant::now();
            Self::expire(&mut picks, now);
            // an app waits for one choice: its older request ends as cancelled
            if let Some(old) = picks.iter().position(|w| w.caller == caller) {
                picks.swap_remove(old).cancel();
            }
            if picks.len() >= MAX_PICKS {
                return asker.fail(Refusal::Limit);
            }
            picks.push(Waiting {
                caller,
                ticket: ticket.clone(),
                want,
                asker,
                given: 0,
                until: now + Duration::from_secs(PICK_SECONDS),
            });
        }
        if !start_picker(&uri, own) {
            if let Some(waiting) = self.take_pick(&ticket) {
                waiting.asker.fail(Refusal::Start);
            }
        }
    }

    /// One file of a choice of several ([`Purpose::Several`]): the cell that waits with this
    /// ticket gets it and goes on waiting, until Files says that this was all. One that cannot
    /// be handed over is left out. `false`: not such a choice, or its end.
    fn one_of_several(&self, picked: &Picked) -> bool {
        let Some(choice) = &picked.choice else {
            return false;
        };
        let (caller, cell) = {
            let mut picks = lock(&self.picks);
            let waiting = picks.iter_mut().find(|w| w.ticket == picked.ticket);
            let Some(waiting) = waiting else {
                return false;
            };
            let (Want::Descriptor(Purpose::Several), Asker::Cell(cell)) =
                (&waiting.want, &waiting.asker)
            else {
                return false;
            };
            waiting.given += 1;
            let again = cell.again().filter(|_| waiting.given <= MAX_SEVERAL);
            let Some(cell) = again else {
                return true;
            };
            (waiting.caller.clone(), cell)
        };
        let place = self.place_of(&choice.path);
        let opened = place.map(|p| (self.open_for(Purpose::Several, &p, false), p));
        if let Some((Ok((file, _)), place)) = opened {
            self.remember(&caller, &place, false);
            let name = place.name;
            cell.say(&ultar_bus::cellfiles::Answer::Chosen { name }, Some(&file));
        }
        true
    }

    /// What Files said (`files.picked`): the caller that waits with this ticket gets the
    /// chosen file as an open descriptor (or a ticket for its sender), or "cancelled".
    /// Any other ticket is ignored. `shown` says how the caller's own cell shows a path of
    /// the host (for [`Pick::by_path`]).
    pub fn picked(&self, picked: &Picked, shown: &dyn Fn(&str, &str) -> Option<String>) {
        if self.one_of_several(picked) {
            return;
        }
        let Some(waiting) = self.take_pick(&picked.ticket) else {
            return;
        };
        let Some(choice) = &picked.choice else {
            return waiting.cancel();
        };
        let Waiting {
            want,
            asker,
            caller,
            ..
        } = waiting;
        if let Want::Place(_) = want {
            // only Files says what was chosen; the service that follows the setting checks it
            return asker.place(choice.clone());
        }
        let Some(place) = self.place_of(&choice.path) else {
            return asker.fail(Refusal::Invalid);
        };
        match want {
            Want::Path(purpose) => {
                let own = shown(&caller, &choice.path);
                self.answer_path(purpose, (&caller, place), own, asker);
            }
            Want::Descriptor(purpose) => match self.open_for(purpose, &place, picked.replace) {
                Ok((file, made)) => {
                    // what was handed over is what this app may offer or save into
                    self.remember(&caller, &place, made);
                    if !asker.chosen(place.name, &file) && made {
                        // the app is gone: the new file nobody writes goes too
                        let _ = self.discard(&caller, &file.into());
                    }
                }
                Err(refusal) => asker.fail(refusal),
            },
            Want::Place(_) => {}
            Want::Ticket(service) => match self.issue(&service, &place) {
                Ok(ticket) => asker.ticket(ticket),
                Err(refusal) => asker.fail(refusal),
            },
        }
    }
    /// Answers an app that works with paths: `own` is the path under which its cell shows
    /// `place`. A new file is made by the app itself, so only a place of its own will do; an
    /// existing one that lies elsewhere is handed over for reading.
    fn answer_path(
        &self,
        purpose: Purpose,
        (caller, place): (&str, Place),
        own: Option<String>,
        asker: Asker,
    ) {
        if purpose == Purpose::Save {
            return match own {
                Some(path) => {
                    let name = place.name.clone();
                    // it may offer the file it makes there for handing over
                    self.choose(caller, place, false);
                    asker.path(name, path)
                }
                None => asker.fail(Refusal::Invalid),
            };
        }
        match (self.open_for(Purpose::File, &place, false), own) {
            (Ok(_), Some(path)) => asker.path(place.name, path),
            (Ok((file, made)), None) => {
                self.remember(caller, &place, made);
                asker.chosen(place.name, &file);
            }
            (Err(refusal), _) => asker.fail(refusal),
        }
    }
}
