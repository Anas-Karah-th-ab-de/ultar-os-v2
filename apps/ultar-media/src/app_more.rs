//! What the boards MediaVideo and MediaMusic add to the player (OFFEN-PLAN 9.7c–e): the
//! volume of the app with mute, the choice of the subtitle track, full screen, and the play
//! list beside the player – saved lists, random order, repeating.

use crate::app::{Command, MediaApp};
use crate::app_pictures::Painting;
use crate::files::SubTrack;
use crate::playlist::Repeat;
use ultar_place::Place;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, IconButton, Label, List, ListItem, Menu, MenuItem, Select, Slider, Text,
};

/// Menu id of "no subtitles"; track `i` is `TRACK + i`; "Add a subtitle file…" is `ADD`.
const OFF: u32 = 1;
const ADD: u32 = 2;
const TRACK: u32 = 10;
/// Steps of the volume slider (per cent).
const VOLUME_STEP: f32 = 5.0;

/// What a track is called in the menu: the file it comes from, its language, or both.
fn track_label(track: &SubTrack) -> Label {
    let language = track.language.as_deref().and_then(crate::languages::name);
    match (language, &track.file) {
        (language, Some(file)) => {
            let name = match language {
                Some(language) => format!("{file} · {language}"),
                None => file.clone(),
            };
            Label::key_with("media.subtitles.beside", &[("name", &name)])
        }
        (Some(language), None) => {
            Label::key_with("media.subtitles.inside", &[("language", language)])
        }
        (None, None) => Label::key("media.subtitles.inside_plain"),
    }
}

impl MediaApp {
    /// The subtitle track shown: `None` off.
    pub fn track(&self) -> Option<usize> {
        self.subs.track
    }

    /// The subtitle tracks: (language inside the file, file beside it).
    pub fn tracks(&self) -> Vec<(Option<&str>, Option<&str>)> {
        self.subs
            .tracks
            .iter()
            .map(|t| (t.language.as_deref(), t.file.as_deref()))
            .collect()
    }

    /// Shows subtitle track `index` (`None`: none).
    pub fn choose_track(&mut self, index: Option<usize>) -> Result<(), UiError> {
        let index = index.filter(|i| *i < self.subs.tracks.len());
        self.subs.track = index;
        let chosen = index.and_then(|i| self.subs.tracks.get(i));
        let pictures = chosen.and_then(|t| t.pictures.clone());
        self.subs.cues = chosen.map_or_else(Vec::new, |t| t.cues.clone());
        self.subs.painting = pictures.and_then(Painting::start);
        self.rebuild()
    }

    /// The volume of the app (0.0–1.0) and whether it is muted.
    pub fn volume(&self) -> (f32, bool) {
        (self.sound.volume, self.sound.muted)
    }

    /// The play list followed.
    pub fn play_list(&self) -> &crate::playlist::PlayList {
        &self.listing.list
    }

    /// The saved lists of the folder, and the one followed (`None`: the folder).
    pub fn saved_lists(&self) -> (&[String], Option<&str>) {
        (&self.listing.saved, self.listing.chosen.as_deref())
    }

    /// `true` while the window asks for full screen.
    pub fn fullscreen(&self) -> bool {
        self.sound.fullscreen
    }

    /// The node of an entry of the play list.
    pub fn list_item(&self, name: &str) -> Option<NodeId> {
        let hit = self.nodes.items.iter().find(|(_, n)| n == name);
        hit.map(|(node, _)| *node)
    }

    /// The node of the volume slider and of the list choice.
    pub fn volume_node(&self) -> Option<NodeId> {
        self.nodes.volume
    }

    /// The node of the choice of the saved list.
    pub fn lists_node(&self) -> Option<NodeId> {
        self.nodes.lists
    }

    /// Sets the volume (0.0–1.0) of this app.
    pub fn set_volume(&mut self, volume: f32) {
        self.sound.volume = volume.clamp(0.0, 1.0);
        if let Some(p) = &self.player {
            p.set_volume(self.sound.volume);
        }
    }

    /// The file before or after this one (`step` < 0: before), drawing the random order.
    pub(crate) fn step(&mut self, step: isize) -> Option<Place> {
        let place = self.place.clone()?;
        let now = self.listing.entry(&place)?;
        let name = if step < 0 {
            self.listing.list.before(&now)?
        } else {
            self.listing.list.after(&now, false)?
        };
        Some(self.listing.place(&place, &name))
    }

    /// The commands of the boards MediaVideo/MediaMusic; `true` when `command` was one.
    pub(crate) fn extra(&mut self, command: Command) -> Result<bool, UiError> {
        match command {
            Command::Open => self.ask_file(),
            Command::Mute => {
                self.sound.muted = !self.sound.muted;
                if let Some(p) = &self.player {
                    p.set_muted(self.sound.muted);
                }
            }
            Command::Subtitles => {
                let Some(node) = self.button(Command::Subtitles) else {
                    return Ok(true);
                };
                let mut items = vec![MenuItem::new(OFF, Label::key("media.subtitles.off"))
                    .checked(self.subs.track.is_none())];
                for (i, t) in self.subs.tracks.iter().enumerate() {
                    let item = MenuItem::new(TRACK + i as u32, track_label(t));
                    items.push(item.checked(self.subs.track == Some(i)));
                }
                items.push(
                    MenuItem::new(ADD, Label::key("media.subtitles.add"))
                        .icon(IconId::Plus)
                        .separated(),
                );
                self.ui.open_menu(node, Menu::new(items))?;
                return Ok(true);
            }
            Command::Fullscreen => self.sound.fullscreen = !self.sound.fullscreen,
            Command::List => self.listing.shown = !self.listing.shown,
            Command::Shuffle => self.listing.list.shuffle = !self.listing.list.shuffle,
            Command::Repeat => self.listing.list.repeat = self.listing.list.repeat.next(),
            Command::Save => {
                // the name is asked first (board MediaMusic: "Saves the current list under a name")
                let base = self.ui.translator().t("media.list.base").into_owned();
                let taken = self.listing.saved.clone();
                let free = crate::playlist::free_name(&base, &taken);
                let stem = free.trim_end_matches(".m3u8").to_owned();
                self.listing.naming = Some(stem);
            }
            Command::SaveName => return self.save_named().map(|()| true),
            Command::SaveCancel => self.listing.naming = None,
            _ => return Ok(false),
        }
        self.rebuild()?;
        Ok(true)
    }

    /// Volume, subtitle menu, the saved list and an entry of the list; `true` when taken.
    pub(crate) fn more_action(&mut self, action: &Action) -> Result<bool, UiError> {
        match action.kind {
            ActionKind::MenuChosen(ADD) => {
                self.ask_subtitles();
                Ok(true)
            }
            ActionKind::MenuChosen(id) => {
                let track = id.checked_sub(TRACK).map(|i| i as usize);
                if id == OFF || track.is_some() {
                    self.choose_track(track)?;
                }
                Ok(true)
            }
            ActionKind::DragEnded { target, .. } => self.dropped(action.node, target),
            ActionKind::Submitted if Some(action.node) == self.nodes.name_field => {
                self.save_named()?;
                Ok(true)
            }
            ActionKind::ValueChanged(v) if Some(action.node) == self.nodes.volume => {
                self.set_volume(v / 100.0);
                Ok(true)
            }
            ActionKind::Selected(i) if Some(action.node) == self.nodes.lists => {
                self.choose_list(i)?;
                Ok(true)
            }
            ActionKind::Activated => {
                let hit = self.nodes.items.iter().find(|(n, _)| *n == action.node);
                let Some((_, name)) = hit.cloned() else {
                    return Ok(false);
                };
                if let Some(place) = self.place.clone() {
                    self.open_place(self.listing.place(&place, &name))?;
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Choice `i` of the list choice: 0 the folder, then the saved lists.
    fn choose_list(&mut self, i: usize) -> Result<(), UiError> {
        let Some(place) = self.place.clone() else {
            return Ok(());
        };
        let (shuffle, repeat) = (self.listing.list.shuffle, self.listing.list.repeat);
        if self.listing.chosen.is_none() {
            // the saved lists shown are those of the folder that plays
            self.listing.base.clone_from(&place.folder);
        }
        let names = match i
            .checked_sub(1)
            .and_then(|k| self.listing.saved.get(k))
            .cloned()
        {
            Some(list) => {
                let base = &self.listing.base;
                let names = crate::files::read_list(&self.areas, base, &list).unwrap_or_default();
                // only files that are there
                let there = |n: &String| {
                    let place = crate::playlist::place_in(base, n);
                    crate::files::is_there(&self.areas, &place)
                };
                let names: Vec<String> = names.into_iter().filter(there).collect();
                self.listing.chosen = Some(list);
                names
            }
            None => {
                self.listing.chosen = None;
                self.listing.saved = crate::files::lists_in(&self.areas, &place.folder);
                self.siblings.clone()
            }
        };
        self.listing.list = crate::playlist::PlayList::of(names);
        (self.listing.list.shuffle, self.listing.list.repeat) = (shuffle, repeat);
        let now = self.listing.entry(&place);
        let inside = now.is_some_and(|n| self.listing.list.names.contains(&n));
        match self.listing.list.names.first().cloned() {
            Some(first) if !inside => self.open_place(self.listing.place(&place, &first)),
            _ => self.rebuild(),
        }
    }

    fn open_place(&mut self, place: Place) -> Result<(), UiError> {
        let (chosen, saved) = (self.listing.chosen.clone(), self.listing.saved.clone());
        let list = self.listing.list.clone();
        self.open(place);
        // opening a file of the list keeps the list
        (self.listing.chosen, self.listing.list) = (chosen, list);
        self.listing.saved = saved;
        self.rebuild()
    }

    /// The tools beside the commands and, when shown, the play list.
    pub(crate) fn list_pane(&mut self) -> Result<(), UiError> {
        let root = self.ui.root();
        let flex = Flex::row()
            .padding(Padding::symmetric(Space::S12, Space::S8))
            .gap(Space::S8)
            .cross(CrossAlign::Center)
            .main(MainAlign::Center);
        let bar = self.ui.add_sized(root, flex, Sizing::AUTO)?;
        let toggles = [
            (
                Command::Shuffle,
                IconId::Shuffle,
                shuffle_key(self.listing.list.shuffle),
                self.listing.list.shuffle,
            ),
            (
                Command::Repeat,
                IconId::Repeat,
                repeat_key(self.listing.list.repeat),
                self.listing.list.repeat != Repeat::Off,
            ),
            (
                Command::Mute,
                IconId::Volume,
                mute_key(self.sound.muted),
                self.sound.muted,
            ),
        ];
        for (command, icon, key, on) in toggles {
            let node = self
                .ui
                .add(bar, Button::new(Label::key(key)).icon(icon).toggled(on))?;
            self.nodes.buttons.push((node, command));
        }
        let volume = Slider::new(Label::key("media.volume"), 0.0, 100.0, VOLUME_STEP)
            .value((self.sound.volume * 100.0).round());
        let volume = self
            .ui
            .add_sized(bar, volume, Sizing::width(VOLUME_WIDTH))?;
        self.ui.set_disabled(volume, self.sound.muted)?;
        self.nodes.volume = Some(volume);
        let rest = [
            (Command::Subtitles, IconId::Subtitles, "media.subtitles"),
            (Command::List, IconId::Apps, "media.list"),
            (
                Command::Fullscreen,
                IconId::Max,
                fullscreen_key(self.sound.fullscreen),
            ),
        ];
        for (command, icon, key) in rest {
            let node = self.ui.add(bar, IconButton::new(icon, Label::key(key)))?;
            self.ui.set_disabled(node, !self.enabled(command))?;
            self.nodes.buttons.push((node, command));
        }
        if self.listing.shown {
            self.entries()?;
        }
        Ok(())
    }

    /// The play list: the saved list followed, "Save list", the entries.
    fn entries(&mut self) -> Result<(), UiError> {
        let root = self.ui.root();
        let pane = self.ui.add_sized(
            root,
            Flex::column()
                .padding(Padding::symmetric(Space::S12, Space::S8))
                .gap(Space::S8),
            Sizing::AUTO,
        )?;
        let head = self
            .ui
            .add(pane, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
        let mut options = vec![Label::key("media.list.folder")];
        options.extend(self.listing.saved.iter().map(|n| Label::data(n)));
        let chosen = self
            .listing
            .chosen
            .as_ref()
            .and_then(|c| self.listing.saved.iter().position(|n| n == c))
            .map_or(0, |i| i + 1);
        let select = Select::new(Label::key("media.list.choose"), options).selected(chosen);
        self.nodes.lists = Some(self.ui.add_sized(head, select, Sizing::grow(1))?);
        let save = Button::new(Label::key("media.list.save")).variant(ButtonVariant::Quiet);
        let save = self.ui.add(head, save)?;
        self.ui.set_disabled(save, !self.enabled(Command::Save))?;
        self.nodes.buttons.push((save, Command::Save));
        let list = self
            .ui
            .add(pane, List::navigation().name(Label::key("media.list")))?;
        let now = self.place.as_ref().and_then(|p| self.listing.entry(p));
        for name in self.listing.list.names.clone().iter().take(MAX_SHOWN) {
            let mut item = ListItem::new(Label::data(name));
            if Some(name) == now.as_ref() {
                item = item.selected().icon(IconId::Play);
            }
            let node = self.ui.add(list, item)?;
            // the order changes by dragging an entry onto another one
            self.ui.set_draggable(node, true)?;
            self.ui.set_drop_target(node, true)?;
            self.nodes.items.push((node, name.clone()));
        }
        let count = self.listing.list.names.len().to_string();
        self.ui.add(
            pane,
            Text::new(Label::key_with("media.list.count", &[("count", &count)]))
                .color(ColorRole::TextMuted),
        )?;
        Ok(())
    }
}

/// Width of the volume slider.
const VOLUME_WIDTH: f32 = 160.0;
/// Most entries the list shows (a folder with thousands of songs scrolls by "next").
const MAX_SHOWN: usize = 200;

fn shuffle_key(on: bool) -> &'static str {
    if on {
        "media.shuffle.on"
    } else {
        "media.shuffle.off"
    }
}

fn repeat_key(r: Repeat) -> &'static str {
    match r {
        Repeat::Off => "media.repeat.off",
        Repeat::List => "media.repeat.list",
        Repeat::One => "media.repeat.one",
    }
}

fn mute_key(muted: bool) -> &'static str {
    if muted {
        "media.unmute"
    } else {
        "media.mute"
    }
}

fn fullscreen_key(on: bool) -> &'static str {
    if on {
        "media.fullscreen.leave"
    } else {
        "media.fullscreen"
    }
}
