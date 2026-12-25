//! The player's window: the file Files handed over, the other music and videos of its folder,
//! play and pause, moving in the file. The playing itself runs on the threads of
//! `ultar-playback`; the window asks it where it stands ([`MediaApp::poll`]).

pub use crate::app_state::Played;
use crate::app_state::{Asking, Listing, Sound, Subs};
use crate::continued::Going;
use crate::files;
use crate::frame;
use crate::overlay;
use std::path::PathBuf;
use std::time::Duration;
use ultar_place::{place_of, OpenError, Place};
use ultar_playback::player::{Player, Status};
use ultar_ui::canvas::Canvas;
use ultar_ui::event::{Action, ActionKind, Event, Key};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, Rebuild, Ui, UiError};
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
    /// Asks for a file to play in the system's picker (`media.open`).
    Open,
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
    /// The part of the window beside the play list, and the play list itself.
    pub(crate) column: Option<NodeId>,
    pub(crate) pane: Option<NodeId>,
    /// The entries of the play list scroll in it.
    pub(crate) scroll: Option<NodeId>,
    /// The field for the name of a list to save.
    pub(crate) name_field: Option<NodeId>,
    pub(crate) picture: Option<NodeId>,
    pub(crate) slider: Option<NodeId>,
    pub(crate) time: Option<NodeId>,
    pub(crate) subtitle: Option<NodeId>,
}

/// What the window last showed of the player (a difference is a reason to paint).
#[derive(Default)]
pub(crate) struct Seen {
    status: Option<Status>,
    serial: u64,
    has_picture: bool,
    second: Option<u64>,
    /// The file that ended last, until it is taken.
    pub(crate) played: Option<Played>,
    /// Start of the subtitle line shown (`None`: none).
    pub(crate) cue: Option<Duration>,
    /// The window shows another state than the player's.
    late: Rebuild,
}

impl Seen {
    /// Nothing of a new file is shown yet; what the one before did is still to be said.
    pub(crate) fn after(played: Option<Played>) -> Seen {
        Seen {
            played,
            ..Seen::default()
        }
    }
}

/// The media player's window.
pub struct MediaApp {
    /// The widget tree (the binary swaps it into its window).
    pub ui: Ui,
    pub(crate) areas: PathBuf,
    pub(crate) place: Option<Place>,
    pub(crate) siblings: Vec<String>,
    pub(crate) player: Option<Player>,
    pub(crate) failed: Option<OpenError>,
    /// The subtitles of the video.
    pub(crate) subs: Subs,
    /// The play list and the saved lists of the folder.
    pub(crate) listing: Listing,
    /// The volume of the app and full screen.
    pub(crate) sound: Sound,
    pub(crate) nodes: Nodes,
    pub(crate) seen: Seen,
    /// The sound server's socket ([`SOUND_SOCKET`]; tests: another one).
    pub pcm: String,
    /// Asks the person for a subtitle file (`launcher.pick`).
    pub(crate) asking: Asking,
    /// Where it goes on, here and on another device.
    pub(crate) going: Going,
}

/// The player's own socket at the sound server: it lets in only the user id this app was given at
/// installation (`ultar-audiod --streams app.media:launcher`). At the browser's socket the
/// player was refused and every file played without sound (found 24.12.2026).
pub const SOUND_SOCKET: &str = "/run/ultar/audio/app.media.sock";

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
        MediaApp::with(ui, areas, uri, SOUND_SOCKET)
    }

    /// As [`MediaApp::new`], with another sound socket (tests).
    pub fn with(ui: Ui, areas: PathBuf, uri: Option<&str>, pcm: &str) -> Result<MediaApp, UiError> {
        let mut app = MediaApp {
            ui,
            areas,
            place: None,
            siblings: Vec::new(),
            player: None,
            failed: None,
            subs: Subs::default(),
            listing: Listing::default(),
            sound: Sound {
                volume: 1.0,
                muted: false,
                fullscreen: false,
            },
            nodes: Nodes::default(),
            seen: Seen::default(),
            pcm: pcm.to_owned(),
            asking: Asking::default(),
            going: Going::default(),
        };
        match uri.map(place_of) {
            Some(Some(place)) => {
                app.open(place);
                app.starts_at(uri.unwrap_or_default());
            }
            // a URI that names no file below the areas
            Some(None) => app.failed = Some(OpenError::Missing),
            None => {}
        }
        app.rebuild()?;
        Ok(app)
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
            // (a file whose folder is not known has no place for a list beside it)
            Command::Save => {
                let folder = self.place.as_ref().is_some_and(|p| !p.folder.is_empty());
                folder && !self.listing.list.names.is_empty()
            }
            Command::SaveName | Command::SaveCancel => self.listing.naming.is_some(),
            Command::Open => self.can_ask(),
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
        if modifiers.ctrl && !modifiers.alt && matches!(key, Key::Char('o' | 'O')) {
            return self.command(Command::Open);
        }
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

    /// Builds the window anew once it is out of date and nothing is held.
    fn show_news(&mut self) -> Result<bool, UiError> {
        let now = self.seen.late.take(&self.ui);
        if now {
            self.rebuild()?;
        }
        Ok(now)
    }

    /// Takes what the player did since the last call; `true`: the window has to be painted. What
    /// builds it anew waits for the person's hand; the sound, the pictures and, behind an open
    /// list, the next file do not.
    pub fn poll(&mut self) -> Result<bool, UiError> {
        let free = !self.ui.is_busy();
        if free && (self.take_picked()? || self.take_inside()? || self.take_place()?) {
            return Ok(true);
        }
        if self.show_news()? {
            return Ok(true);
        }
        self.go_on();
        let Some(player) = &self.player else {
            return Ok(false);
        };
        let status = player.status();
        let (serial, picture) = player.picture();
        let other = Some(&status) != self.seen.status.as_ref()
            || picture.is_some() != self.seen.has_picture;
        if other && !self.ui.is_held() {
            let ended = status == Status::Ended && self.seen.status.is_some();
            if ended {
                self.seen.played = Some(Played {
                    time: player.position().0,
                    pictures: serial,
                    heard: player.heard(),
                });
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
                    self.seen.late.want();
                    return self.show_news();
                }
            }
            self.seen.status = Some(status);
            self.seen.has_picture = picture.is_some();
            self.seen.serial = serial;
            self.seen.late.want();
            return self.show_news();
        }
        let mut changed = false;
        if serial != self.seen.serial {
            self.seen.serial = serial;
            self.redraw()?;
            changed = true;
        }
        let said = self.speak()? | self.paint_line()?;
        Ok(self.tick()? || changed || said)
    }

    /// What the file that ended last did (once).
    pub fn take_played(&mut self) -> Option<Played> {
        self.seen.played.take()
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
            None => {
                let message = if self.can_ask() {
                    "media.empty.choose"
                } else {
                    "media.empty.message"
                };
                Some(state(Label::key("media.empty.title")).message(Label::key(message)))
            }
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
        let scrolled = self.scrolled();
        self.keep_name();
        self.nodes = Nodes::default();
        (self.seen.second, self.seen.cue) = (None, None);
        self.ui.clear();
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        self.title_bar()?;
        self.beside()?;
        let root = self.column();
        match self.middle() {
            Some(state) => {
                // icon, words and button stay together in the middle of the room left
                let middle = Flex::column()
                    .main(MainAlign::Center)
                    .cross(CrossAlign::Stretch);
                let middle = self.ui.add_sized(root, middle, Sizing::grow(1))?;
                let state = self.ui.add(middle, state)?;
                self.open_button(state)?;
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
            self.tool_bar()?;
            self.list_pane(scrolled)?;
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
        let mut data = frame::render(&picture, area, [ground.r, ground.g, ground.b]);
        if let Some(painting) = &mut self.subs.painting {
            for line in painting.over((picture.shape, area, self.ui.env().scale)) {
                overlay::lay(&mut data, area, line);
            }
        }
        let canvas = Canvas::from_bgrx(area.0, area.1, data).map_err(|_| UiError::InvalidSize)?;
        self.ui.set_picture(node, canvas)
    }
}
