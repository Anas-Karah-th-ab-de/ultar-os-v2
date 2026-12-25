//! Contract of the screenshot service.
//!
//! The shell's screenshot button asks for one output (or the primary one); the service
//! reads its pixels from the compositor (right `ui.capture`) and saves a PNG in the
//! `Pictures` folder of the person in front, owned by that person. The compositor
//! sends nothing while the session is locked: then the answer is `Failed`.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "capture";

/// `capture.screenshot` – save what one output shows.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Screenshot {
    /// Compositor id of the output; `None`: the primary output.
    pub output: Option<u32>,
}

/// How a screenshot went.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum ShotOutcome {
    /// Saved at this path (in the person's `Pictures` folder).
    Saved(String),
    /// Nobody is in front (no folder to save to).
    NoUser,
    /// No such output, or no compositor.
    NoDisplay,
    /// Another screenshot is being taken.
    Busy,
    /// Reading or saving failed (locked session, full disk, …).
    Failed,
}

/// Answer to [`Screenshot`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ScreenshotReply {
    /// The result.
    pub outcome: ShotOutcome,
}

/// `capture.text` – read the text one output shows (through the text recognition service).
/// The compositor blacks out what is not the reader's to see first, as for [`Look`]. Nothing
/// is saved.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Text {
    /// Compositor id of the output; `None`: the primary output.
    pub output: Option<u32>,
}

/// How reading the screen went.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum TextOutcome {
    /// The lines on the screen, from the top down, in the screen's pixels.
    Lines(Vec<super::ocr::TextLine>),
    /// No such output, or no compositor.
    NoDisplay,
    /// The device cannot read text (no recognition service or no models).
    NoReader,
    /// Another capture is running.
    Busy,
    /// Reading failed (locked session, …).
    Failed,
}

/// Answer to [`Text`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct TextReply {
    /// The result.
    pub outcome: TextOutcome,
}

/// `capture.look` – a picture of one output for the helper's model (only the helper calls
/// it). Like `capture.text`, the compositor blacks out what is not the helper's to see
/// (system dialogs, the on-screen keyboard, secure windows, the shell's sheets and
/// notifications); nothing is saved.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Look {
    /// Compositor id of the output; `None`: the primary output.
    pub output: Option<u32>,
}

/// Largest picture of [`Look`], in bytes (it travels on the bus and on to the model).
pub const MAX_LOOK: usize = 512 * 1024;

/// How taking the picture went.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum LookOutcome {
    /// A JPEG of at most [`MAX_LOOK`] bytes.
    Jpeg(Vec<u8>),
    /// No such output, or no compositor.
    NoDisplay,
    /// Another capture is running.
    Busy,
    /// Reading failed (locked session, …).
    Failed,
}

/// Answer to [`Look`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct LookReply {
    /// The result.
    pub outcome: LookOutcome,
}

/// `capture.focus` – which window the person works in: the plan's `sight.focus` (OFFEN-PLAN
/// 5.2a; only the helper calls it, after the person agreed to a look). The compositor names no
/// window whose pixels it would black out for [`Look`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Focus {}

/// Answer to [`Focus`]; both empty when there is no such window or it is not to be seen.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct FocusReply {
    /// The app's id (a hint the app gave itself, not an identity).
    pub app: String,
    /// The window's title (data of the app).
    pub title: String,
}

impl Message for Focus {
    const VERSION: u16 = 1;
}
impl Message for FocusReply {
    const VERSION: u16 = 1;
}
impl Call for Focus {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "focus";
    type Reply = FocusReply;
}

impl Message for Look {
    const VERSION: u16 = 1;
}
impl Message for LookReply {
    const VERSION: u16 = 1;
}
impl Call for Look {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "look";
    type Reply = LookReply;
}

impl Message for Text {
    const VERSION: u16 = 1;
}
impl Message for TextReply {
    const VERSION: u16 = 1;
}
impl Call for Text {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "text";
    type Reply = TextReply;
}

impl Message for Screenshot {
    const VERSION: u16 = 1;
}
impl Message for ScreenshotReply {
    const VERSION: u16 = 1;
}
impl Call for Screenshot {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "screenshot";
    type Reply = ScreenshotReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn messages_round_trip() {
        let r = ScreenshotReply {
            outcome: ShotOutcome::Saved("/home/amal/Pictures/a.png".into()),
        };
        assert_eq!(decode::<ScreenshotReply>(&encode(&r).unwrap()).unwrap(), r);
        let l = LookReply {
            outcome: LookOutcome::Jpeg(vec![0xff, 0xd8]),
        };
        assert_eq!(decode::<LookReply>(&encode(&l).unwrap()).unwrap(), l);
        let s = Screenshot { output: Some(2) };
        assert_eq!(decode::<Screenshot>(&encode(&s).unwrap()).unwrap(), s);
    }
}
