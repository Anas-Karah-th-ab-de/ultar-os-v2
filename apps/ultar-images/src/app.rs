//! The window: a bar with the picture's name, its place among the pictures of its folder
//! and the commands; the picture; on a phone the zoom commands in a second bar below it.
//! The picture is read and decoded on its own thread; the window stays usable meanwhile.

use crate::decode::{self, Picture};
use crate::place::{self, Place, ReadError};
use crate::view::{self, View, Zoom};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use ultar_ui::canvas::Canvas;
use ultar_ui::event::{Action, ActionKind, Event, Key, PointerButton};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, EmptyState, Label, PixelArea, Text};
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
}

impl Command {
    /// Every command, in the order of the bar.
    pub const ALL: [Command; 7] = [
        Command::Prev,
        Command::Next,
        Command::ZoomOut,
        Command::ZoomIn,
        Command::Fit,
        Command::Actual,
        Command::Turn,
    ];

    fn key(self) -> &'static str {
        match self {
            Command::Prev => "images.prev",
            Command::Next => "images.next",
            Command::ZoomOut => "images.zoom_out",
            Command::ZoomIn => "images.zoom_in",
            Command::Fit => "images.fit",
            Command::Actual => "images.actual",
            Command::Turn => "images.turn",
        }
    }
}

type Loaded = (u64, Result<Picture, ReadError>);

/// The picture viewer's window.
pub struct ImagesApp {
    /// The widget tree (the binary swaps it into its window).
    pub ui: Ui,
    areas: PathBuf,
    place: Option<Place>,
    siblings: Vec<String>,
    shown: Shown,
    view: View,
    buttons: Vec<(NodeId, Command)>,
    picture: Option<NodeId>,
    drag: Option<Point>,
    load: Option<Receiver<Loaded>>,
    serial: u64,
    /// The picture area's size in pixels at the last painting (the zoom shown in the bar).
    area_seen: Option<(u32, u32)>,
    /// Read and decode on the calling thread (tests).
    pub inline_work: bool,
}

/// Reads and decodes the picture at `place` (every name opened from its folder, no link
/// followed).
pub fn read(areas: &std::path::Path, place: &Place) -> Result<Picture, ReadError> {
    let folder = place::open_folder(areas, &place.folder)?;
    let file = place::open_file(&folder, &place.name)?;
    decode::decode(&decode::read_file(file)?)
}

impl ImagesApp {
    /// A window on the picture `uri` names (`files://…`), or an empty one.
    pub fn new(ui: Ui, areas: PathBuf, uri: Option<&str>) -> Result<ImagesApp, UiError> {
        ImagesApp::with(ui, areas, uri, false)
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
            load: None,
            serial: 0,
            area_seen: None,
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
        self.serial += 1;
        self.shown = Shown::Loading;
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
            Ok(picture) => {
                self.view = View::of((picture.width, picture.height));
                Shown::Picture(Arc::new(picture))
            }
            Err(e) => Shown::Failed(e),
        };
    }

    /// Takes a picture that was read meanwhile; `true` when the window changed.
    pub fn poll(&mut self) -> Result<bool, UiError> {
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

    fn size(&self) -> Option<(u32, u32)> {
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
        let (Some(size), Some(area)) = (self.size(), self.area()) else {
            return Ok(());
        };
        match command {
            Command::ZoomIn => self.view.zoom_in(size, area),
            Command::ZoomOut => self.view.zoom_out(size, area),
            Command::Fit => self.view.zoom = Zoom::Fit,
            Command::Actual => self.view.zoom = Zoom::Factor(1.0),
            Command::Turn => self.view.turn(size),
            Command::Prev | Command::Next => {}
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
            } if inside(self, pos) => self.drag = Some(pos),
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
            Event::PointerUp { .. } | Event::PointerLeave => self.drag = None,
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
    fn rect(&mut self) -> Option<(f32, f32, f32, f32)> {
        self.ui.layout();
        let r = self.ui.rect(self.picture?)?;
        Some((r.x, r.y, r.w, r.h))
    }

    /// The picture area's size in pixels.
    fn area(&mut self) -> Option<(u32, u32)> {
        let (_, _, w, h) = self.rect()?;
        let s = self.ui.env().scale;
        let (w, h) = ((w * s).round(), (h * s).round());
        (w >= 1.0 && h >= 1.0).then_some((w as u32, h as u32))
    }

    /// One command's button in a bar. A phone's bar (`spread`) shows the zoom steps as signs
    /// with their name as the hint, and the widest word gets twice the room.
    fn bar_button(
        &mut self,
        bar: NodeId,
        command: Command,
        spread: bool,
    ) -> Result<NodeId, UiError> {
        let label = match (spread, command) {
            (true, Command::ZoomOut) => Label::data("−"),
            (true, Command::ZoomIn) => Label::data("+"),
            (true, Command::Actual) => Label::data("1:1"),
            _ => Label::key(command.key()),
        };
        let sizing = match (spread, command) {
            (false, _) => Sizing::AUTO,
            (true, Command::Fit) => Sizing::grow(2),
            (true, _) => Sizing::grow(1),
        };
        let node = self.ui.add_sized(bar, Button::new(label), sizing)?;
        if spread {
            self.ui.set_tooltip(node, Some(Label::key(command.key())))?;
        }
        Ok(node)
    }

    /// A bar of commands. `title`: the name and the count come before the third command (a
    /// bar without commands shows only them). `spread`: the buttons share the bar's width (the
    /// phone's bars).
    fn bar(&mut self, commands: &[Command], title: bool, spread: bool) -> Result<(), UiError> {
        let flex = Flex::row()
            .padding(Padding::all(Space::S8))
            .gap(Space::S8)
            .cross(CrossAlign::Center);
        let root = self.ui.root();
        let bar = self.ui.add_sized(root, flex, Sizing::AUTO)?;
        let (mut name, mut count, mut percent) = (None, None, None);
        if let Some((n, index, total)) = self.position() {
            name = Some(n.to_owned());
            count = Some((index.to_string(), total.to_string()));
        }
        if let (Some(size), Some(area)) = (self.size(), self.area_seen) {
            percent = Some(format!(
                "{} %",
                (self.view.scale(size, area) * 100.0).round()
            ));
        }
        let title_at = commands.len().min(2);
        for i in 0..=commands.len() {
            // the name and the count sit between the stepping and the zoom commands
            if title && i == title_at {
                if let Some(name) = &name {
                    self.ui.add(bar, Text::new(Label::data(name)))?;
                }
                if let Some((index, total)) = &count {
                    let label =
                        Label::key_with("images.count", &[("index", index), ("count", total)]);
                    self.ui
                        .add(bar, Text::new(label).color(ColorRole::TextMuted))?;
                }
                self.ui.add_sized(bar, Flex::row(), Sizing::grow(1))?;
            }
            let Some(command) = commands.get(i) else {
                break;
            };
            if *command == Command::ZoomIn && !spread {
                if let Some(percent) = &percent {
                    self.ui.add(
                        bar,
                        Text::new(Label::data(percent)).color(ColorRole::TextMuted),
                    )?;
                }
            }
            let node = self.bar_button(bar, *command, spread)?;
            self.ui.set_disabled(node, !self.enabled(*command))?;
            self.buttons.push((node, *command));
        }
        Ok(())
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
        let compact = self.ui.size().w <= ultar_ui::tokens::layout::COMPACT_MAX;
        if compact {
            self.bar(&[], true, false)?;
        } else {
            self.bar(&Command::ALL, true, false)?;
        }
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
            // a phone: the commands below the picture, in two bars that fill the width
            use Command::{Actual, Fit, Next, Prev, Turn, ZoomIn, ZoomOut};
            self.bar(&[ZoomOut, ZoomIn, Fit, Actual], false, true)?;
            self.bar(&[Prev, Next, Turn], false, true)?;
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
        let data = view::render(&picture, area, &self.view, [ground.r, ground.g, ground.b]);
        let canvas = Canvas::from_bgrx(area.0, area.1, data).map_err(|_| UiError::InvalidSize)?;
        self.ui.set_picture(node, canvas)
    }
}
