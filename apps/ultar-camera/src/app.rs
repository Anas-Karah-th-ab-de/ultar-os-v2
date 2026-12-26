//! The window of the camera: the live picture and what it is used for – photos, videos,
//! documents, codes (how the parts lie: `app_bar.rs`).
//!
//! * Photo: the round button (also Space and Enter) stores the camera's own JPEG - nothing is
//!   encoded twice, unless only the middle of the picture is kept ([`crate::zoom`]). With the
//!   self-timer it waits 3 or 10 seconds ([`crate::timer`]).
//! * Video: the button writes the camera's pictures into a video file until it is pressed again.
//! * Document: the sheet found in the picture is outlined, its corners can be dragged; the
//!   button straightens and cleans the page and adds it to the document, "Save as PDF" writes
//!   all pages into one file, with their words as text nobody sees. "Read text" keeps the picture
//!   and offers what stands on the sheet to be marked and copied there (`app_still.rs`).
//! * Code: a QR or bar code held into the picture is read (`app_code.rs`): a web address opens
//!   after a question, a Wi-Fi network and a pairing go to Settings, a text can be copied.
//! * With more than one camera a button turns to the next.
//! * Without a picture the window says why (no camera, in use, not allowed) and offers to try
//!   again.

use crate::code::{bar_name, Code, Leads};
use crate::fingers::Fingers;
use crate::frame::{self, Frame};
use crate::pdf::Page;
use crate::scan::{Quad, Tone};
use crate::source::{Fault, Source};
use crate::store::Places;
use crate::timer::{Figures, Timer};
use crate::video::Recorder;
use crate::zoom::Zoom;
use std::time::Instant;
use ultar_ui::canvas::Canvas;
use ultar_ui::tokens::{ColorRole, InputMode};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::Label;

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
    /// Reading QR codes and bar codes.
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
    /// Open this web address in the person's browser (the person said yes to it).
    Web(String),
    /// Start `app` (launcher id) to open `uri`: a shot of the gallery, or what a code asks of
    /// Settings.
    Open {
        /// Images for a photo, Media for a video, Settings for a pairing or a Wi-Fi network.
        app: &'static str,
        /// The shot's `files://` address, or the `settings://…` address for the code.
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
    /// The document is written as soon as the text of its pages is read.
    Reading,
    /// A recording runs since so many seconds.
    Recording(u64),
    /// The code's text is on the clipboard.
    Copied,
    /// Settings were asked to pair with the device whose code (in two groups) was read.
    Pairing(String),
    /// Settings were asked to join the network of this name.
    Joining(String),
    /// The web page of this site is being opened.
    Opening(String),
    /// No app opens web addresses, or it did not start.
    NotOpened,
    /// The photo is taken in so many seconds.
    Counting(u64),
    /// The other camera gives no picture; this one goes on.
    NoSwitch,
    /// The microphone is being asked for (the system dialog may be open); recording follows.
    AskingMic,
}

/// The launcher id of Settings, which pairs and joins after the person confirmed.
pub(crate) const SETTINGS: &str = "settings";

/// A pairing code as it is read aloud and typed: two groups of three.
pub(crate) fn spaced(code: &str) -> String {
    match (code.get(..3), code.get(3..)) {
        (Some(a), Some(b)) if !b.is_empty() => format!("{a} {b}"),
        _ => code.to_owned(),
    }
}

/// Opens the camera with this number (again); 0 is the first.
pub type Opener = Box<dyn FnMut(u8) -> Result<Box<dyn Source>, Fault>>;

#[derive(Default)]
pub(crate) struct Nodes {
    pub(crate) mode: Option<NodeId>,
    pub(crate) picture: Option<NodeId>,
    pub(crate) shoot: Option<NodeId>,
    pub(crate) finish: Option<NodeId>,
    pub(crate) discard: Option<NodeId>,
    pub(crate) retry: Option<NodeId>,
    pub(crate) auto: Option<NodeId>,
    pub(crate) text: Option<NodeId>,
    pub(crate) note: Option<NodeId>,
    /// How the picture is taken: the look of pages, the zoom, the self-timer, the next camera.
    pub(crate) set: SetNodes,
    /// What a code leads to.
    pub(crate) code: CodeNodes,
    /// The gallery: its button, the newest shot in the bar, "Back to camera", the tiles.
    pub(crate) gallery: Option<NodeId>,
    pub(crate) last: Option<NodeId>,
    pub(crate) back: Option<NodeId>,
    pub(crate) items: Vec<NodeId>,
}

#[derive(Default)]
pub(crate) struct SetNodes {
    pub(crate) tone: Option<NodeId>,
    pub(crate) zoom: Option<NodeId>,
    pub(crate) timer: Option<NodeId>,
    pub(crate) next: Option<NodeId>,
}

#[derive(Default)]
pub(crate) struct CodeNodes {
    pub(crate) copy: Option<NodeId>,
    pub(crate) pair: Option<NodeId>,
    pub(crate) join: Option<NodeId>,
    pub(crate) open: Option<NodeId>,
    /// The question before a web address is opened, its "Open" and its "Cancel".
    pub(crate) ask: Option<NodeId>,
    pub(crate) yes: Option<NodeId>,
    pub(crate) no: Option<NodeId>,
}

impl Nodes {
    /// The controls that can hold the keyboard, always in this order: the window is built anew
    /// after most actions, and the same control has the keyboard again.
    pub(crate) fn controls(&self) -> [Option<NodeId>; 19] {
        let (s, c) = (&self.set, &self.code);
        [
            self.mode,
            self.shoot,
            self.finish,
            self.discard,
            self.retry,
            self.auto,
            self.text,
            self.gallery,
            self.back,
            s.tone,
            s.zoom,
            s.timer,
            s.next,
            c.copy,
            c.pair,
            c.join,
            c.open,
            c.yes,
            c.no,
        ]
    }
}

/// A recording that runs.
pub(crate) struct Recording {
    pub(crate) recorder: Recorder<std::fs::File>,
    pub(crate) part: std::path::PathBuf,
    pub(crate) path: std::path::PathBuf,
    pub(crate) since: Instant,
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
    /// The person is asked whether its web address shall be opened.
    pub(crate) ask: bool,
    /// The fingers on the window, and the lines the wheel turned since the last step.
    pub(crate) fingers: Fingers,
    pub(crate) wheel: f32,
}

/// How pictures are taken.
#[derive(Default)]
pub(crate) struct Setup {
    /// How scanned pages are stored.
    pub(crate) tone: Tone,
    pub(crate) zoom: Zoom,
    pub(crate) timer: Timer,
    /// The photo is taken then, under the name of that second (since 1970).
    pub(crate) due: Option<(Instant, u64)>,
    /// Draws the seconds over the picture (from the first countdown on).
    pub(crate) figures: Option<Figures>,
    /// The number of the camera in use, and how many there are.
    pub(crate) camera: u8,
    pub(crate) cameras: u8,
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
    pub(crate) set: Setup,
    pub(crate) live: Live,
    pub(crate) doc: crate::app_text::Document,
    pub(crate) notice: Notice,
    pub(crate) nodes: Nodes,
    pub(crate) rec: Option<Recording>,
    pub(crate) wish: Option<Wish>,
    pub(crate) shots: crate::app_gallery::Shots,
    /// The microphone for the sound of videos.
    pub(crate) mic: crate::mic::MicSide,
}

/// What the line below the picture says about a code: what it leads to, never the raw text of a
/// pairing or of a network (the password stands in it).
fn found(code: &Code) -> Label {
    match code.leads() {
        Leads::Pair(join) => Label::key_with("camera.pair.found", &[("code", &spaced(&join.code))]),
        Leads::Net(net) if net.joinable() => {
            Label::key_seen("camera.net.found", &[("name", &net.ssid)])
        }
        Leads::Net(net) => Label::key_seen("camera.net.unsupported", &[("name", &net.ssid)]),
        Leads::Web(_) | Leads::Nowhere => match bar_name(code.kind) {
            Some(kind) => {
                let text = code.shown();
                Label::key_with("camera.bar.found", &[("kind", kind), ("text", &text)])
            }
            None => Label::data(&code.shown()),
        },
    }
}

impl CameraApp {
    /// A window over `ui`; `opener` opens the camera now and on "Try again".
    pub fn new(ui: Ui, mut opener: Opener, places: Places) -> Result<CameraApp, UiError> {
        let (source, fault) = match opener(0) {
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
            set: Setup::default(),
            live: Live::default(),
            doc: crate::app_text::Document::default(),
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
        &self.doc.pages
    }

    /// The sheet's outline in the newest picture (found, or set by hand).
    pub fn sheet(&self) -> Option<Quad> {
        self.live.quad
    }

    /// How much of the picture is shown.
    pub fn zoom(&self) -> Zoom {
        self.set.zoom
    }

    /// The self-timer.
    pub fn timer(&self) -> Timer {
        self.set.timer
    }

    /// The number of the camera in use, and how many there are.
    pub fn camera(&self) -> (u8, u8) {
        (self.set.camera, self.set.cameras)
    }

    /// The code read last.
    pub fn code(&self) -> Option<&Code> {
        self.live.code.as_ref()
    }

    /// Whether a recording runs.
    pub fn recording(&self) -> bool {
        self.rec.is_some()
    }

    /// Whether the self-timer runs.
    pub fn counting(&self) -> bool {
        self.set.due.is_some()
    }

    /// What the window asks of its host since the last call.
    pub fn take_wish(&mut self) -> Option<Wish> {
        self.wish.take()
    }

    /// What to do in this tab: with a finger there are no keys to name.
    fn hint(&self) -> Label {
        let finger = self.ui.input_mode() == InputMode::Touch;
        Label::key(match self.mode {
            Mode::Photo if finger => "camera.hint.photo.touch",
            Mode::Photo => "camera.hint.photo",
            Mode::Video if finger => "camera.hint.video.touch",
            Mode::Video => "camera.hint.video",
            Mode::Document => "camera.hint.document",
            Mode::Code => "camera.hint.code",
        })
    }

    /// What the line beside the buttons shows.
    pub fn notice_label(&self) -> Label {
        match &self.notice {
            Notice::Ready => match (self.mode, &self.live.code) {
                (Mode::Code, Some(code)) => found(code),
                _ => self.hint(),
            },
            Notice::Counting(rest) => {
                let n = i64::try_from(*rest).unwrap_or(0);
                Label::key_count("camera.timer.left", "count", n)
            }
            Notice::Opening(host) => Label::key_with("camera.open.opening", &[("host", host)]),
            Notice::NotOpened => Label::key("camera.open.failed"),
            Notice::Joining(name) => Label::key_seen("camera.net.opening", &[("name", name)]),
            Notice::NoSwitch => Label::key("camera.next.failed"),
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
            Notice::Reading => Label::key("camera.finish.reading"),
        }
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
        // (a still picture is drawn when something about it changes)
        let live = self.nodes.picture.filter(|_| !self.doc.sheet.open());
        let (Some(node), Some(area)) = (live, self.area()) else {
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
        let canvas = Canvas::from_bgrx(area.0, area.1, data);
        let mut canvas = canvas.map_err(|_| UiError::InvalidSize)?;
        if let Notice::Counting(rest) = self.notice {
            let env = *self.ui.env();
            if let Some(figures) = self.set.figures.as_mut() {
                figures.draw(&mut canvas, env, rest);
            }
        }
        self.ui.set_picture(node, canvas)
    }
}
