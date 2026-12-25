//! What the helper sees as text and controls instead of pixels: the plan's `sight.tree`,
//! `sight.at` and `sight.region` (HELFER-AYO-PLAN H3, OFFEN-PLAN 5.2a), offered by the capture
//! service beside `capture.look`. Only the helper calls them, after the person agreed to a
//! look.
//!
//! The apps tell their operating tree through the compositor (`ultar_surface::proto::tree`),
//! which leaves out what the picture would show black: system dialogs, the lock screen, sheets
//! of the shell, a window whose password is being typed – and everything that is not visible.
//! A foreign app has no tree: for its window the picture is read by the text recognition.
//! Nothing is kept.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Most nodes of one answer; the rest is left out.
pub const MAX_NODES: usize = 1000;
/// Most bytes of text of one answer (it fits a bus frame).
pub const MAX_TEXT: usize = 256 * 1024;

/// `capture.tree` – what the window the person works in shows.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tree {}

/// `capture.at` – what is at one point of the screen: the nodes there, the outermost first.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct At {
    /// Output and pixel; `None`: under the pointer.
    pub point: Option<(u32, u32, u32)>,
}

/// `capture.region` – what a part of an output shows, window by window from the front.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Region {
    /// Compositor id of the output; `None`: the primary output.
    pub output: Option<u32>,
    /// The part.
    pub part: Part,
}

/// A part of an output in thousandths of its width and height: whoever asks need not know
/// how large the screen is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    /// Left edge.
    pub x: u16,
    /// Top edge.
    pub y: u16,
    /// Width.
    pub w: u16,
    /// Height.
    pub h: u16,
}

impl Default for Part {
    fn default() -> Part {
        Part::WHOLE
    }
}

impl Part {
    /// The whole output.
    pub const WHOLE: Part = Part {
        x: 0,
        y: 0,
        w: 1000,
        h: 1000,
    };

    /// The part in pixels of an output of `width` by `height`: x, y, width, height; `None`
    /// when nothing of it lies on the output.
    pub fn pixels(self, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
        let side = |from: u16, size: u16, whole: u32| {
            let at = |v: u32| (u64::from(v.min(1000)) * u64::from(whole) / 1000) as u32;
            let (a, b) = (at(from.into()), at(u32::from(from) + u32::from(size)));
            (b > a).then_some((a, b - a))
        };
        let (x, w) = side(self.x, self.w, width)?;
        let (y, h) = side(self.y, self.h, height)?;
        Some((x, y, w, h))
    }
}

/// Where the text of a window comes from.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// The app told its operating tree.
    Told,
    /// The app has none: its picture was read (every node is a line of text).
    Read,
    /// The app has none and this device cannot read pictures.
    Unread,
}

/// What kind of surface it is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A window of an app.
    Window,
    /// The bar.
    Bar,
    /// The desktop with its icons.
    Desktop,
}

/// A text or control.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Node {
    /// What it is, a plain English word (`button`, `text`, `text_field`, `cell`).
    pub role: String,
    /// Its name.
    pub name: String,
    /// Its value: the text of a field, the chosen option. A password field has none, ever.
    pub value: String,
    /// What names it from outside: the column of a cell, the row around a switch.
    pub label: String,
    /// Its explanation or error message.
    pub note: String,
    /// Its states, plain English words (`focused`, `disabled`, `on`, `off`, `open`).
    pub states: Vec<String>,
    /// Where it is: x, y, width, height in pixels of the output.
    pub place: (i32, i32, u32, u32),
}

/// What one window shows.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Window {
    /// What kind of surface it is.
    pub kind: Kind,
    /// The app's id (a hint the app gave itself, not an identity).
    pub app: String,
    /// Its title (data of the app).
    pub title: String,
    /// Where its text comes from.
    pub source: Source,
    /// Its texts and controls in reading order (data of the app).
    pub nodes: Vec<Node>,
}

/// How a look went.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum SeenOutcome {
    /// The windows, the frontmost first.
    Windows(Vec<Window>),
    /// What is there is not the helper's to see (locked, a system dialog, a password).
    Hidden,
    /// There is no window.
    Nothing,
    /// No compositor, or no such output.
    NoDisplay,
    /// Another capture is running.
    Busy,
    /// The look failed.
    Failed,
}

/// Answer to [`Tree`], [`At`] and [`Region`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SeenReply {
    /// The result.
    pub outcome: SeenOutcome,
}

impl Message for Tree {
    const VERSION: u16 = 1;
}
impl Message for At {
    const VERSION: u16 = 1;
}
impl Message for Region {
    const VERSION: u16 = 1;
}
impl Message for SeenReply {
    const VERSION: u16 = 1;
}
impl Call for Tree {
    const SERVICE: &'static str = super::capture::SERVICE;
    const METHOD: &'static str = "tree";
    type Reply = SeenReply;
}
impl Call for At {
    const SERVICE: &'static str = super::capture::SERVICE;
    const METHOD: &'static str = "at";
    type Reply = SeenReply;
}
impl Call for Region {
    const SERVICE: &'static str = super::capture::SERVICE;
    const METHOD: &'static str = "region";
    type Reply = SeenReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn messages_round_trip() {
        let reply = SeenReply {
            outcome: SeenOutcome::Windows(vec![Window {
                kind: Kind::Window,
                app: "org.ultar.editor".into(),
                title: "ملاحظات".into(),
                source: Source::Told,
                nodes: vec![Node {
                    role: "button".into(),
                    name: "حفظ".into(),
                    states: vec!["disabled".into()],
                    place: (-1, 2, 3, 4),
                    ..Node::default()
                }],
            }]),
        };
        let bytes = encode(&reply).unwrap();
        assert_eq!(decode::<SeenReply>(&bytes).unwrap(), reply);
        let at = At {
            point: Some((1, 20, 30)),
        };
        assert_eq!(decode::<At>(&encode(&at).unwrap()).unwrap(), at);
        let region = Region::default();
        assert_eq!(decode::<Region>(&encode(&region).unwrap()).unwrap(), region);
    }

    #[test]
    fn a_part_is_cut_to_the_output() {
        assert_eq!(Part::WHOLE.pixels(1920, 1080), Some((0, 0, 1920, 1080)));
        let part = |x, y, w, h| Part { x, y, w, h }.pixels(1000, 500);
        assert_eq!(part(500, 0, 500, 1000), Some((500, 0, 500, 500)));
        assert_eq!(part(900, 900, 900, 900), Some((900, 450, 100, 50)));
        assert_eq!(part(1000, 0, 10, 10), None);
        assert_eq!(part(0, 0, 0, 10), None);
        assert_eq!(part(u16::MAX, u16::MAX, u16::MAX, u16::MAX), None);
    }
}
