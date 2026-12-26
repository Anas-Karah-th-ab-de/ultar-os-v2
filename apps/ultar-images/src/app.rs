//! The window: a bar with the picture's name, its place among the pictures of its folder
//! and the commands; the picture; on a phone the zoom commands in a second bar below it.
//! The picture is read and decoded on its own thread; the window stays usable meanwhile.

use crate::app_leave::Then;
use crate::app_play::Playing;
pub use crate::command::Command;
use crate::decode::Picture;
use crate::load::{Loading, What};
use crate::place::{self, Place, ReadError};
use crate::reader::{Read, Reader};
use crate::view::{self, View, Zoom};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use ultar_ui::canvas::Canvas;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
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
pub(crate) struct Folder {
    /// The granted areas.
    pub areas: PathBuf,
    pub place: Option<Place>,
    pub siblings: Vec<String>,
}

/// What goes beyond looking at the picture.
#[derive(Default)]
pub(crate) struct Tools {
    /// Who reads the picture files (`reader`).
    pub reader: Reader,
    /// The pictures the person opens and saves (`app_files`).
    pub files: crate::app_files::Files,
    /// The cuts of the open picture, and the frame while one is made (`app_cut`).
    pub changes: crate::app_cut::Changes,
    pub cut: Option<crate::app_cut::Cutting>,
    /// The slide show (`app_show`).
    pub show: Option<crate::app_show::Show>,
    /// The question about a cut that is not saved (`app_leave`).
    pub leave: crate::app_leave::Leave,
    /// The desktop that takes a picture as its background (`app_wall`).
    pub wall: crate::app_wall::Wall,
}

/// A window narrower than this cannot hold every command in one bar: it gets the phone's
/// two bars below the picture.
pub const WIDE_BAR: f32 = 820.0;

/// The picture viewer's window.
pub struct ImagesApp {
    /// The widget tree (the binary swaps it into its window).
    pub ui: Ui,
    pub(crate) folder: Folder,
    pub(crate) shown: Shown,
    pub(crate) view: View,
    pub(crate) buttons: Vec<(NodeId, Command)>,
    pub(crate) picture: Option<NodeId>,
    pub(crate) hands: Hands,
    pub(crate) playing: Option<Playing>,
    load: Option<Loading>,
    /// The number of the picture shown (an answer about one before it is dropped).
    pub(crate) serial: u64,
    /// The picture area's size in pixels at the last painting (the zoom shown in the bar).
    pub(crate) area_seen: Option<(u32, u32)>,
    /// The text of the picture (`app_text`).
    pub(crate) text: crate::app_text::TextPart,
    /// The print dialog (`app_print`).
    pub(crate) print: ultar_printing::Printing,
    pub(crate) tools: Tools,
    /// Read and decode on the calling thread (tests).
    pub inline_work: bool,
}

impl ImagesApp {
    /// A window on the picture `uri` names (`files://…`), or an empty one; `reader` reads the
    /// files it opens.
    pub fn new(
        ui: Ui,
        areas: PathBuf,
        uri: Option<&str>,
        reader: Reader,
    ) -> Result<ImagesApp, UiError> {
        ImagesApp::start_on(ui, areas, uri, reader, false)
    }

    /// As [`ImagesApp::new`]; `inline_work` reads on the calling thread (tests).
    pub fn with(
        ui: Ui,
        areas: PathBuf,
        uri: Option<&str>,
        inline_work: bool,
    ) -> Result<ImagesApp, UiError> {
        ImagesApp::start_on(ui, areas, uri, Reader::default(), inline_work)
    }

    fn start_on(
        ui: Ui,
        areas: PathBuf,
        uri: Option<&str>,
        reader: Reader,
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
            tools: Tools {
                reader,
                ..Tools::default()
            },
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

    /// The name of the picture shown ("" without one).
    pub(crate) fn name(&self) -> &str {
        let place = self.folder.place.as_ref();
        place.map_or("", |p| p.name.as_str())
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
        self.settle(place.clone());
        self.start(place);
    }

    /// The picture shown lies at `place`: the other pictures of its folder are listed.
    pub(crate) fn settle(&mut self, place: Place) {
        let siblings = &mut self.folder.siblings;
        *siblings = place::open_folder(&self.folder.areas, &place.folder)
            .map(|folder| place::pictures_in(&folder))
            .unwrap_or_default();
        // a picture with an ending the viewer does not list is still the one that was asked for
        if !siblings.contains(&place.name) {
            siblings.push(place.name.clone());
            siblings.sort_by_cached_key(|n| (n.to_lowercase(), n.clone()));
        }
        self.folder.place = Some(place);
    }

    /// Starts reading the picture at `place`.
    pub(crate) fn start(&mut self, place: Place) {
        let what = What::Place(self.folder.areas.clone(), place.clone());
        self.start_reading(place, what);
    }

    /// Starts reading `what`, called as `place` says; what belonged to the picture before goes.
    pub(crate) fn start_reading(&mut self, place: Place, what: What) {
        self.text.reset();
        self.serial += 1;
        (self.playing, self.hands.drag) = (None, None);
        (self.tools.changes, self.tools.cut) = (Default::default(), None);
        self.tools.files.search = None;
        self.shown = Shown::Loading;
        self.folder.place = Some(place);
        let reader = self.tools.reader.clone();
        self.load = Some(Loading::start(what, reader, self.inline_work));
        if self.inline_work {
            self.take_loaded();
        }
    }

    /// Takes the picture that was being read, once it is there.
    fn take_loaded(&mut self) -> bool {
        let Some(read) = self.load.as_ref().and_then(Loading::take) else {
            return false;
        };
        self.load = None;
        self.show(read);
        true
    }

    /// Shows what was read, or why nothing was.
    pub(crate) fn show(&mut self, read: Result<Read, ReadError>) {
        self.shown = match read {
            Ok(Read { picture, film }) => {
                self.view = View::of((picture.width, picture.height));
                let first = film.as_ref().map(|f| f.frames[0].0.clone());
                // "less motion": an animation stands still
                self.playing = film.filter(|_| !self.ui.reduce_motion()).map(Playing::of);
                Shown::Picture(first.unwrap_or_else(|| Arc::new(picture)))
            }
            Err(e) => Shown::Failed(e),
        };
    }

    /// Takes what was finished meanwhile; `true` when the window changed. What builds it anew
    /// waits for the person's hand; an animation goes on.
    pub fn poll(&mut self) -> Result<bool, UiError> {
        let now = Instant::now();
        if self.text_rests(now)? || !self.ui.is_busy() && self.finished(now)? {
            return Ok(true);
        }
        if self.play(now) {
            self.redraw()?;
            return Ok(true);
        }
        Ok(false)
    }

    fn finished(&mut self, now: Instant) -> Result<bool, UiError> {
        if self.poll_text() || self.take_loaded() {
            self.rebuild()?;
            return Ok(true);
        }
        if self.poll_print()? || self.poll_files()? || self.poll_wall()? || self.play_show(now)? {
            return Ok(true);
        }
        let long = self.load.as_mut().filter(|l| l.long());
        if let Some(loading) = long {
            loading.offered = true;
            self.rebuild()?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Gives the reading of a picture up that takes too long.
    fn stop_loading(&mut self) -> Result<(), UiError> {
        self.load = None;
        self.shown = Shown::Failed(ReadError::Stopped);
        self.rebuild()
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
        let picture = self.size().is_some();
        match command {
            Command::Prev => at.is_some_and(|(index, _)| index > 1),
            Command::Next => at.is_some_and(|(index, count)| index < count),
            Command::Text => picture && self.text.can_read(),
            Command::Print => picture && self.print.offered(),
            Command::More => !self.more().is_empty(),
            Command::Open => self.can_pick(),
            Command::Stop => self.load.is_some(),
            Command::Show => picture && at.is_some_and(|(_, count)| count > 1),
            Command::Undo => self.tools.changes.can_undo(),
            Command::Background => picture && self.tools.wall.offered(),
            // turned or cut, it is another picture than the file's
            Command::Save => {
                let changed = self.tools.changes.any() || self.view.turn != 0;
                picture && changed && self.can_pick()
            }
            _ => picture,
        }
    }

    /// Runs a command.
    pub fn command(&mut self, command: Command) -> Result<(), UiError> {
        if !self.enabled(command) {
            return Ok(());
        }
        let leaves = matches!(
            command,
            Command::Prev | Command::Next | Command::Open | Command::Show
        );
        if leaves && !self.free_to(Then::Run(command))? {
            return Ok(());
        }
        match command {
            Command::Prev => self.step(-1),
            Command::Next => self.step(1),
            Command::Text => {
                self.read_text();
                self.rebuild()
            }
            Command::More => self.open_more(),
            Command::Print => self.open_print(),
            Command::Open => {
                self.ask_picture();
                Ok(())
            }
            Command::Stop => self.stop_loading(),
            Command::Show => self.start_show(),
            Command::Cut => self.start_cut(),
            Command::Undo => self.undo_cut(),
            Command::Background => {
                self.set_background();
                Ok(())
            }
            Command::Save => {
                self.ask_save(Then::Stay);
                Ok(())
            }
            Command::ZoomIn | Command::ZoomOut | Command::Fit | Command::Actual | Command::Turn => {
                self.look(command)
            }
        }
    }

    /// The picture `by` places on in the folder.
    fn step(&mut self, by: isize) -> Result<(), UiError> {
        let index = self.position().map(|(_, index, _)| index);
        let next = index.and_then(|i| (i - 1).checked_add_signed(by));
        let name = next.and_then(|n| self.folder.siblings.get(n)).cloned();
        if let (Some(name), Some(place)) = (name, self.folder.place.clone()) {
            self.start(Place { name, ..place });
        }
        self.rebuild()
    }

    /// The commands that change only how the picture is seen.
    fn look(&mut self, command: Command) -> Result<(), UiError> {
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
            if self.print_action(&action)?
                || self.leave_action(&action)?
                || self.show_action(&action)?
                || self.cut_action(&action)?
                || self.more_action(&action)?
                || self.text_line(&action)?
            {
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
        let (before, focus) = (self.area_seen, self.focus_spot());
        self.build()?;
        if self.area_seen != before && self.size().is_some() {
            self.build()?;
        }
        self.focus_back(focus);
        Ok(())
    }

    fn build(&mut self) -> Result<(), UiError> {
        self.buttons.clear();
        self.picture = None;
        self.ui.clear();
        if self.showing() {
            return self.build_show();
        }
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        let (compact, cutting) = (self.ui.size().w < WIDE_BAR, self.cutting());
        // without a picture there is only the way to one (board ImagesEmpty)
        let empty = matches!(self.shown, Shown::Nothing);
        match (compact, cutting) {
            _ if empty => {}
            (_, true) => self.cut_top(compact)?,
            (true, _) => self.phone_top()?,
            (false, _) => self.wide_bar()?,
        }
        self.text_bar()?;
        self.middle()?;
        match (compact, cutting) {
            _ if empty => {}
            (true, true) => self.cut_bottom()?,
            (true, _) => self.phone_bars()?,
            _ => {}
        }
        self.print.rebuilt(&mut self.ui)?;
        self.leave_rebuilt()?;
        self.redraw()
    }

    /// The picture, or why there is none with what helps then.
    fn middle(&mut self) -> Result<(), UiError> {
        let root = self.ui.root();
        let message = |title: &str, text: &str| {
            EmptyState::new(IconId::KindImage, Label::key(title)).message(Label::key(text))
        };
        let (state, command) = match &self.shown {
            Shown::Picture(_) => {
                let area = PixelArea::new(Label::key("images.picture"));
                self.picture = Some(self.ui.add_sized(root, area, Sizing::grow(1))?);
                return Ok(());
            }
            Shown::Nothing if self.can_pick() => (
                message("images.empty.title", "images.empty.message_open"),
                Some(Command::Open),
            ),
            Shown::Nothing => (message("images.empty.title", "images.empty.message"), None),
            Shown::Loading => {
                let state = EmptyState::new(IconId::KindImage, Label::key("images.loading"));
                let place = self.folder.place.as_ref();
                let offered = self.load.as_ref().is_some_and(|l| l.offered);
                (
                    match place.filter(|p| !p.name.is_empty()) {
                        Some(place) => state.message(Label::name(&place.name)),
                        None => state,
                    },
                    offered.then_some(Command::Stop),
                )
            }
            Shown::Failed(e) => (
                message("images.error.title", e.key()),
                self.can_pick().then_some(Command::Open),
            ),
        };
        let column = Flex::column()
            .main(MainAlign::Center)
            .cross(CrossAlign::Center);
        let column = self.ui.add_sized(root, column, Sizing::grow(1))?;
        let state = self.ui.add(column, state)?;
        let loading = matches!(self.shown, Shown::Loading);
        self.ui.set_loading(state, loading)?;
        if let Some(command) = command {
            self.state_button(column, command)?;
        }
        Ok(())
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
        let size = (picture.width, picture.height);
        self.area_seen = Some(area);
        if self.cutting() {
            self.cut_view(size, area);
        }
        self.view.settle(size, area);
        let ground = self.ui.env().palette().get(ColorRole::Ground);
        let ground = if self.showing() {
            [0; 3]
        } else {
            [ground.r, ground.g, ground.b]
        };
        let mut data = view::render(&picture, area, &self.view, ground);
        let said = self.outline_text(&mut data, size, area);
        self.outline_cut(&mut data, size, area);
        let canvas = Canvas::from_bgrx(area.0, area.1, data).map_err(|_| UiError::InvalidSize)?;
        self.ui.set_picture(node, canvas)?;
        self.ui.set_picture_text(node, said)
    }
}
