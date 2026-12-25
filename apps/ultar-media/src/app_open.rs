//! Opening a file (part of [`crate::app::MediaApp`]): one below the app's places by its name
//! (Files, the play list), or one the person chooses in the system's picker ("Open…", Ctrl+O).
//! The picker gives the open file and its name, no place: it plays at once, and when it lies
//! among the places the app has itself, the other files of its folder follow in the list and
//! the subtitle files beside it can be chosen, as if it had been opened in Files.

use crate::app::{Command, MediaApp, Seen};
use crate::app_state::{Inside, Wanted};
use crate::continued::Going;
use crate::files::{self, Around, Opened};
use crate::playlist::PlayList;
use std::fs::File;
use ultar_place::locate::{self, Search};
use ultar_place::{OpenError, Place};
use ultar_playback::player::{Player, Status};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label};

impl MediaApp {
    /// Opens the file at `place`.
    pub(crate) fn open(&mut self, place: Place) {
        let opened = files::open(&self.areas, &place);
        self.play(place, opened);
    }

    /// Plays `file`, which the person chose, called `name`; its folder is looked for meanwhile
    /// ([`MediaApp::poll`] takes it).
    pub fn open_handed(&mut self, file: File, name: &str) -> Result<(), UiError> {
        let search = Search::start(&file, name, &self.areas);
        let place = Place {
            folder: Vec::new(),
            name: name.to_owned(),
        };
        self.play(place, files::handed(file, name));
        self.asking.search = Some(search);
        self.rebuild()
    }

    fn play(&mut self, place: Place, opened: Result<Opened, OpenError>) {
        // the old player's threads stop when it is dropped
        (self.player, self.failed) = (None, None);
        self.subs.cues.clear();
        // the searches for the file before end
        self.subs.searches.clear();
        (self.subs.painting, self.asking.search) = (None, None);
        self.seen = Seen::after(self.seen.played.take());
        self.going = Going::default();
        match opened {
            Ok(opened) => self.begin(&place, opened),
            Err(e) => self.failed = Some(e),
        }
        self.place = Some(place);
    }

    fn begin(&mut self, place: &Place, opened: Opened) {
        let mime = files::mime_of(&place.name);
        self.subs.track = self.subs.by_itself(opened.tracks.len());
        self.subs.cues = opened.cues;
        if self.subs.track.is_none() {
            self.subs.cues.clear();
        }
        self.subs.tracks = opened.tracks;
        let film = files::is_matroska_name(&place.name).then(|| opened.source.clone());
        self.subs
            .searches
            .extend(Inside::look(opened.pictures, film));
        let moved = self.place.as_ref().map(|p| &p.folder) != Some(&place.folder);
        // a saved list goes on while its files play, also those of folders below it
        let entry = self.listing.entry(place);
        let follows = entry.is_some_and(|e| self.listing.list.names.contains(&e));
        if moved && !follows {
            self.listing.chosen = None;
        }
        self.siblings = opened.siblings;
        if self.listing.chosen.is_none() {
            self.listing.saved = opened.lists;
            // the folder's list is kept while it is the same (the round of random order too)
            if moved || self.listing.list.names != self.siblings {
                self.follow_folder();
            }
        }
        self.going = Going::with(&opened.source);
        let player = Player::open_with(opened.source, mime, None, &self.pcm);
        player.set_volume(self.sound.volume);
        player.set_muted(self.sound.muted);
        self.player = Some(player);
    }

    /// The files of the folder become the play list; order and repeating stay as chosen.
    fn follow_folder(&mut self) {
        let list = &mut self.listing.list;
        let (shuffle, repeat) = (list.shuffle, list.repeat);
        *list = PlayList::of(self.siblings.clone());
        (list.shuffle, list.repeat) = (shuffle, repeat);
    }

    /// The system's picker can be asked.
    pub(crate) fn can_ask(&self) -> bool {
        let picker = self.asking.picker.as_ref();
        picker.is_some_and(ultar_pick::Picker::available)
    }

    /// "Open…": the picker, in the folder of the file that plays.
    pub(crate) fn ask_file(&mut self) {
        self.ask(Wanted::File);
    }

    /// Takes the folder of a chosen file, once it is found; `true` when the window changed.
    pub(crate) fn take_place(&mut self) -> Result<bool, UiError> {
        let Some(search) = &mut self.asking.search else {
            return Ok(false);
        };
        let found = search
            .place()
            .and_then(|path| locate::place_in(&self.areas, path));
        if found.is_none() && search.busy() {
            return Ok(false);
        }
        self.asking.search = None;
        let around = found.and_then(|p| Some((files::around(&self.areas, &p)?, p)));
        let Some((around, place)) = around else {
            return Ok(false);
        };
        self.settle(place, around)?;
        Ok(true)
    }

    /// The file that plays lies at `place`, with `around` beside it.
    fn settle(&mut self, place: Place, around: Around) -> Result<(), UiError> {
        self.place = Some(place);
        self.siblings = around.siblings;
        self.listing.saved = around.lists;
        self.follow_folder();
        let search = Inside::look(around.pictures, None);
        self.subs.searches.extend(search);
        // the files beside the video come first in the menu; the first one is shown unless
        // the person chose something meanwhile
        let (subs, new) = (&mut self.subs, around.beside.len());
        let as_opened = subs.track == Some(0) || subs.tracks.is_empty();
        subs.tracks.splice(0..0, around.beside);
        let track = match subs.track {
            _ if as_opened && new > 0 => subs.by_itself(new),
            track => track.map(|t| t + new),
        };
        self.choose_track(track)
    }

    /// "Open…" below a state in which nothing plays (only with a picker).
    pub(crate) fn open_button(&mut self, state: NodeId) -> Result<(), UiError> {
        let status = self.status();
        let idle = matches!(
            status,
            None | Some(Status::Unsupported(_) | Status::FetchFailed(_))
        );
        if !idle || !self.can_ask() {
            return Ok(());
        }
        let button = Button::new(Label::key("media.open")).variant(ButtonVariant::Primary);
        let button = self.ui.add(state, button)?;
        self.nodes.buttons.push((button, Command::Open));
        Ok(())
    }
}
