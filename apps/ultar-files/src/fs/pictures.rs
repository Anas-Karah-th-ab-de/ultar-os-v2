//! Pictures for thumbnails, the quick look and "Scan text", read in a process apart
//! (`ultar-apart`): a file that breaks its decoder, takes its memory or never ends costs its own
//! picture, never the window. The program starts itself once more as a helper without rights; one
//! helper reads the pictures of a folder one after the other, and a new one goes on after a file
//! that ended it.

use super::thumb::{self, Picture, ThumbError};
use super::{Fs, FsError, Loc};
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::OnceLock;
use std::time::Duration;
use ultar_apart::{Helper, Limits, Lost};

/// The argument by which the program knows that it is the helper.
pub const FLAG: &str = "--read-picture";
/// Longest work on one picture.
const MOST: Duration = Duration::from_secs(10);
/// Address space of the helper: the largest picture at its full size, twice, and the program.
const SPACE: u64 = 1 << 30;
/// The reasons an answer may give, by their number less one.
const REASONS: [ThumbError; 3] = [
    ThumbError::Unsupported,
    ThumbError::TooLarge,
    ThumbError::Damaged,
];

static PROGRAM: OnceLock<PathBuf> = OnceLock::new();

/// From now on pictures are read by helpers of `program`, which calls [`serve`] when it is started
/// with [`FLAG`]; without this they are read where they are asked for (tests).
pub fn read_apart(program: PathBuf) {
    let _ = PROGRAM.set(program);
}

/// The helper: what the program does when it was started with [`FLAG`]. A question is the longest
/// edge wanted and the file.
pub fn serve() -> ExitCode {
    let limits = Limits {
        question: 4 + thumb::MAX_FILE as usize,
        space: SPACE,
        time: MOST + Duration::from_secs(5),
    };
    ultar_apart::serve(&limits, |question| {
        let Some((edge, file)) = question.split_first_chunk() else {
            return Vec::new();
        };
        pack(thumb::from_bytes(file, u32::from_le_bytes(*edge)))
    })
}

/// The picture (or why there is none) as an answer.
fn pack(picture: Result<Picture, ThumbError>) -> Vec<u8> {
    match picture {
        Ok(p) => {
            let size = [p.width.to_le_bytes(), p.height.to_le_bytes()].concat();
            [&[0][..], &size, &p.rgba].concat()
        }
        Err(e) => {
            let reason = REASONS.iter().position(|r| *r == e);
            vec![reason.map_or(REASONS.len(), |i| i + 1) as u8]
        }
    }
}

/// The answer read back, a picture of at most `edge` pixels; nonsense is a damaged file.
fn unpack(answer: &[u8], edge: u32) -> Result<Picture, ThumbError> {
    let Some((0, rest)) = answer.split_first() else {
        let reason = answer.first().and_then(|n| usize::from(*n).checked_sub(1));
        let reason = reason.and_then(|i| REASONS.get(i)).copied();
        return Err(reason.unwrap_or(ThumbError::Damaged));
    };
    let number = |at: usize| {
        let bytes = rest.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_le_bytes(bytes)).filter(|n| (1..=edge).contains(n))
    };
    let (Some(width), Some(height)) = (number(0), number(4)) else {
        return Err(ThumbError::Damaged);
    };
    thumb::picture(width, height, rest[8..].to_vec())
}

/// Reads pictures one after the other.
#[derive(Default)]
pub struct Pictures {
    helper: Option<Helper>,
}

impl Pictures {
    /// The picture file `loc`, its longer edge at most `edge`.
    pub fn at(&mut self, fs: &Fs, loc: &Loc, edge: u32) -> Result<Picture, ThumbError> {
        let file = fs.open_read(loc).map_err(ThumbError::Fs)?;
        let mut question = edge.to_le_bytes().to_vec();
        file.take(thumb::MAX_FILE + 1)
            .read_to_end(&mut question)
            .map_err(|e| ThumbError::Fs(FsError::from_io(&e)))?;
        if question.len() as u64 > 4 + thumb::MAX_FILE {
            return Err(ThumbError::TooLarge);
        }
        let Some(helper) = self.helper() else {
            return thumb::from_bytes(&question[4..], edge);
        };
        let most = 9 + edge as usize * edge as usize * 4;
        let answer = helper.ask(&question, most, MOST, &|| false);
        match answer {
            Ok(answer) => unpack(&answer, edge),
            Err(lost) => {
                self.helper = None;
                Err(match lost {
                    Lost::Slow => ThumbError::TooLarge,
                    _ => ThumbError::Damaged,
                })
            }
        }
    }

    /// The helper, started when there is none; `None`: pictures are read here.
    fn helper(&mut self) -> Option<&mut Helper> {
        if self.helper.is_none() {
            // (a system that starts no second process shows pictures all the same)
            self.helper = Helper::start(PROGRAM.get()?, FLAG).ok();
        }
        self.helper.as_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_and_a_reason_go_over_and_nonsense_is_a_damaged_file() {
        let p = thumb::picture(2, 1, (0..8).collect()).unwrap();
        assert_eq!(unpack(&pack(Ok(p.clone())), 2), Ok(p.clone()));
        assert_eq!(unpack(&pack(Ok(p)), 1), Err(ThumbError::Damaged), "larger");
        for e in REASONS {
            assert_eq!(unpack(&pack(Err(e)), 9), Err(e));
        }
        for bad in [&[][..], &[9], &[0], &[0, 1, 0, 0, 0, 1, 0, 0, 0], &[0; 13]] {
            let read = unpack(bad, 9);
            assert_eq!(read, Err(ThumbError::Damaged), "{bad:?}");
        }
    }
}
