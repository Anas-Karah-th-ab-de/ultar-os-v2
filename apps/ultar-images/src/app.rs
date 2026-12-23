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
use ultar_ui::event::{Action, ActionKind, Event, Key, PointerButton};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::tokens::ColorRole;
use ultar_ui::touch::{Gesture, Touches};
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
}

impl Command {
    /// Every command, in the order of the bar.
    pub const ALL: [Command; 8] = [
        Command::Prev,
        Command::Next,
        Command::ZoomOut,
        Command::ZoomIn,
        Command::Fit,
        Command::Actual,
        Command::Turn,
        Command::Text,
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
    /// Rounds that are left (`None`: no end).
    left: Option<u32>,
}

/// A window narrower than this cannot hold every command in one bar: it gets the phone's
/// two bars below the picture.
pub const WIDE_BAR: f32 = 820.0;

/// The picture viewer's window.
pub struct ImagesApp {
    /// The widget tree (the binary swaps it into its window).
    pub ui: Ui,
    pub(crate) areas: PathBuf,
    place: Option<Place>,
    siblings: Vec<String>,
    pub(crate) shown: Shown,
    pub(crate) view: View,
    pub(crate) buttons: Vec<(NodeId, Command)>,
    pub(crate) picture: Option<NodeId>,
    pub(crate) drag: Option<Point>,
    playing: Option<Playing>,
    /// The fingers on the picture, and the zoom when the second one came down.
    touches: Touches,
    /// The zoom when the pinch began and the picture's point between the fingers.
    pinch: Option<(f32, (f32, f32))>,
    load: Option<Receiver<Loaded>>,
    pub(crate) serial: u64,
    /// The picture area's size in pixels at the last painting (the zoom shown in the bar).
    pub(crate) area_seen: Option<(u32, u32)>,
    /// The text of the picture (`app_text`).
    pub(crate) text: crate::app_text::TextPart,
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
            areas,
            place: None,
            siblings: Vec::new(),
            shown: Shown::Nothing,
            view: View::default(),
            buttons: Vec::new(),
            picture: None,
            drag: None,
            playing: None,
            touches: Touches::default(),
            pinch: None,
            load: None,
            serial: 0,
            area_seen: None,
            text: crate::app_text::TextPart::default(),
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
        let place = self.place.as_ref()?;
        let index = self.siblings.iter().position(|n| *n == place.name)?;
        Some((place.name.as_str(), index + 1, self.siblings.len()))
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
        self.siblings = place::open_folder(&self.areas, &place.folder)
            .map(|folder| place::pictures_in(&folder))
            .unwrap_or_default();
        // a picture with an ending the viewer does not list is still the one that was asked for
        if !self.siblings.contains(&place.name) {
            self.siblings.push(place.name.clone());
            self.siblings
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
        self.drag = None;
        if self.inline_work {
            let result = read(&self.areas, &place);
            self.place = Some(place);
            self.take((self.serial, result));
            return;
        }
        let (tx, rx) = channel();
        let (areas, serial, at) = (self.areas.clone(), self.serial, place.clone());
        std::thread::spawn(move || {
            let _ = tx.send((serial, read(&areas, &at)));
        });
        self.place = Some(place);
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
                    left: film.times,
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
                if let Some(left) = &mut p.left {
                    *left = left.saturating_sub(1);
                    if *left == 0 {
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
        let next = self.playing.as_ref().filter(|p| p.left != Some(0));
        next.map_or(most, |p| {
            let left = p.until.saturating_duration_since(Instant::now());
            left.clamp(Duration::from_millis(5), most)
        })
    }

    /// A touch on the picture: one finger moves it, two zoom it around the point between them.
    pub fn touch(&mut self, event: Event) -> Result<(), UiError> {
        if let Event::TouchDown { pos, .. } = event {
            let r = self.rect();
            let inside = r.is_some_and(|r| {
                pos.x >= r.0 && pos.y >= r.1 && pos.x < r.0 + r.2 && pos.y < r.1 + r.3
            });
            if !inside {
                return Ok(());
            }
            self.text.pressed = Some(pos);
        }
        let single = self.pinch.is_none();
        let Some(gesture) = self.touches.handle(&event) else {
            return match event {
                // a tap on a line of text copies it, as a click does
                Event::TouchUp { pos, .. } if single => self.text_click(pos),
                _ => Ok(()),
            };
        };
        let (Some(size), Some(area), Some(rect)) = (self.size(), self.area(), self.rect()) else {
            return Ok(());
        };
        let s = self.ui.env().scale;
        match gesture {
            Gesture::Pan { dx, dy } => {
                self.view.move_by(dx * s, dy * s, size, area);
                self.redraw()
            }
            Gesture::PinchStart => {
                // the finger that moved the picture is part of the pinch now
                (self.drag, self.text.pressed) = (None, None);
                let at = self.touches.middle().unwrap_or_default();
                let at = ((at.x - rect.0) * s, (at.y - rect.1) * s);
                let point = self.view.under(size, area, at);
                self.pinch = Some((self.view.scale(size, area), point));
                Ok(())
            }
            Gesture::PinchMove { start, dist } => {
                let (Some((zoom, point)), Some(at)) = (self.pinch, self.touches.middle()) else {
                    return Ok(());
                };
                let at = ((at.x - rect.0) * s, (at.y - rect.1) * s);
                let factor = zoom * dist / start.max(1.0);
                self.view.zoom_at(factor, point, at, size, area);
                self.redraw()
            }
            Gesture::PinchEnd => {
                self.pinch = None;
                // the bar names the zoom
                self.rebuild()
            }
        }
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
            (step, self.place.clone(), self.position())
        {
            let next = (index as isize - 1 + step) as usize;
            if let Some(name) = self.siblings.get(next).cloned() {
                self.start(Place { name, ..place });
            }
            return self.rebuild();
        }
        if command == Command::Text {
            self.read_text();
            return self.rebuild();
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
            Command::Prev | Command::Next | Command::Text => {}
        }
        self.view.settle(size, area);
        self.rebuild()
    }

    /// Handles the actions of one input event.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for action in actions {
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

    /// A key the widgets did not use.
    pub fn key(&mut self, event: Event) -> Result<(), UiError> {
        let Event::Key { key, modifiers } = event else {
            return Ok(());
        };
        if modifiers.ctrl || modifiers.alt {
            return Ok(());
        }
        // the arrow towards the end of the line is "next": right in English, left in Arabic
        let rtl = self.ui.env().direction == ultar_ui::Direction::Rtl;
        let command = match key {
            Key::ArrowRight if rtl => Command::Prev,          // physical
            Key::ArrowLeft if rtl => Command::Next,           // physical
            Key::ArrowRight | Key::PageDown => Command::Next, // physical
            Key::ArrowLeft | Key::PageUp => Command::Prev,    // physical
            Key::Char('+' | '=') => Command::ZoomIn,
            Key::Char('-') => Command::ZoomOut,
            Key::Char('0') => Command::Fit,
            Key::Char('1') => Command::Actual,
            Key::Char('r' | 'R') => Command::Turn,
            Key::Char('t' | 'T') => Command::Text,
            _ => return Ok(()),
        };
        self.command(command)
    }

    /// Pointer input: dragging moves a picture larger than the window, the wheel zooms.
    pub fn pointer(&mut self, event: Event) -> Result<(), UiError> {
        let inside = |app: &mut ImagesApp, pos: Point| {
            app.rect().is_some_and(|r| {
                pos.x >= r.0 && pos.y >= r.1 && pos.x < r.0 + r.2 && pos.y < r.1 + r.3
            })
        };
        match event {
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } if inside(self, pos) => {
                self.drag = Some(pos);
                self.text.pressed = Some(pos);
            }
            Event::PointerMove { pos } => {
                let (Some(from), Some(size), Some(area)) = (self.drag, self.size(), self.area())
                else {
                    return Ok(());
                };
                let s = self.ui.env().scale;
                self.view
                    .move_by((pos.x - from.x) * s, (pos.y - from.y) * s, size, area);
                self.drag = Some(pos);
                return self.redraw();
            }
            Event::PointerUp { pos, .. } => {
                self.drag = None;
                // a press that did not move is a click: on a line of text it copies the line
                return self.text_click(pos);
            }
            Event::PointerLeave => self.drag = None,
            Event::Scroll { pos, lines } if inside(self, pos) && lines != 0.0 => {
                let command = if lines < 0.0 {
                    Command::ZoomIn
                } else {
                    Command::ZoomOut
                };
                return self.command(command);
            }
            _ => {}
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
