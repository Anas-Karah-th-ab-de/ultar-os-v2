//! A drawing (SVG) painted in a process apart (`ultar-apart`). A few lines can ask for work that
//! takes minutes – a blur over the whole picture, laid on a thousand parts –, and nothing in
//! the painter looks at the time. So the program starts itself once more as a helper without
//! rights, which paints one drawing: it is ended at once when the person goes on to another
//! picture or closes the window, and after [`Painter::MOST`] in any case.

use crate::decode::Picture;
use crate::place::ReadError;
use crate::svg;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ultar_apart::{Helper, Limits, Lost};

/// The argument by which the program knows that it is the helper.
pub const FLAG: &str = "--paint-drawing";
/// Address space of the helper: its canvases, its stacks and the program itself.
const SPACE: u64 = 1 << 30;
/// Longest answer: what went well, the size and the pixels of the largest canvas.
const MOST_ANSWER: usize = 9 + (svg::DRAWN_EDGE as usize * svg::DRAWN_EDGE as usize) * 4;
/// The reasons an answer may give, by their number less one.
const REASONS: [ReadError; 3] = [
    ReadError::Unsupported,
    ReadError::TooLarge,
    ReadError::Damaged,
];

/// The picture (or why there is none) as an answer.
fn pack(painted: Result<Picture, ReadError>) -> Vec<u8> {
    match painted {
        Ok(p) => {
            let mut out = vec![0];
            out.extend(p.width.to_le_bytes());
            out.extend(p.height.to_le_bytes());
            out.extend_from_slice(&p.rgba());
            out
        }
        Err(e) => {
            let reason = REASONS.iter().position(|r| *r == e);
            vec![reason.map_or(REASONS.len(), |i| i + 1) as u8]
        }
    }
}

/// The answer read back; what is none counts as a damaged drawing.
fn unpack(answer: &[u8]) -> Result<Picture, ReadError> {
    let Some((0, rest)) = answer.split_first() else {
        let reason = answer.first().and_then(|n| usize::from(*n).checked_sub(1));
        let reason = reason.and_then(|i| REASONS.get(i)).copied();
        return Err(reason.unwrap_or(ReadError::Damaged));
    };
    let number = |at: usize| {
        let bytes = rest.get(at..at + 4)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    let (Some(width), Some(height)) = (number(0), number(4)) else {
        return Err(ReadError::Damaged);
    };
    Picture::new(width, height, rest[8..].to_vec()).ok_or(ReadError::Damaged)
}

/// The helper: what the program does when it was started with [`FLAG`].
pub fn serve() -> ExitCode {
    let limits = Limits {
        question: svg::MAX_DRAWING,
        space: SPACE,
        time: Painter::MOST + Duration::from_secs(5),
    };
    ultar_apart::serve(&limits, |bytes| pack(svg::decode(bytes)))
}

/// Who paints the drawings of a window.
#[derive(Clone, Debug)]
pub struct Painter {
    helper: Option<PathBuf>,
    most: Duration,
}

impl Default for Painter {
    /// The reading thread itself: as long as it takes, and not to be stopped.
    fn default() -> Painter {
        Painter {
            helper: None,
            most: Painter::MOST,
        }
    }
}

impl Painter {
    /// Longest painting of one drawing.
    pub const MOST: Duration = Duration::from_secs(20);

    /// A helper process of `program`, which calls [`serve`] when it is started with [`FLAG`].
    pub fn apart(program: PathBuf) -> Painter {
        Painter {
            helper: Some(program),
            ..Painter::default()
        }
    }

    /// The same painter with another longest time (tests).
    pub fn at_most(mut self, most: Duration) -> Painter {
        self.most = most;
        self
    }

    /// Paints the drawing in `bytes` until `stop` is set.
    pub fn paint(&self, bytes: &[u8], stop: &AtomicBool) -> Result<Picture, ReadError> {
        if bytes.len() > svg::MAX_DRAWING {
            return Err(ReadError::TooLarge);
        }
        let started = self.helper.as_ref().map(|p| Helper::start(p, FLAG));
        // (a system that starts no second process: painted here)
        let Some(Ok(mut helper)) = started else {
            return svg::decode(bytes);
        };
        let stop = || stop.load(Ordering::Relaxed);
        match helper.ask(bytes, MOST_ANSWER, self.most, &stop) {
            Ok(answer) => unpack(&answer),
            Err(Lost::Slow) => Err(ReadError::Endless),
            Err(Lost::Stopped) => Err(ReadError::Stopped),
            Err(Lost::Start | Lost::Broken) => Err(ReadError::Damaged),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_and_a_reason_go_over_and_nonsense_is_a_damaged_drawing() {
        let p = Picture::new(2, 1, (0..8).collect()).unwrap();
        assert_eq!(unpack(&pack(Ok(p.clone()))), Ok(p));
        for e in REASONS {
            assert_eq!(unpack(&pack(Err(e))), Err(e));
        }
        for bad in [&[][..], &[9], &[0], &[0, 1, 0, 0, 0, 1, 0, 0, 0], &[0; 13]] {
            assert_eq!(unpack(bad), Err(ReadError::Damaged), "{bad:?}");
        }
    }
}
