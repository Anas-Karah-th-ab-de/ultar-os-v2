//! The window of the camera: the live picture, a tab for photos and one for documents.
//!
//! * Photo: "Take photo" (also Space and Enter) stores the camera's own JPEG - nothing is
//!   encoded twice.
//! * Video: "Start recording" writes the camera's pictures into a video file until "Stop".
//! * Document: the sheet found in the picture is outlined, its corners can be dragged; "Scan
//!   page" straightens and cleans it and adds it to the document, "Save as PDF" writes all
//!   pages into one file.
//! * Code: a QR code held into the picture is read; its text can be copied.
//! * Without a picture the window says why (no camera, in use, not allowed) and offers to try
//!   again.

use crate::code::Code;
use crate::frame::{self, Frame};
use crate::pdf::Page;
use crate::scan::{Quad, Tone};
use crate::source::{Fault, Source};
use crate::store::Places;
use crate::video::Recorder;
use ultar_ui::canvas::Canvas;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, EmptyState, Label, PixelArea, Select, Tabs, Text};

/// Most pages of one document.
pub const MAX_PAGES: usize = 50;
/// Side of a corner's handle in pixels of the window.
const HANDLE: f32 = 6.0;

/// What the camera is used for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// Photos.
    #[default]
    Photo,
    /// Recording videos.
    Video,
    /// Scanning documents.
    Document,
    /// Reading QR codes.
    Code,
}

impl Mode {
    /// The modes in the order of the tabs.
    pub const ALL: [Mode; 4] = [Mode::Photo, Mode::Video, Mode::Document, Mode::Code];
}

/// What the window asks of its host.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Wish {
    /// Put this text on the clipboard.
    Copy(String),
    /// Start `app` (launcher id) to open `uri`: a shot of the gallery, or the pairing a QR
    /// code of the mesh asks for.
    Open {
        /// Images for a photo, Media for a video, Settings for a pairing.
        app: &'static str,
        /// The shot's `files://` address, or the `settings://mesh/pair?…` address of the code.
        uri: String,
    },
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
    /// A recording runs since so many seconds.
    Recording(u64),
    /// The code's text is on the clipboard.
    Copied,
    /// Settings were asked to pair with the device whose code (in two groups) was read.
    Pairing(String),
    /// The microphone is being asked for (the system dialog may be open); recording follows.
    AskingMic,
}

/// The launcher id of Settings, which pairs after the person confirmed.
pub(crate) const SETTINGS: &str = "settings";

/// A pairing code as it is read aloud and typed: two groups of three.
pub(crate) fn spaced(code: &str) -> String {
    match (code.get(..3), code.get(3..)) {
        (Some(a), Some(b)) if !b.is_empty() => format!("{a} {b}"),
        _ => code.to_owned(),
    }
}

/// Opens the camera (again).
pub type Opener = Box<dyn FnMut() -> Result<Box<dyn Source>, Fault>>;

#[derive(Default)]
pub(crate) struct Nodes {
    pub(crate) mode: Option<NodeId>,
    pub(crate) tone: Option<NodeId>,
    pub(crate) picture: Option<NodeId>,
    pub(crate) shoot: Option<NodeId>,
    pub(crate) finish: Option<NodeId>,
    pub(crate) discard: Option<NodeId>,
    pub(crate) retry: Option<NodeId>,
    pub(crate) auto: Option<NodeId>,
    pub(crate) copy: Option<NodeId>,
    pub(crate) pair: Option<NodeId>,
    pub(crate) note: Option<NodeId>,
    /// The gallery: its button, the newest shot in the bar, "Back to camera", the tiles.
    pub(crate) gallery: Option<NodeId>,
    pub(crate) last: Option<NodeId>,
    pub(crate) back: Option<NodeId>,
    pub(crate) items: Vec<NodeId>,
}

/// A recording that runs.
pub(crate) struct Recording {
    pub(crate) recorder: Recorder<std::fs::File>,
    pub(crate) part: std::path::PathBuf,
    pub(crate) path: std::path::PathBuf,
    pub(crate) since: std::time::Instant,
    /// The microphone, while the person allows it and the stream lasts.
    pub(crate) mic: Option<Box<dyn crate::mic::Mic>>,
}

/// The newest picture of the camera.
#[derive(Default)]
pub(crate) struct Live {
    pub(crate) frame: Option<Frame>,
    pub(crate) jpeg: Vec<u8>,
    pub(crate) quad: Option<Quad>,
    pub(crate) seen: u64,
    /// The outline was moved by hand: the search leaves it alone.
    pub(crate) manual: bool,
    /// The corner held by the pointer.
    pub(crate) grab: Option<usize>,
    /// The code read last.
    pub(crate) code: Option<Code>,
}

/// The camera window.
pub struct CameraApp {
    /// The widget tree (the window draws it).
    pub ui: Ui,
    pub(crate) opener: Opener,
    pub(crate) source: Option<Box<dyn Source>>,
    pub(crate) fault: Option<Fault>,
    pub(crate) places: Places,
    pub(crate) mode: Mode,
    pub(crate) tone: Tone,
    pub(crate) live: Live,
    pub(crate) pages: Vec<Page>,
    pub(crate) notice: Notice,
    pub(crate) nodes: Nodes,
    pub(crate) rec: Option<Recording>,
    pub(crate) wish: Option<Wish>,
    pub(crate) shots: crate::app_gallery::Shots,
    /// The microphone for the sound of videos.
    pub(crate) mic: crate::mic::MicSide,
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

fn mode_key(mode: Mode) -> &'static str {
    match mode {
        Mode::Photo => "camera.mode.photo",
        Mode::Video => "camera.mode.video",
        Mode::Document => "camera.mode.document",
        Mode::Code => "camera.mode.code",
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
            rec: None,
            wish: None,
            shots: crate::app_gallery::Shots::default(),
            mic: crate::mic::MicSide::default(),
        };
        app.shots.refresh(&app.places, false);
        app.rebuild()?;
        Ok(app)
    }

    /// Videos with sound: `ask` asks for the microphone before a recording (the sound server
    /// asks the person in the system dialog the first time).
    pub fn with_mic(mut self, ask: crate::mic::MicAsk) -> Self {
        self.mic.ask = Some(ask);
        self
    }

    /// Whether the running recording records sound.
    pub fn recording_sound(&self) -> bool {
        self.rec.as_ref().is_some_and(|r| r.mic.is_some())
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

    /// The sheet's outline in the newest picture (found, or set by hand).
    pub fn sheet(&self) -> Option<Quad> {
        self.live.quad
    }

    /// The code read last.
    pub fn code(&self) -> Option<&Code> {
        self.live.code.as_ref()
    }

    /// Whether a recording runs.
    pub fn recording(&self) -> bool {
        self.rec.is_some()
    }

    /// What the window asks of its host since the last call.
    pub fn take_wish(&mut self) -> Option<Wish> {
        self.wish.take()
    }

    /// What the line beside the buttons shows.
    pub fn notice_label(&self) -> Label {
        match &self.notice {
            Notice::Ready => match (self.mode, &self.live.code) {
                (Mode::Photo, _) => Label::key("camera.hint.photo"),
                (Mode::Video, _) => Label::key("camera.hint.video"),
                (Mode::Document, _) => Label::key("camera.hint.document"),
                (Mode::Code, Some(code)) => match code.pairing() {
                    // never the raw address: the person reads what the other screen shows
                    Some(join) => {
                        Label::key_with("camera.pair.found", &[("code", &spaced(&join.code))])
                    }
                    None => Label::data(&code.text),
                },
                (Mode::Code, None) => Label::key("camera.hint.code"),
            },
            Notice::Recording(secs) => {
                let time = format!("{:02}:{:02}", secs / 60, secs % 60);
                // after "Don't allow" (or a microphone taken back) the line says so (board
                // CameraMic: "video without sound")
                let silent = self.mic.ask.is_some() && !self.recording_sound();
                let key = if silent {
                    "camera.recording.silent"
                } else {
                    "camera.recording"
                };
                Label::key_with(key, &[("time", &time)])
            }
            Notice::Copied => Label::key("camera.copied"),
            Notice::AskingMic => Label::key("camera.mic.asking"),
            Notice::Pairing(code) => Label::key_with("camera.pair.opening", &[("code", code)]),
            Notice::Saved(name) => Label::key_with("camera.saved", &[("name", name)]),
            Notice::Page(n) => Label::key_count("camera.pages", "count", *n as i64),
            Notice::Failed => Label::key("camera.failed"),
            Notice::NoPlace => Label::key("camera.no_place"),
            Notice::Full => Label::key("camera.full"),
        }
    }

    fn build_top(&mut self) -> Result<(), UiError> {
        let row = bar(&mut self.ui)?;
        let tabs = Mode::ALL.iter().map(|m| Label::key(mode_key(*m))).collect();
        let mut tabs = Tabs::new(Label::key("camera.mode"), tabs).pills();
        tabs.selected = Mode::ALL.iter().position(|m| *m == self.mode).unwrap_or(0);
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
        self.build_last(row)?;
        let note = Text::new(self.notice_label());
        self.nodes.note = Some(self.ui.add_sized(row, note, Sizing::grow(1))?);
        if self.fault.is_some() {
            let retry = Button::new(Label::key("camera.retry")).variant(ButtonVariant::Primary);
            self.nodes.retry = Some(self.ui.add(row, retry)?);
        } else if self.mode == Mode::Document && self.live.manual {
            let auto = Button::new(Label::key("camera.auto"));
            self.nodes.auto = Some(self.ui.add(row, auto)?);
        }
        // pages scanned before the camera went away can still be saved or discarded
        if self.mode == Mode::Document && !self.pages.is_empty() {
            let discard = Button::new(Label::key("camera.discard"));
            self.nodes.discard = Some(self.ui.add(row, discard)?);
            let finish = Button::new(Label::key("camera.finish"));
            self.nodes.finish = Some(self.ui.add(row, finish)?);
        }
        if self.fault.is_some() {
            return Ok(());
        }
        let shoot = match (self.mode, self.rec.is_some()) {
            (Mode::Photo, _) => "camera.shoot",
            (Mode::Video, false) => "camera.record",
            (Mode::Video, true) => "camera.stop",
            (Mode::Document, _) => "camera.scan",
            (Mode::Code, _) => {
                let pairs = self.live.code.as_ref().map(|c| c.pairing().is_some());
                if pairs == Some(true) {
                    let pair =
                        Button::new(Label::key("camera.pair")).variant(ButtonVariant::Primary);
                    self.nodes.pair = Some(self.ui.add(row, pair)?);
                } else if pairs == Some(false) {
                    let copy =
                        Button::new(Label::key("camera.copy")).variant(ButtonVariant::Primary);
                    self.nodes.copy = Some(self.ui.add(row, copy)?);
                }
                return Ok(());
            }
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
        if self.shots.open {
            return self.build_gallery();
        }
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
        self.paint_last()?;
        self.redraw()
    }

    /// The picture area: its place in the window and its size in pixels.
    pub(crate) fn place(&mut self) -> Option<(f32, f32, u32, u32)> {
        self.ui.layout();
        let rect = self.ui.rect(self.nodes.picture?)?;
        let s = self.ui.env().scale;
        let (w, h) = ((rect.w * s).round(), (rect.h * s).round());
        (w >= 1.0 && h >= 1.0).then_some((rect.x, rect.y, w as u32, h as u32))
    }

    fn area(&mut self) -> Option<(u32, u32)> {
        self.place().map(|(_, _, w, h)| (w, h))
    }

    /// Paints the newest picture (and the outline of the sheet) into the picture area.
    pub(crate) fn redraw(&mut self) -> Result<(), UiError> {
        let (Some(node), Some(area)) = (self.nodes.picture, self.area()) else {
            return Ok(());
        };
        let Some(frame) = self.live.frame.as_ref() else {
            return Ok(());
        };
        let palette = self.ui.env().palette();
        let ground = palette.get(ColorRole::Ground);
        let mut data = frame::render(frame, area, [ground.r, ground.g, ground.b]);
        let outline = match self.mode {
            Mode::Document => self.live.quad.map(|q| (q.0, true)),
            Mode::Code => self.live.code.as_ref().map(|c| (c.corners, false)),
            Mode::Photo | Mode::Video => None,
        };
        if let Some((corners, handles)) = outline {
            let accent = palette.get(ColorRole::Accent);
            let accent = [accent.r, accent.g, accent.b];
            let fit = frame::fit((frame.w, frame.h), area);
            let place = |p: (f32, f32)| {
                (
                    fit.x as f32 + p.0 * fit.w as f32 / frame.w as f32,
                    fit.y as f32 + p.1 * fit.h as f32 / frame.h as f32,
                )
            };
            for i in 0..4 {
                let (a, b) = (place(corners[i]), place(corners[(i + 1) % 4]));
                frame::line(&mut data, area, a, b, accent);
                if handles {
                    // a small square marks the corner that can be dragged
                    for d in [-HANDLE, 0.0, HANDLE] {
                        let (from, to) = ((a.0 - HANDLE, a.1 + d), (a.0 + HANDLE, a.1 + d));
                        frame::line(&mut data, area, from, to, accent);
                    }
                }
            }
        }
        let canvas = Canvas::from_bgrx(area.0, area.1, data).map_err(|_| UiError::InvalidSize)?;
        self.ui.set_picture(node, canvas)
    }
}
