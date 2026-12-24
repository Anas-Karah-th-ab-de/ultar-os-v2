//! The window: a bar with the picture's name, its place among the pictures of its folder
//! and the commands; the picture; on a phone the zoom commands in a second bar below it.
//! The picture is read and decoded on its own thread; the window stays usable meanwhile.

use crate::decode::{self, Film, Picture};
use crate::place::{self, Place, ReadError};
use crate::text::Reader;
use crate::view::{self, View, Zoom};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_ui::canvas::Canvas;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::tokens::ColorRole;
use ultar_ui::touch::Touches;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{EmptyState, Label, PixelArea};
use ultar_ui::Point;

/// What the window shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// Nothing was opened.
    Nothing,
    /// The picture is being read.
    Loading,
    /// The picture.
    Picture(Arc<Picture>),
    /// Why it cannot be shown.
    Failed(ReadError),
}

/// A command of the bars and keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    /// The picture before this one in the folder.
    Prev,
    /// The picture after this one.
    Next,
    /// Smaller.
    ZoomOut,
    /// Larger.
    ZoomIn,
    /// As large as the window allows.
    Fit,
    /// One window pixel per picture pixel.
    Actual,
    /// A quarter turn clockwise.
    Turn,
    /// Read the text in the picture.
    Text,
    /// The menu of the commands that have no button.
    More,
    /// Print the picture (in the menu).
    Print,
}

impl Command {
    /// Every command, in the order of the bar.
    pub const ALL: [Command; 9] = [
        Command::Prev,
        Command::Next,
        Command::ZoomOut,
        Command::ZoomIn,
        Command::Fit,
        Command::Actual,
        Command::Turn,
        Command::Text,
        Command::More,
    ];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Command::Prev => "images.prev",
            Command::Next => "images.next",
            Command::ZoomOut => "images.zoom_out",
            Command::ZoomIn => "images.zoom_in",
            Command::Fit => "images.fit",
            Command::Actual => "images.actual",
            Command::Turn => "images.turn",
            Command::Text => "images.text",
            Command::More => "images.more",
            Command::Print => "print.open",
        }
    }
}

type Loaded = (u64, Result<Read, ReadError>);

/// A picture file read: its (first) picture, and the animation if it is one.
pub struct Read {
    /// The picture.
    pub picture: Picture,
    /// Its animation.
    pub film: Option<Film>,
}

/// The animation that plays.
struct Playing {
    film: Film,
    /// The picture shown, and until when.
    at: usize,
    until: Instant,
    /// Rounds still to play (`None`: no end).
    remaining: Option<u32>,
}

/// What the pointer and the fingers do on the picture.
#[derive(Default)]
pub(crate) struct Hands {
    /// Where a drag was last.
    pub drag: Option<Point>,
    /// The fingers on the picture.
    pub touches: Touches,
    /// The zoom when the pinch began and the picture's point between the fingers.
    pub pinch: Option<(f32, (f32, f32))>,
}

/// The open picture's file and the pictures beside it.
struct Folder {
    /// The granted areas.
    areas: PathBuf,
    place: Option<Place>,
    siblings: Vec<String>,
}

/// A window narrower than this cannot hold every command in one bar: it gets the phone's
/// two bars below the picture.
pub const WIDE_BAR: f32 = 820.0;

/// The picture viewer's window.
pub struct ImagesApp {
    /// The widget tree (the binary swaps it into its window).
    pub ui: Ui,
    folder: Folder,
    pub(crate) shown: Shown,
    pub(crate) view: View,
    pub(crate) buttons: Vec<(NodeId, Command)>,
    pub(crate) picture: Option<NodeId>,
    pub(crate) hands: Hands,
    playing: Option<Playing>,
    load: Option<Receiver<Loaded>>,
    pub(crate) serial: u64,
    /// The picture area's size in pixels at the last painting (the zoom shown in the bar).
    pub(crate) area_seen: Option<(u32, u32)>,
    /// The text of the picture (`app_text`).
    pub(crate) text: crate::app_text::TextPart,
    /// The print dialog (`app_print`).
    pub(crate) print: ultar_printing::Printing,
    /// Read and decode on the calling thread (tests).
    pub inline_work: bool,
}

/// Reads and decodes the picture at `place` (every name opened from its folder, no link
/// followed).
pub fn read(areas: &std::path::Path, place: &Place) -> Result<Read, ReadError> {
    let folder = place::open_folder(areas, &place.folder)?;
    let file = place::open_file(&folder, &place.name)?;
    let bytes = decode::read_file(file)?;
    let picture = decode::decode(&bytes)?;
    let film = decode::film(&bytes);
    Ok(Read { picture, film })
}

impl ImagesApp {
    /// A window on the picture `uri` names (`files://…`), or an empty one.
    pub fn new(ui: Ui, areas: PathBuf, uri: Option<&str>) -> Result<ImagesApp, UiError> {
        ImagesApp::with(ui, areas, uri, false)
    }

    /// Lets the window read the text of its picture with `reader` (the bus call).
    pub fn set_reader(&mut self, reader: Arc<Reader>) -> Result<(), UiError> {
        self.text.reader = Some(reader);
        self.rebuild()
    }

    /// As [`ImagesApp::new`]; `inline_work` reads on the calling thread (tests).
    pub fn with(
        ui: Ui,
        areas: PathBuf,
        uri: Option<&str>,
        inline_work: bool,
    ) -> Result<ImagesApp, UiError> {
        let mut app = ImagesApp {
            ui,
            folder: Folder {
                areas,
                place: None,
                siblings: Vec::new(),
            },
            shown: Shown::Nothing,
            view: View::default(),
            buttons: Vec::new(),
            picture: None,
            hands: Hands::default(),
            playing: None,
            load: None,
            serial: 0,
            area_seen: None,
            text: crate::app_text::TextPart::default(),
            print: ultar_printing::Printing::default(),
            inline_work,
        };
        match uri.map(place::place_of) {
            Some(Some(place)) => app.open(place),
            // a URI that names no file below the areas
            Some(None) => app.shown = Shown::Failed(ReadError::Missing),
            None => {}
        }
        app.rebuild()?;
        Ok(app)
    }

    /// What the window shows.
    pub fn shown(&self) -> &Shown {
        &self.shown
    }

    /// The view of the picture.
    pub fn view(&self) -> View {
        self.view
    }

    /// The open picture's name and its place among the folder's pictures (1-based, count).
    pub fn position(&self) -> Option<(&str, usize, usize)> {
        let place = self.folder.place.as_ref()?;
        let index = self.folder.siblings.iter().position(|n| *n == place.name)?;
        let count = self.folder.siblings.len();
        Some((place.name.as_str(), index + 1, count))
    }

    /// The node of the picture area (while a picture is shown).
    pub fn picture_node(&self) -> Option<NodeId> {
        self.picture
    }

    /// The node of a command's button.
    pub fn button(&self, command: Command) -> Option<NodeId> {
        self.buttons
            .iter()
            .find(|(_, c)| *c == command)
            .map(|(n, _)| *n)
    }

    /// Opens the picture at `place` and lists its folder's pictures.
    fn open(&mut self, place: Place) {
        self.folder.siblings = place::open_folder(&self.folder.areas, &place.folder)
            .map(|folder| place::pictures_in(&folder))
            .unwrap_or_default();
        // a picture with an ending the viewer does not list is still the one that was asked for
        if !self.folder.siblings.contains(&place.name) {
            self.folder.siblings.push(place.name.clone());
            self.folder
                .siblings
                .sort_by_cached_key(|n| (n.to_lowercase(), n.clone()));
        }
        self.start(place);
    }

    /// Starts reading the picture at `place`.
    fn start(&mut self, place: Place) {
        self.text.reset();
        self.serial += 1;
        self.shown = Shown::Loading;
        self.playing = None;
        self.hands.drag = None;
        if self.inline_work {
            let result = read(&self.folder.areas, &place);
            self.folder.place = Some(place);
            self.take((self.serial, result));
            return;
        }
        let (tx, rx) = channel();
        let (areas, serial, at) = (self.folder.areas.clone(), self.serial, place.clone());
        std::thread::spawn(move || {
            let _ = tx.send((serial, read(&areas, &at)));
        });
        self.folder.place = Some(place);
        self.load = Some(rx);
    }

    fn take(&mut self, (serial, result): Loaded) {
        if serial != self.serial {
            return;
        }
        self.shown = match result {
            Ok(Read { picture, film }) => {
                self.view = View::of((picture.width, picture.height));
                let start = |film: Film| Playing {
                    at: 0,
                    until: Instant::now() + film.frames[0].1,
                    remaining: film.times,
                    film,
                };
                let first = film.as_ref().map(|f| f.frames[0].0.clone());
                // "less motion": an animation stands still
                self.playing = film.filter(|_| !self.ui.reduce_motion()).map(start);
                Shown::Picture(first.unwrap_or_else(|| Arc::new(picture)))
            }
            Err(e) => Shown::Failed(e),
        };
    }

    /// Takes a picture that was read meanwhile; `true` when the window changed.
    pub fn poll(&mut self) -> Result<bool, UiError> {
        if self.poll_text() {
            self.rebuild()?;
            return Ok(true);
        }
        if self.poll_print()? {
            return Ok(true);
        }
        if self.play(Instant::now()) {
            self.redraw()?;
            return Ok(true);
        }
        let Some(rx) = self.load.take() else {
            return Ok(false);
        };
        match rx.try_recv() {
            Ok(loaded) => {
                self.take(loaded);
                self.rebuild()?;
                Ok(true)
            }
            Err(TryRecvError::Empty) => {
                self.load = Some(rx);
                Ok(false)
            }
            Err(TryRecvError::Disconnected) => {
                self.shown = Shown::Failed(ReadError::Damaged);
                self.rebuild()?;
                Ok(true)
            }
        }
    }

    /// Moves an animation on to the picture of the moment `now`; `true` when another one is
    /// shown. While the text of the picture is read or marked it stands still.
    pub fn play(&mut self, now: Instant) -> bool {
        if self.text.busy() {
            return false;
        }
        let Some(p) = &mut self.playing else {
            return false;
        };
        let before = p.at;
        while now >= p.until {
            if p.at + 1 == p.film.frames.len() {
                if let Some(remaining) = &mut p.remaining {
                    *remaining = remaining.saturating_sub(1);
                    if *remaining == 0 {
                        // the last picture stays
                        break;
                    }
                }
                p.at = 0;
            } else {
                p.at += 1;
            }
            let shown_for = p.film.frames[p.at].1;
            // after a pause (window hidden, a slow machine) it goes on, it does not race
            p.until = (p.until + shown_for).max(now);
            if p.until == now {
                p.until += shown_for;
                break;
            }
        }
        if p.at != before {
            self.shown = Shown::Picture(p.film.frames[p.at].0.clone());
        }
        p.at != before
    }

    /// How long the window may wait before it asks again: until the next picture of an
    /// animation, at most `most`.
    pub fn wait(&self, most: Duration) -> Duration {
        let next = self.playing.as_ref().filter(|p| p.remaining != Some(0));
        next.map_or(most, |p| {
            let rest = p.until.saturating_duration_since(Instant::now());
            rest.clamp(Duration::from_millis(5), most)
        })
    }

    pub(crate) fn size(&self) -> Option<(u32, u32)> {
        match &self.shown {
            Shown::Picture(p) => Some((p.width, p.height)),
            _ => None,
        }
    }

    /// Whether `command` can do something now.
    pub fn enabled(&self, command: Command) -> bool {
        let at = self.position().map(|(_, index, count)| (index, count));
        match command {
            Command::Prev => at.is_some_and(|(index, _)| index > 1),
            Command::Next => at.is_some_and(|(index, count)| index < count),
            Command::Text => self.size().is_some() && self.text.can_read(),
            Command::Print => self.size().is_some() && self.print.offered(),
            Command::More => !self.more().is_empty(),
            _ => self.size().is_some(),
        }
    }

    /// Runs a command.
    pub fn command(&mut self, command: Command) -> Result<(), UiError> {
        if !self.enabled(command) {
            return Ok(());
        }
        let step = match command {
            Command::Prev => Some(-1isize),
            Command::Next => Some(1),
            _ => None,
        };
        if let (Some(step), Some(place), Some((_, index, _))) =
            (step, self.folder.place.clone(), self.position())
        {
            let next = (index as isize - 1 + step) as usize;
            if let Some(name) = self.folder.siblings.get(next).cloned() {
                self.start(Place { name, ..place });
            }
            return self.rebuild();
        }
        match command {
            Command::Text => {
                self.read_text();
                return self.rebuild();
            }
            Command::More => return self.open_more(),
            Command::Print => return self.open_print(),
            _ => {}
        }
        let (Some(size), Some(area)) = (self.size(), self.area()) else {
            return Ok(());
        };
        match command {
            Command::ZoomIn => self.view.zoom_in(size, area),
            Command::ZoomOut => self.view.zoom_out(size, area),
            Command::Fit => self.view.zoom = Zoom::Fit,
            Command::Actual => self.view.zoom = Zoom::Factor(1.0),
            Command::Turn => self.view.turn(size),
            _ => {}
        }
        self.view.settle(size, area);
        self.rebuild()
    }

    /// Handles the actions of one input event.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for action in actions {
            if self.print_action(&action)? || self.more_action(&action)? {
                continue;
            }
            if action.kind != ActionKind::Activated {
                continue;
            }
            if self.text_action(action.node)? {
                continue;
            }
            let hit = self.buttons.iter().find(|(n, _)| *n == action.node);
            if let Some((_, command)) = hit.copied() {
                self.command(command)?;
            }
        }
        Ok(())
    }

    /// The picture area in the window: x, y, width, height (logical points).
    pub(crate) fn rect(&mut self) -> Option<(f32, f32, f32, f32)> {
        self.ui.layout();
        let r = self.ui.rect(self.picture?)?;
        Some((r.x, r.y, r.w, r.h))
    }

    /// The picture area's size in pixels.
    pub(crate) fn area(&mut self) -> Option<(u32, u32)> {
        let (_, _, w, h) = self.rect()?;
        let s = self.ui.env().scale;
        let (w, h) = ((w * s).round(), (h * s).round());
        (w >= 1.0 && h >= 1.0).then_some((w as u32, h as u32))
    }

    /// Builds the tree (also after a size change). The bar names the zoom, which depends on
    /// the picture area's size: when that size turns out different from the last painting,
    /// the tree is built once more with it.
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        let before = self.area_seen;
        self.build()?;
        if self.area_seen != before && self.size().is_some() {
            self.build()?;
        }
        Ok(())
    }

    fn build(&mut self) -> Result<(), UiError> {
        self.buttons.clear();
        self.picture = None;
        self.ui.clear();
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        let compact = self.ui.size().w < WIDE_BAR;
        if compact {
            self.phone_top()?;
        } else {
            self.wide_bar()?;
        }
        self.text_bar()?;
        let root = self.ui.root();
        let message = |title: &str, text: &str| {
            EmptyState::new(IconId::KindImage, Label::key(title)).message(Label::key(text))
        };
        match &self.shown {
            Shown::Picture(_) => {
                let area = PixelArea::new(Label::key("images.picture"));
                self.picture = Some(self.ui.add_sized(root, area, Sizing::grow(1))?);
            }
            Shown::Nothing => {
                let empty = message("images.empty.title", "images.empty.message");
                self.ui.add_sized(root, empty, Sizing::grow(1))?;
            }
            Shown::Loading => {
                let empty = EmptyState::new(IconId::KindImage, Label::key("images.loading"));
                self.ui.add_sized(root, empty, Sizing::grow(1))?;
            }
            Shown::Failed(e) => {
                let empty = message("images.error.title", e.key());
                self.ui.add_sized(root, empty, Sizing::grow(1))?;
            }
        }
        if compact {
            self.phone_bars()?;
        }
        self.print.rebuilt(&mut self.ui)?;
        self.redraw()
    }

    /// Paints the picture into its area as the view says.
    pub fn redraw(&mut self) -> Result<(), UiError> {
        let (Some(node), Some(area)) = (self.picture, self.area()) else {
            return Ok(());
        };
        let Shown::Picture(picture) = &self.shown else {
            return Ok(());
        };
        let picture = picture.clone();
        self.area_seen = Some(area);
        self.view.settle((picture.width, picture.height), area);
        let ground = self.ui.env().palette().get(ColorRole::Ground);
        let mut data = view::render(&picture, area, &self.view, [ground.r, ground.g, ground.b]);
        self.outline_text(&mut data, (picture.width, picture.height), area);
        let canvas = Canvas::from_bgrx(area.0, area.1, data).map_err(|_| UiError::InvalidSize)?;
        self.ui.set_picture(node, canvas)
    }
}
