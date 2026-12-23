//! The player's window: the file Files handed over, the other music and videos of its folder,
//! play and pause, moving in the file. The playing itself runs on the threads of
//! `ultar-playback`; the window asks it where it stands ([`MediaApp::poll`]).

use crate::app_state::{Asking, Inside, Listing, Sound};
use crate::files;
use crate::frame;
use std::path::PathBuf;
use std::time::Duration;
use ultar_place::{place_of, OpenError, Place};
use ultar_playback::player::{Player, Status};
use ultar_ui::canvas::Canvas;
use ultar_ui::event::{Action, ActionKind, Event, Key};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{EmptyState, Label, PixelArea};

/// The step of the two jump commands and of the arrow keys.
pub const JUMP: Duration = Duration::from_secs(10);

/// What the bar's buttons do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// The file before this one in the folder.
    Prev,
    /// Ten seconds back.
    Back,
    /// Play, pause, or play again after the end.
    Toggle,
    /// Ten seconds forward.
    Forward,
    /// The file after this one in the folder.
    Next,
    /// Mutes or unmutes this app (`media.mute`).
    Mute,
    /// Opens the list of subtitle tracks (`media.subtitles`).
    Subtitles,
    /// Full screen and back (`media.fullscreen`).
    Fullscreen,
    /// Shows or hides the play list (`media.list`).
    List,
    /// Random order on or off (`media.shuffle`).
    Shuffle,
    /// No repeat → the list → this file (`media.repeat`).
    Repeat,
    /// Asks for the name of the list to save (`media.list.save`).
    Save,
    /// Saves the list under the name typed.
    SaveName,
    /// Closes the question for the name; nothing is saved.
    SaveCancel,
}

impl Command {
    /// Every command, in the order of the bar.
    pub const ALL: [Command; 5] = [
        Command::Prev,
        Command::Back,
        Command::Toggle,
        Command::Forward,
        Command::Next,
    ];
}

/// The nodes the window updates between two builds.
#[derive(Default)]
pub(crate) struct Nodes {
    pub(crate) buttons: Vec<(NodeId, Command)>,
    /// The volume of the app (`media.volume`).
    pub(crate) volume: Option<NodeId>,
    /// The choice of the saved list (`media.list.choose`).
    pub(crate) lists: Option<NodeId>,
    /// The entries of the play list (`media.list.item`).
    pub(crate) items: Vec<(NodeId, String)>,
    /// The field for the name of a list to save.
    pub(crate) name_field: Option<NodeId>,
    pub(crate) picture: Option<NodeId>,
    pub(crate) slider: Option<NodeId>,
    pub(crate) time: Option<NodeId>,
    pub(crate) subtitle: Option<NodeId>,
}

/// What the window last showed of the player (a difference is a reason to paint).
#[derive(Default)]
struct Seen {
    status: Option<Status>,
    serial: u64,
    has_picture: bool,
    second: Option<u64>,
    /// Start of the subtitle line shown (`None`: none).
    cue: Option<Duration>,
}

/// The media player's window.
pub struct MediaApp {
    /// The widget tree (the binary swaps it into its window).
    pub ui: Ui,
    pub(crate) areas: PathBuf,
    pub(crate) place: Option<Place>,
    pub(crate) siblings: Vec<String>,
    pub(crate) player: Option<Player>,
    failed: Option<OpenError>,
    /// The lines of the video's subtitle file.
    pub(crate) cues: Vec<crate::subtitles::Cue>,
    /// What can be chosen in the subtitle menu, and what is shown (`None`: off).
    pub(crate) tracks: Vec<crate::files::SubTrack>,
    pub(crate) track: Option<usize>,
    /// The search for the text tracks inside a Matroska file, while it runs.
    inside: Option<Inside>,
    /// The play list and the saved lists of the folder.
    pub(crate) listing: Listing,
    /// The volume of the app and full screen.
    pub(crate) sound: Sound,
    pub(crate) nodes: Nodes,
    seen: Seen,
    /// Another sound card node than the system's (tests).
    pub pcm: Option<String>,
    /// Asks the person for a subtitle file (`launcher.pick`).
    pub(crate) asking: Asking,
}

/// `m:ss`, or `h:mm:ss` from an hour on.
pub fn clock_text(at: Duration) -> String {
    let s = at.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

impl MediaApp {
    /// A window playing the file `uri` names (`files://…`), or an empty one.
    pub fn new(ui: Ui, areas: PathBuf, uri: Option<&str>) -> Result<MediaApp, UiError> {
        MediaApp::with(ui, areas, uri, None)
    }

    /// As [`MediaApp::new`], with another sound card node (tests).
    pub fn with(
        ui: Ui,
        areas: PathBuf,
        uri: Option<&str>,
        pcm: Option<&str>,
    ) -> Result<MediaApp, UiError> {
        let mut app = MediaApp {
            ui,
            areas,
            place: None,
            siblings: Vec::new(),
            player: None,
            failed: None,
            cues: Vec::new(),
            tracks: Vec::new(),
            track: None,
            inside: None,
            listing: Listing::default(),
            sound: Sound {
                volume: 1.0,
                muted: false,
                fullscreen: false,
            },
            nodes: Nodes::default(),
            seen: Seen::default(),
            pcm: pcm.map(str::to_owned),
            asking: Asking::default(),
        };
        match uri.map(place_of) {
            Some(Some(place)) => app.open(place),
            // a URI that names no file below the areas
            Some(None) => app.failed = Some(OpenError::Missing),
            None => {}
        }
        app.rebuild()?;
        Ok(app)
    }

    /// Opens `place` (the play list's entries, `app_more`).
    pub(crate) fn reopen(&mut self, place: Place) {
        self.open(place);
    }

    fn open(&mut self, place: Place) {
        // the old player's threads stop when it is dropped
        (self.player, self.failed) = (None, None);
        self.cues.clear();
        // the search in the file before ends
        self.inside = None;
        self.seen = Seen::default();
        match files::open(&self.areas, &place) {
            Ok(files::Opened {
                source,
                siblings,
                cues,
                tracks,
                lists,
            }) => {
                let mime = files::mime_of(&place.name);
                (self.siblings, self.cues) = (siblings, cues);
                self.track = (!tracks.is_empty()).then_some(0);
                self.tracks = tracks;
                if files::is_matroska_name(&place.name) {
                    self.inside = Inside::look(source.clone());
                }
                let moved = self.place.as_ref().map(|p| &p.folder) != Some(&place.folder);
                // a saved list goes on while its files play, also those of folders below it
                let entry = self.listing.entry(&place);
                let follows = entry.is_some_and(|e| self.listing.list.names.contains(&e));
                if moved && !follows {
                    self.listing.chosen = None;
                }
                if self.listing.chosen.is_none() {
                    self.listing.saved = lists;
                }
                // the folder's list is kept while it is the same (the round of random order too)
                if self.listing.chosen.is_none()
                    && (moved || self.listing.list.names != self.siblings)
                {
                    let names = self.siblings.clone();
                    let (shuffle, repeat) = (self.listing.list.shuffle, self.listing.list.repeat);
                    self.listing.list = crate::playlist::PlayList::of(names);
                    (self.listing.list.shuffle, self.listing.list.repeat) = (shuffle, repeat);
                }
                let player = match &self.pcm {
                    Some(pcm) => Player::open_with(source, mime, None, pcm),
                    None => Player::open(source, mime, None),
                };
                player.set_volume(self.sound.volume);
                player.set_muted(self.sound.muted);
                self.player = Some(player);
            }
            Err(e) => self.failed = Some(e),
        }
        self.place = Some(place);
    }

    /// The file's name, its number among the media files of its folder, and how many.
    pub fn position(&self) -> Option<(&str, usize, usize)> {
        let place = self.place.as_ref()?;
        let index = self.siblings.iter().position(|n| *n == place.name);
        Some((
            &place.name,
            index.map_or(1, |i| i + 1),
            self.siblings.len().max(1),
        ))
    }

    /// Where the player stands (`None`: no file is open).
    pub fn status(&self) -> Option<Status> {
        self.player.as_ref().map(Player::status)
    }

    /// Why the file could not be opened.
    pub fn failed(&self) -> Option<OpenError> {
        self.failed
    }

    /// Time played and the length, when a file plays.
    pub fn time(&self) -> Option<(Duration, Option<Duration>)> {
        self.player.as_ref().map(Player::position)
    }

    /// The picture area's node (a video with pictures).
    pub fn picture_node(&self) -> Option<NodeId> {
        self.nodes.picture
    }

    /// The node of a command's button.
    pub fn button(&self, command: Command) -> Option<NodeId> {
        let hit = self.nodes.buttons.iter().find(|(_, c)| *c == command);
        hit.map(|(n, _)| *n)
    }

    /// The slider of the place in the file (when the length is known).
    pub fn slider(&self) -> Option<NodeId> {
        self.nodes.slider
    }

    /// The file before (`step` < 0) or after this one in the play list.
    fn sibling(&self, step: isize) -> Option<Place> {
        let place = self.place.as_ref()?;
        let now = self.listing.entry(place)?;
        let name = if step < 0 {
            self.listing.list.before(&now)?
        } else {
            // a look ahead that does not draw the random order
            let mut list = self.listing.list.clone();
            list.after(&now, false)?
        };
        Some(self.listing.place(place, &name))
    }

    fn playable(&self) -> bool {
        matches!(
            self.status(),
            Some(Status::Playing | Status::Paused | Status::Ended)
        )
    }

    /// Whether a command can be used now.
    pub fn enabled(&self, command: Command) -> bool {
        match command {
            Command::Prev => self.sibling(-1).is_some(),
            Command::Next => self.sibling(1).is_some(),
            Command::Back | Command::Toggle | Command::Forward => self.playable(),
            Command::Mute | Command::List | Command::Shuffle | Command::Repeat => true,
            // a video: its tracks, or a file the person adds
            Command::Subtitles => self
                .place
                .as_ref()
                .is_some_and(|p| files::is_video_name(&p.name)),
            Command::Fullscreen => self.seen.has_picture,
            Command::Save => self.place.is_some() && !self.listing.list.names.is_empty(),
            Command::SaveName | Command::SaveCancel => self.listing.naming.is_some(),
        }
    }

    /// Carries a command out.
    pub fn command(&mut self, command: Command) -> Result<(), UiError> {
        if !self.enabled(command) {
            return Ok(());
        }
        if self.extra(command)? {
            return Ok(());
        }
        let step = match command {
            Command::Prev => Some(-1),
            Command::Next => Some(1),
            _ => None,
        };
        if let Some(place) = step.and_then(|s| self.step(s)) {
            self.open(place);
            return self.rebuild();
        }
        if let Some(player) = &self.player {
            let (now, _) = player.position();
            match command {
                Command::Back => player.seek(now.saturating_sub(JUMP)),
                Command::Forward => player.seek(now + JUMP),
                _ => player.toggle(),
            }
        }
        self.poll().map(|_| ())
    }

    /// Handles the actions of one input event.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for action in actions {
            if self.more_action(&action)? {
                continue;
            }
            match action.kind {
                ActionKind::Activated => {
                    let hit = self.nodes.buttons.iter().find(|(n, _)| *n == action.node);
                    if let Some((_, command)) = hit.copied() {
                        self.command(command)?;
                    }
                }
                ActionKind::ValueChanged(seconds) if Some(action.node) == self.nodes.slider => {
                    if let Some(player) = &self.player {
                        player.seek(Duration::from_secs_f32(seconds.max(0.0)));
                    }
                    self.seen.second = None;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// A key the widgets did not use.
    pub fn key(&mut self, event: Event) -> Result<(), UiError> {
        let Event::Key { key, modifiers } = event else {
            return Ok(());
        };
        if modifiers.ctrl || modifiers.alt {
            return Ok(());
        }
        // the arrow towards the end of the line is "forward": right in English, left in Arabic
        let rtl = self.ui.env().direction == ultar_ui::Direction::Rtl;
        let command = match key {
            Key::Char(' ' | 'k' | 'K') => Command::Toggle,
            Key::Char('m' | 'M') => Command::Mute,
            Key::Char('f' | 'F') => Command::Fullscreen,
            Key::Escape if self.sound.fullscreen => Command::Fullscreen,
            Key::ArrowRight if rtl => Command::Back, // physical
            Key::ArrowLeft if rtl => Command::Forward, // physical
            Key::ArrowRight => Command::Forward,     // physical
            Key::ArrowLeft => Command::Back,         // physical
            Key::PageDown => Command::Next,
            Key::PageUp => Command::Prev,
            _ => return Ok(()),
        };
        self.command(command)
    }

    /// The file a sound file that ended is followed by (the next of the play list, or the
    /// same one with "repeat this file"; a video follows only "repeat this file").
    fn follows(&mut self) -> Option<Place> {
        let place = self.place.clone()?;
        let sound = !files::is_video_name(&place.name);
        let repeat_one = self.listing.list.repeat == crate::playlist::Repeat::One;
        if !sound && !repeat_one {
            return None;
        }
        let now = self.listing.entry(&place)?;
        let name = self.listing.list.after(&now, true)?;
        Some(self.listing.place(&place, &name))
    }

    /// Takes what the player did since the last call; `true`: the window has to be painted.
    pub fn poll(&mut self) -> Result<bool, UiError> {
        if self.take_picked()? || self.take_inside()? {
            return Ok(true);
        }
        let Some(player) = &self.player else {
            return Ok(false);
        };
        let status = player.status();
        let (serial, picture) = player.picture();
        if Some(&status) != self.seen.status.as_ref() || picture.is_some() != self.seen.has_picture
        {
            let ended = status == Status::Ended && self.seen.status.is_some();
            if ended {
                if let Some(next) = self.follows() {
                    if Some(&next) == self.place.as_ref() {
                        // "repeat this file": from the start, without opening it again
                        if let Some(p) = &self.player {
                            p.seek(Duration::ZERO);
                        }
                        self.seen.status = Some(Status::Playing);
                        return Ok(true);
                    }
                    self.open(next);
                    self.rebuild()?;
                    return Ok(true);
                }
            }
            self.seen.status = Some(status);
            self.seen.has_picture = picture.is_some();
            self.seen.serial = serial;
            self.rebuild()?;
            return Ok(true);
        }
        let mut changed = false;
        if serial != self.seen.serial {
            self.seen.serial = serial;
            self.redraw()?;
            changed = true;
        }
        let spoken = self.speak()?;
        Ok(self.tick()? || changed || spoken)
    }

    /// Takes the text tracks found inside a Matroska file; without a subtitle file beside it
    /// (and none added meanwhile) the first one is shown.
    fn take_inside(&mut self) -> Result<bool, UiError> {
        let Some(search) = &self.inside else {
            return Ok(false);
        };
        let found = match search.take() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(false),
            found => found.unwrap_or_default(),
        };
        self.inside = None;
        if found.is_empty() {
            return Ok(false);
        }
        let first = self.tracks.is_empty();
        self.tracks.extend(found);
        let track = if first { Some(0) } else { self.track };
        self.choose_track(track)?;
        Ok(true)
    }

    /// The subtitle line for the time played, as text (`None`: none is shown now).
    pub fn subtitle(&self) -> Option<&str> {
        let (now, _) = self.time()?;
        crate::subtitles::at(&self.cues, now).map(|c| c.text.as_str())
    }

    /// Puts the subtitle line of this moment below the picture when it changed.
    fn speak(&mut self) -> Result<bool, UiError> {
        let Some(node) = self.nodes.subtitle else {
            return Ok(false);
        };
        let now = self.time().map_or(Duration::ZERO, |t| t.0);
        let cue = crate::subtitles::at(&self.cues, now);
        let start = cue.map(|c| c.from);
        if start == self.seen.cue {
            return Ok(false);
        }
        self.seen.cue = start;
        let text = cue.map_or("", |c| c.text.as_str()).to_owned();
        self.ui.set_label(node, Label::data(&text))?;
        Ok(true)
    }

    /// Whether pictures are coming (the window then asks more often).
    pub fn moving(&self) -> bool {
        self.seen.has_picture && self.seen.status == Some(Status::Playing)
    }

    /// The time behind the slider, as text.
    pub(crate) fn time_text(&self) -> Option<String> {
        let (now, length) = self.time()?;
        Some(match length {
            Some(length) => format!("{} / {}", clock_text(now.min(length)), clock_text(length)),
            None => clock_text(now),
        })
    }

    /// Moves the time and the slider on when another second has begun.
    fn tick(&mut self) -> Result<bool, UiError> {
        let Some((now, _)) = self.time() else {
            return Ok(false);
        };
        if self.seen.second == Some(now.as_secs()) {
            return Ok(false);
        }
        self.seen.second = Some(now.as_secs());
        if let (Some(node), Some(text)) = (self.nodes.time, self.time_text()) {
            self.ui.set_label(node, Label::data(&text))?;
        }
        if let Some(node) = self.nodes.slider {
            self.ui.set_value(node, now.as_secs_f32())?;
        }
        Ok(true)
    }

    /// The picture area's size in pixels.
    fn area(&mut self) -> Option<(u32, u32)> {
        self.ui.layout();
        let r = self.ui.rect(self.nodes.picture?)?;
        let s = self.ui.env().scale;
        let (w, h) = ((r.w * s).round(), (r.h * s).round());
        (w >= 1.0 && h >= 1.0).then_some((w as u32, h as u32))
    }

    /// What stands where the pictures of a video would: nothing open, a reason, or the name.
    fn middle(&self) -> Option<EmptyState> {
        let state = |title: Label| EmptyState::new(IconId::Media, title);
        let failed = |message: Label| state(Label::key("media.error.title")).message(message);
        if let Some(e) = self.failed {
            return Some(failed(Label::key(match e {
                OpenError::Denied => "media.error.denied",
                OpenError::Missing => "media.error.missing",
            })));
        }
        let name = self.place.as_ref().map_or("", |p| p.name.as_str());
        match self.status() {
            None => Some(
                state(Label::key("media.empty.title")).message(Label::key("media.empty.message")),
            ),
            Some(Status::Loading(_)) => Some(state(Label::key("media.loading"))),
            Some(Status::Unsupported(format) | Status::FetchFailed(format)) => Some(failed(
                Label::key_with("media.error.unsupported", &[("format", &format)]),
            )),
            Some(_) if self.seen.has_picture => None,
            Some(_) if files::is_video_name(name) => {
                Some(state(Label::data(name)).message(Label::key("media.error.video")))
            }
            Some(_) => Some(state(Label::data(name))),
        }
    }

    /// Builds the tree (also after a size change, and when the player's state changed).
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        self.nodes = Nodes::default();
        (self.seen.second, self.seen.cue) = (None, None);
        self.ui.clear();
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        self.title_bar()?;
        let root = self.ui.root();
        match self.middle() {
            Some(state) => {
                self.ui.add_sized(root, state, Sizing::grow(1))?;
            }
            None => {
                let area = PixelArea::new(Label::key("media.video"));
                self.nodes.picture = Some(self.ui.add_sized(root, area, Sizing::grow(1))?);
            }
        }
        if self.player.is_some() {
            self.subtitle_bar()?;
            self.seek_bar()?;
            self.command_bar()?;
            self.list_pane()?;
            self.name_dialog()?;
        }
        self.redraw()
    }

    /// Paints the newest picture of the video into its area.
    pub fn redraw(&mut self) -> Result<(), UiError> {
        let (Some(node), Some(area)) = (self.nodes.picture, self.area()) else {
            return Ok(());
        };
        let Some(picture) = self.player.as_ref().and_then(|p| p.picture().1) else {
            return Ok(());
        };
        let ground = self.ui.env().palette().get(ColorRole::Ground);
        let data = frame::render(&picture, area, [ground.r, ground.g, ground.b]);
        let canvas = Canvas::from_bgrx(area.0, area.1, data).map_err(|_| UiError::InvalidSize)?;
        self.ui.set_picture(node, canvas)
    }
}
