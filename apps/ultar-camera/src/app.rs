//! The window of the camera: the live picture, a tab for photos and one for documents.
//!
//! * Photo: "Take photo" (also Space and Enter) stores the camera's own JPEG - nothing is
//!   encoded twice.
//! * Document: the sheet found in the picture is outlined; "Scan page" straightens and cleans
//!   it and adds it to the document, "Save as PDF" writes all pages into one file.
//! * Without a picture the window says why (no camera, in use, not allowed) and offers to try
//!   again.

use crate::frame::{self, Frame};
use crate::pdf::{self, Page};
use crate::scan::{self, Quad, Tone};
use crate::source::{Fault, Source};
use crate::store::{self, Places};
use ultar_ui::canvas::Canvas;
use ultar_ui::event::{Action, ActionKind, Event, Key};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, EmptyState, Label, PixelArea, Select, Tabs, Text};

/// Quality of the JPEG of a scanned page.
const PAGE_QUALITY: u8 = 85;
/// Most pages of one document.
pub const MAX_PAGES: usize = 50;
/// The sheet is searched in every n-th picture.
const SEARCH_EVERY: u64 = 4;

/// What the camera is used for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// Photos.
    #[default]
    Photo,
    /// Scanning documents.
    Document,
}

/// What the line beside the buttons says.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Notice {
    /// Nothing happened yet.
    #[default]
    Ready,
    /// A file was saved under this name.
    Saved(String),
    /// A page was added; so many are in the document.
    Page(usize),
    /// Saving failed.
    Failed,
    /// The app has no folder to save to.
    NoPlace,
    /// The document is full.
    Full,
}

/// Opens the camera (again).
pub type Opener = Box<dyn FnMut() -> Result<Box<dyn Source>, Fault>>;

#[derive(Default)]
struct Nodes {
    mode: Option<NodeId>,
    tone: Option<NodeId>,
    picture: Option<NodeId>,
    shoot: Option<NodeId>,
    finish: Option<NodeId>,
    discard: Option<NodeId>,
    retry: Option<NodeId>,
}

/// The newest picture of the camera.
#[derive(Default)]
struct Live {
    frame: Option<Frame>,
    jpeg: Vec<u8>,
    quad: Option<Quad>,
    seen: u64,
}

/// The camera window.
pub struct CameraApp {
    /// The widget tree (the window draws it).
    pub ui: Ui,
    opener: Opener,
    source: Option<Box<dyn Source>>,
    fault: Option<Fault>,
    places: Places,
    mode: Mode,
    tone: Tone,
    live: Live,
    pages: Vec<Page>,
    notice: Notice,
    nodes: Nodes,
}

/// A bar of controls above or below the picture.
fn bar(ui: &mut Ui) -> Result<NodeId, UiError> {
    let root = ui.root();
    ui.add(
        root,
        Flex::row()
            .gap(Space::S8)
            .padding(Padding::all(Space::S8))
            .cross(CrossAlign::Center),
    )
}

fn fault_text(fault: Fault) -> (&'static str, &'static str) {
    match fault {
        Fault::Missing => ("camera.none.title", "camera.none.message"),
        Fault::Busy => ("camera.busy.title", "camera.busy.message"),
        Fault::Denied => ("camera.denied.title", "camera.denied.message"),
        Fault::Broken => ("camera.broken.title", "camera.broken.message"),
    }
}

fn tone_key(tone: Tone) -> &'static str {
    match tone {
        Tone::Color => "camera.tone.color",
        Tone::Gray => "camera.tone.gray",
        Tone::BlackWhite => "camera.tone.bw",
    }
}

impl CameraApp {
    /// A window over `ui`; `opener` opens the camera now and on "Try again".
    pub fn new(ui: Ui, mut opener: Opener, places: Places) -> Result<CameraApp, UiError> {
        let (source, fault) = match opener() {
            Ok(source) => (Some(source), None),
            Err(fault) => (None, Some(fault)),
        };
        let mut app = CameraApp {
            ui,
            opener,
            source,
            fault,
            places,
            mode: Mode::Photo,
            tone: Tone::default(),
            live: Live::default(),
            pages: Vec::new(),
            notice: Notice::Ready,
            nodes: Nodes::default(),
        };
        app.rebuild()?;
        Ok(app)
    }

    /// What the camera is used for now.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Why there is no picture (`None`: the camera runs).
    pub fn fault(&self) -> Option<Fault> {
        self.fault
    }

    /// What the line beside the buttons says.
    pub fn notice(&self) -> &Notice {
        &self.notice
    }

    /// The pages scanned so far.
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// The sheet found in the newest picture.
    pub fn sheet(&self) -> Option<Quad> {
        self.live.quad
    }

    fn notice_label(&self) -> Label {
        match &self.notice {
            Notice::Ready if self.mode == Mode::Document => Label::key("camera.hint.document"),
            Notice::Ready => Label::key("camera.hint.photo"),
            Notice::Saved(name) => Label::key_with("camera.saved", &[("name", name)]),
            Notice::Page(n) => Label::key_count("camera.pages", "count", *n as i64),
            Notice::Failed => Label::key("camera.failed"),
            Notice::NoPlace => Label::key("camera.no_place"),
            Notice::Full => Label::key("camera.full"),
        }
    }

    fn build_top(&mut self) -> Result<(), UiError> {
        let row = bar(&mut self.ui)?;
        let tabs = vec![
            Label::key("camera.mode.photo"),
            Label::key("camera.mode.document"),
        ];
        let mut tabs = Tabs::new(Label::key("camera.mode"), tabs).pills();
        tabs.selected = usize::from(self.mode == Mode::Document);
        self.nodes.mode = Some(self.ui.add_sized(row, tabs, Sizing::grow(1))?);
        if self.mode == Mode::Document {
            let tones = Tone::ALL.iter().map(|t| Label::key(tone_key(*t))).collect();
            let select = self
                .ui
                .add(row, Select::new(Label::key("camera.tone"), tones))?;
            let at = Tone::ALL.iter().position(|t| *t == self.tone).unwrap_or(0);
            self.ui.set_selected(select, at)?;
            self.nodes.tone = Some(select);
        }
        Ok(())
    }

    fn build_bottom(&mut self) -> Result<(), UiError> {
        let row = bar(&mut self.ui)?;
        let note = Text::new(self.notice_label());
        self.ui.add_sized(row, note, Sizing::grow(1))?;
        if self.fault.is_some() {
            let retry = Button::new(Label::key("camera.retry")).variant(ButtonVariant::Primary);
            self.nodes.retry = Some(self.ui.add(row, retry)?);
            return Ok(());
        }
        if self.mode == Mode::Document && !self.pages.is_empty() {
            let discard = Button::new(Label::key("camera.discard"));
            self.nodes.discard = Some(self.ui.add(row, discard)?);
            let finish = Button::new(Label::key("camera.finish"));
            self.nodes.finish = Some(self.ui.add(row, finish)?);
        }
        let shoot = match self.mode {
            Mode::Photo => "camera.shoot",
            Mode::Document => "camera.scan",
        };
        let shoot = Button::new(Label::key(shoot)).variant(ButtonVariant::Primary);
        self.nodes.shoot = Some(self.ui.add(row, shoot)?);
        Ok(())
    }

    /// Builds the tree (also after a size change).
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        self.nodes = Nodes::default();
        self.ui.clear();
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        self.build_top()?;
        let root = self.ui.root();
        match self.fault {
            Some(fault) => {
                let (title, message) = fault_text(fault);
                let empty =
                    EmptyState::new(IconId::Video, Label::key(title)).message(Label::key(message));
                self.ui.add_sized(root, empty, Sizing::grow(1))?;
            }
            None => {
                let area = PixelArea::new(Label::key("camera.picture"));
                self.nodes.picture = Some(self.ui.add_sized(root, area, Sizing::grow(1))?);
            }
        }
        self.build_bottom()?;
        self.redraw()
    }

    /// The picture area in pixels.
    fn area(&mut self) -> Option<(u32, u32)> {
        self.ui.layout();
        let rect = self.ui.rect(self.nodes.picture?)?;
        let s = self.ui.env().scale;
        let (w, h) = ((rect.w * s).round(), (rect.h * s).round());
        (w >= 1.0 && h >= 1.0).then_some((w as u32, h as u32))
    }

    /// Paints the newest picture (and the outline of the sheet) into the picture area.
    fn redraw(&mut self) -> Result<(), UiError> {
        let (Some(node), Some(area)) = (self.nodes.picture, self.area()) else {
            return Ok(());
        };
        let Some(frame) = self.live.frame.as_ref() else {
            return Ok(());
        };
        let palette = self.ui.env().palette();
        let ground = palette.get(ColorRole::Ground);
        let mut data = frame::render(frame, area, [ground.r, ground.g, ground.b]);
        if let (Mode::Document, Some(quad)) = (self.mode, self.live.quad) {
            let accent = palette.get(ColorRole::Accent);
            let fit = frame::fit((frame.w, frame.h), area);
            let place = |p: (f32, f32)| {
                (
                    fit.x as f32 + p.0 * fit.w as f32 / frame.w as f32,
                    fit.y as f32 + p.1 * fit.h as f32 / frame.h as f32,
                )
            };
            for i in 0..4 {
                let (a, b) = (place(quad.0[i]), place(quad.0[(i + 1) % 4]));
                frame::line(&mut data, area, a, b, [accent.r, accent.g, accent.b]);
            }
        }
        let canvas = Canvas::from_bgrx(area.0, area.1, data).map_err(|_| UiError::InvalidSize)?;
        self.ui.set_picture(node, canvas)
    }

    /// Looks at the camera: the newest picture is shown, the sheet searched in it.
    pub fn poll(&mut self) -> Result<(), UiError> {
        let Some(source) = self.source.as_mut() else {
            return Ok(());
        };
        let mut newest = None;
        // pictures that queued up are skipped: only the newest is worth showing
        for _ in 0..8 {
            match source.take() {
                Some(jpeg) => newest = Some(jpeg),
                None => break,
            }
        }
        let Some(jpeg) = newest else {
            return Ok(());
        };
        let Some(frame) = Frame::from_jpeg(&jpeg) else {
            return Ok(());
        };
        self.live.seen += 1;
        if self.mode == Mode::Document && self.live.seen % SEARCH_EVERY == 1 {
            self.live.quad = scan::detect(&frame);
        }
        self.live.frame = Some(frame);
        self.live.jpeg = jpeg;
        self.redraw()
    }

    fn say(&mut self, notice: Notice) -> Result<(), UiError> {
        self.notice = notice;
        self.rebuild()
    }

    /// Saves and names the outcome for the notice line.
    fn keep(dir: Option<&std::path::Path>, stem: &str, ext: &str, data: &[u8]) -> Notice {
        let Some(dir) = dir else {
            return Notice::NoPlace;
        };
        match store::save(dir, stem, ext, data) {
            Ok(path) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                Notice::Saved(name.unwrap_or_default())
            }
            Err(_) => Notice::Failed,
        }
    }

    /// The main button: a photo, or one more page of the document. `now`: seconds since 1970.
    pub fn shoot(&mut self, now: u64) -> Result<(), UiError> {
        let Some(frame) = self.live.frame.as_ref() else {
            return Ok(());
        };
        let notice = match self.mode {
            Mode::Photo => {
                let stem = format!("Foto_{}", store::stamp(now));
                Self::keep(self.places.photos.as_deref(), &stem, "jpg", &self.live.jpeg)
            }
            Mode::Document if self.pages.len() >= MAX_PAGES => Notice::Full,
            Mode::Document => {
                let page = scan::page(frame, self.live.quad, self.tone);
                let gray = self.tone != Tone::Color;
                match page.to_jpeg(PAGE_QUALITY, gray) {
                    Some(jpeg) => {
                        self.pages.push(Page {
                            w: page.w,
                            h: page.h,
                            jpeg,
                            gray,
                        });
                        Notice::Page(self.pages.len())
                    }
                    None => Notice::Failed,
                }
            }
        };
        self.say(notice)
    }

    /// Writes the scanned pages into one PDF; the document starts empty again when it is saved.
    pub fn finish(&mut self, now: u64) -> Result<(), UiError> {
        let Some(file) = pdf::write(&self.pages) else {
            return Ok(());
        };
        let stem = format!("Scan_{}", store::stamp(now));
        let notice = Self::keep(self.places.scans.as_deref(), &stem, "pdf", &file);
        if matches!(notice, Notice::Saved(_)) {
            self.pages.clear();
        }
        self.say(notice)
    }

    /// Tries the camera again.
    pub fn retry(&mut self) -> Result<(), UiError> {
        match (self.opener)() {
            Ok(source) => {
                self.source = Some(source);
                self.fault = None;
            }
            Err(fault) => self.fault = Some(fault),
        }
        self.rebuild()
    }

    fn set_mode(&mut self, mode: Mode) -> Result<(), UiError> {
        if mode != self.mode {
            self.mode = mode;
            self.live.quad = None;
            self.notice = Notice::Ready;
            self.rebuild()?;
        }
        Ok(())
    }

    /// The window's actions.
    pub fn actions(&mut self, actions: Vec<Action>, now: u64) -> Result<(), UiError> {
        for a in actions {
            let at = Some(a.node);
            match a.kind {
                ActionKind::Selected(i) if at == self.nodes.mode => {
                    let mode = if i == 1 { Mode::Document } else { Mode::Photo };
                    self.set_mode(mode)?;
                }
                ActionKind::Selected(i) if at == self.nodes.tone => {
                    self.tone = Tone::ALL.get(i).copied().unwrap_or_default();
                }
                ActionKind::Activated if at == self.nodes.shoot => self.shoot(now)?,
                ActionKind::Activated if at == self.nodes.finish => self.finish(now)?,
                ActionKind::Activated if at == self.nodes.discard => {
                    self.pages.clear();
                    self.say(Notice::Ready)?;
                }
                ActionKind::Activated if at == self.nodes.retry => self.retry()?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Keys the tree did not take: Space and Enter are the main button.
    pub fn key(&mut self, event: Event, now: u64) -> Result<(), UiError> {
        if let Event::Key {
            key: Key::Space | Key::Enter,
            ..
        } = event
        {
            self.shoot(now)?;
        }
        Ok(())
    }
}
