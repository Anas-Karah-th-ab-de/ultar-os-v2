//! The rest of the boards MediaVideo and MediaMusic (OFFEN-PLAN 9.7c/9.7d): a subtitle file
//! chosen in the system's picker ("Add a subtitle file…"), the order of the list changed by
//! dragging, and the name of a list to save.

use crate::app::{Command, MediaApp};
use crate::app_state::{Inside, Wanted};
use crate::files::{PictureFile, SubTrack};
use std::fs::File;
use ultar_place::has_ending;
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Dialog, Label, Text, TextField};

impl MediaApp {
    /// Lets the window ask the person for files through the launcher (the binary's bus).
    pub fn set_picker(&mut self, picker: ultar_pick::Picker) -> Result<(), UiError> {
        self.asking.picker = Some(picker);
        self.rebuild()
    }

    /// "Add a subtitle file…": the system's picker opens in the video's folder.
    pub(crate) fn ask_subtitles(&mut self) {
        self.ask(Wanted::Subtitles);
    }

    /// Asks for a file in the system's picker, which opens in the folder of the file that
    /// plays (else where the picker starts by itself).
    pub(crate) fn ask(&mut self, wanted: Wanted) {
        self.asking.wanted = wanted;
        let known = self.place.as_ref().filter(|p| !p.folder.is_empty());
        let start = known.map_or_else(String::new, |p| {
            ultar_place::uri_of(p.folder.iter().map(String::as_str).chain([""]))
        });
        match &self.asking.picker {
            Some(picker) => picker.ask(ultar_pick::Purpose::File, start),
            None => self.asking.failed = wanted == Wanted::Subtitles,
        }
    }

    /// Takes the picker's answer; `true` when the window changed.
    pub(crate) fn take_picked(&mut self) -> Result<bool, UiError> {
        let Some(answer) = self
            .asking
            .picker
            .as_ref()
            .and_then(ultar_pick::Picker::take)
        else {
            return Ok(false);
        };
        match answer {
            ultar_pick::Picked::Open(kept, name) if self.asking.wanted == Wanted::File => {
                self.open_handed(kept.into_file(), &name)?;
            }
            _ if self.asking.wanted == Wanted::File => {
                (self.player, self.place) = (None, None);
                self.failed = Some(ultar_place::OpenError::Denied);
                self.rebuild()?;
            }
            ultar_pick::Picked::Open(kept, name) if has_ending(&name, &PictureFile::ENDINGS) => {
                self.add_pictures(kept.into_file(), &name)?;
            }
            ultar_pick::Picked::Open(kept, name) => {
                let mut file = kept.into_file();
                let bytes = ultar_pick::read_bounded(&mut file, crate::subtitles::MAX_FILE)
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                self.add_subtitles(&name, &String::from_utf8_lossy(&bytes))?;
            }
            _ => self.asking.failed = true,
        }
        Ok(true)
    }

    /// A subtitle file the person chose: its lines become a track of their own, shown now.
    /// `false` when the file has no line the player can read.
    pub fn add_subtitles(&mut self, name: &str, text: &str) -> Result<bool, UiError> {
        let cues = crate::subtitles::parse_named(name, text);
        if cues.is_empty() {
            self.asking.failed = true;
            self.rebuild()?;
            return Ok(false);
        }
        self.asking.failed = false;
        self.subs.tracks.push(SubTrack {
            language: None,
            file: Some(name.to_owned()),
            cues,
            pictures: None,
        });
        let last = self.subs.tracks.len() - 1;
        self.choose_track(Some(last))?;
        Ok(true)
    }

    /// A file of pictures the person chose: its first track is shown once it is looked through
    /// ([`MediaApp::poll`]). An `.idx` and its `.sub` belong together; chosen alone, the other one
    /// is looked for beside the video.
    pub fn add_pictures(&mut self, file: File, name: &str) -> Result<(), UiError> {
        let folder = self.place.as_ref().map(|p| p.folder.as_slice());
        let pair = folder.filter(|f| !f.is_empty() && !has_ending(name, &["sup"]));
        let pair = pair.and_then(|f| PictureFile::pair_in(&self.areas, f, name));
        let chosen = pair.or_else(|| PictureFile::of(file, name));
        let search = Inside::look(chosen.into_iter().collect(), None);
        self.asking.failed = search.is_none();
        self.subs.searches.extend(search.map(Inside::chosen));
        self.rebuild()
    }

    /// The field of the question for the name of a list to save, while it is open.
    pub fn name_field(&self) -> Option<NodeId> {
        self.nodes.name_field
    }

    /// `true` after a subtitle file could not be taken (said below the player).
    pub fn subtitle_failed(&self) -> bool {
        self.asking.failed
    }

    /// An entry of the list was dragged onto `target`: it takes that place.
    pub(crate) fn dropped(
        &mut self,
        node: NodeId,
        target: Option<NodeId>,
    ) -> Result<bool, UiError> {
        let name_of = |n: NodeId| {
            self.nodes
                .items
                .iter()
                .find(|(i, _)| *i == n)
                .map(|(_, name)| name.clone())
        };
        let (Some(from), Some(to)) = (name_of(node), target.and_then(name_of)) else {
            return Ok(false);
        };
        if self.listing.list.move_to(&from, &to) {
            self.rebuild()?;
        }
        Ok(true)
    }

    /// Saves the list under the name typed; a name that cannot be used or is taken is said
    /// under the field.
    pub(crate) fn save_named(&mut self) -> Result<(), UiError> {
        let Some(field) = self.nodes.name_field else {
            return Ok(());
        };
        let typed = self.ui.text(field)?.to_owned();
        let Some(file) = crate::playlist::file_name(&typed) else {
            return self
                .ui
                .set_error(field, Some(Label::key("media.list.name_bad")));
        };
        let Some(place) = self.place.clone() else {
            return Ok(());
        };
        if self.listing.chosen.is_none() {
            self.listing.base = place.folder;
        }
        // beside the list it came from: its entries are named from there
        let (base, list) = (&self.listing.base, &self.listing.list);
        let saved = crate::files::save_list_as(&self.areas, base, &file, list);
        let Some(name) = saved else {
            return self
                .ui
                .set_error(field, Some(Label::key("media.list.name_taken")));
        };
        self.listing.saved.push(name.clone());
        self.listing.saved.sort();
        self.listing.chosen = Some(name);
        self.listing.naming = None;
        self.rebuild()
    }

    /// What is typed of the name so far stays when the window is built anew.
    pub(crate) fn keep_name(&mut self) {
        let typed = self.nodes.name_field.and_then(|f| self.ui.text(f).ok());
        if let (Some(name), Some(typed)) = (&mut self.listing.naming, typed) {
            typed.clone_into(name);
        }
    }

    /// The question for the name of the list to save.
    pub(crate) fn name_dialog(&mut self) -> Result<(), UiError> {
        if self.asking.failed {
            let root = self.ui.root();
            let said = Text::new(Label::key("media.subtitles.failed")).color(ColorRole::TextMuted);
            self.ui.add(root, said)?;
        }
        let Some(name) = self.listing.naming.clone() else {
            return Ok(());
        };
        let root = self.ui.root();
        let dialog = self
            .ui
            .add(root, Dialog::new(Label::key("media.list.save_title")))?;
        let field = TextField::new(Label::key("media.list.name"))
            .text(&name)
            .labelled();
        let field = self.ui.add(dialog, field)?;
        self.nodes.name_field = Some(field);
        let row = self
            .ui
            .add(dialog, Flex::row().gap(Space::S8).main(MainAlign::End))?;
        let cancel = Button::new(Label::key("media.list.cancel"));
        let cancel = self.ui.add(row, cancel)?;
        self.nodes.buttons.push((cancel, Command::SaveCancel));
        let save = Button::new(Label::key("media.list.save")).variant(ButtonVariant::Primary);
        let save = self.ui.add(row, save)?;
        self.nodes.buttons.push((save, Command::SaveName));
        self.ui.set_default_action(dialog, Some(save))?;
        self.ui.set_cancel_action(dialog, Some(cancel))?;
        self.ui.open_dialog(dialog)?;
        self.ui.focus(field)?;
        Ok(())
    }
}
