//! The stream protocol between the camera service and whoever reads its pictures.
//!
//! ```text
//! app     → service   "UCAM" 1 <mode> <camera> <count>   hello (8 bytes); mode 0: small, 1: full;
//!                                                        camera 0: the first; count 1: tell how
//!                                                        many cameras there are
//! service → app       "UCAM" 1 <status> <cameras> 0      answer (8 bytes); status not 0: closed
//!                                                        after it; cameras: 0 unless asked for
//! service → app       <length, u32 LE> <JPEG>            one picture, at the pace of the camera
//! service → app       0 0 0 0 <0x80 + cameras>           so many cameras now (only when asked)
//! service → app       0 0 0 0 <status>                   the end, then closed
//! ```
//!
//! The app sends nothing after its hello; closing the socket ends the stream. A reader
//! that falls behind loses pictures, never the newest one. Statuses: [`Status`]. A reader that
//! knows one camera only (the Android library) leaves the last two bytes of its hello at 0 and
//! gets exactly the bytes of before.

use std::io::{self, Read, Write};

/// First bytes of a hello and of its answer.
pub const MAGIC: [u8; 4] = *b"UCAM";
/// Version of the protocol.
pub const VERSION: u8 = 1;
/// Length of a hello and of its answer.
pub const HEAD: usize = 8;
/// Largest picture.
pub const MAX_FRAME: usize = 4 << 20;
/// Name of the socket in the service's directory.
pub const SOCKET: &str = "camera.sock";
/// Most cameras a reader can choose from.
pub const MAX_CAMERAS: u8 = 4;
/// Above every status: the byte after an empty picture tells the number of cameras.
const CAMERAS: u8 = 0x80;

/// Which picture the app wants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// The small picture (320×240 on the Ultar kernel): a preview.
    Small,
    /// The full picture (up to 1280×720 on the Ultar kernel): a photo.
    Full,
}

/// What an app asks for in its hello.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ask {
    /// The size of the pictures.
    pub mode: Mode,
    /// Which camera: 0 is the first, always below [`MAX_CAMERAS`].
    pub camera: u8,
    /// The answer tells how many cameras there are, and the stream when that changes.
    pub count: bool,
}

impl From<Mode> for Ask {
    /// The first camera, without its number.
    fn from(mode: Mode) -> Ask {
        Ask {
            mode,
            camera: 0,
            count: false,
        }
    }
}

/// The service's answer to a hello.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Answer {
    /// Whether pictures follow.
    pub status: Status,
    /// How many cameras there are (0: not asked for).
    pub cameras: u8,
}

/// What the service says in its answer and at the end of a stream.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// Pictures follow.
    Ok,
    /// The person does not allow this app the camera (or took it back).
    Denied,
    /// Somebody else uses the camera (the camera app, a video call, another size).
    Busy,
    /// The device has no camera (or it left).
    NoCamera,
    /// The camera does not answer.
    Failed,
}

impl Status {
    /// The byte on the wire.
    pub const fn byte(self) -> u8 {
        match self {
            Status::Ok => 0,
            Status::Denied => 1,
            Status::Busy => 2,
            Status::NoCamera => 3,
            Status::Failed => 4,
        }
    }

    /// The status of a byte on the wire.
    pub const fn from_byte(byte: u8) -> Option<Status> {
        Some(match byte {
            0 => Status::Ok,
            1 => Status::Denied,
            2 => Status::Busy,
            3 => Status::NoCamera,
            4 => Status::Failed,
            _ => return None,
        })
    }

    /// The word of the log.
    pub const fn word(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Denied => "denied",
            Status::Busy => "busy",
            Status::NoCamera => "no_camera",
            Status::Failed => "failed",
        }
    }
}

fn head(byte: u8, more: [u8; 2]) -> [u8; HEAD] {
    let [a, b, c, d] = MAGIC;
    [a, b, c, d, VERSION, byte, more[0], more[1]]
}

fn head_bytes(bytes: &[u8; HEAD]) -> Option<[u8; 3]> {
    let ok = bytes[..4] == MAGIC && bytes[4] == VERSION;
    ok.then_some([bytes[5], bytes[6], bytes[7]])
}

/// The hello of an app.
pub fn hello(ask: impl Into<Ask>) -> [u8; HEAD] {
    let ask = ask.into();
    let mode = match ask.mode {
        Mode::Small => 0,
        Mode::Full => 1,
    };
    head(mode, [ask.camera, u8::from(ask.count)])
}

/// Reads a hello (`None`: not one).
pub fn parse_hello(bytes: &[u8; HEAD]) -> Option<Ask> {
    let [mode, camera, count] = head_bytes(bytes)?;
    let mode = match mode {
        0 => Mode::Small,
        1 => Mode::Full,
        _ => return None,
    };
    let count = match count {
        0 => false,
        1 => true,
        _ => return None,
    };
    (camera < MAX_CAMERAS).then_some(Ask {
        mode,
        camera,
        count,
    })
}

/// The service's answer to a hello; `cameras`: 0 unless the hello asked for the number.
pub fn answer(status: Status, cameras: u8) -> [u8; HEAD] {
    head(status.byte(), [cameras.min(MAX_CAMERAS), 0])
}

/// Reads an answer (`None`: not one).
pub fn parse_answer(bytes: &[u8; HEAD]) -> Option<Answer> {
    let [status, cameras, rest] = head_bytes(bytes)?;
    let status = Status::from_byte(status)?;
    (cameras <= MAX_CAMERAS && rest == 0).then_some(Answer { status, cameras })
}

/// The length before a picture (`None`: no picture, or larger than [`MAX_FRAME`]).
pub fn frame_head(len: usize) -> Option<[u8; 4]> {
    let fits = (1..=MAX_FRAME).contains(&len);
    fits.then(|| u32::try_from(len).ok().map(u32::to_le_bytes))
        .flatten()
}

/// The end of a stream.
pub fn end(status: Status) -> [u8; 5] {
    [0, 0, 0, 0, status.byte()]
}

/// Tells a reader that asked for it how many cameras there are now.
pub fn cameras(count: u8) -> [u8; 5] {
    [0, 0, 0, 0, CAMERAS | count.min(MAX_CAMERAS)]
}

/// What a reader finds next in a stream.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Item {
    /// A picture (a complete JPEG).
    Picture(Vec<u8>),
    /// So many cameras are there now.
    Cameras(u8),
    /// The service ended the stream.
    End(Status),
}

/// Sends the hello on `stream` and reads the answer (blocking).
pub fn greet<S: Read + Write>(stream: &mut S, ask: impl Into<Ask>) -> io::Result<Answer> {
    stream.write_all(&hello(ask))?;
    let mut bytes = [0u8; HEAD];
    stream.read_exact(&mut bytes)?;
    parse_answer(&bytes).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))
}

/// Reads the next picture or the end from `stream` (blocking). Anything that is not the
/// protocol is an error: a reader never hands on a part.
pub fn next<S: Read>(stream: &mut S) -> io::Result<Item> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let mut len = [0u8; 4];
    stream.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 {
        let mut said = [0u8; 1];
        stream.read_exact(&mut said)?;
        let count = said[0] & !CAMERAS;
        return match said[0] {
            s if s & CAMERAS == 0 => Status::from_byte(s).map(Item::End).ok_or_else(bad),
            _ if count <= MAX_CAMERAS => Ok(Item::Cameras(count)),
            _ => Err(bad()),
        };
    }
    if len > MAX_FRAME {
        return Err(bad());
    }
    let mut picture = vec![0u8; len];
    stream.read_exact(&mut picture)?;
    Ok(Item::Picture(picture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bytes_on_the_wire_are_fixed() {
        // the same bytes are written in tools/foreign/android-ultar (UltarCamera.java, check.py)
        assert_eq!(hello(Mode::Small), *b"UCAM\x01\x00\x00\x00");
        assert_eq!(hello(Mode::Full), *b"UCAM\x01\x01\x00\x00");
        assert_eq!(answer(Status::Ok, 0), *b"UCAM\x01\x00\x00\x00");
        assert_eq!(answer(Status::Busy, 0), *b"UCAM\x01\x02\x00\x00");
        let second = Ask {
            mode: Mode::Full,
            camera: 1,
            count: true,
        };
        assert_eq!(hello(second), *b"UCAM\x01\x01\x01\x01");
        assert_eq!(answer(Status::Ok, 2), *b"UCAM\x01\x00\x02\x00");
        assert_eq!(cameras(2), [0, 0, 0, 0, 0x82]);
        assert_eq!(frame_head(0x0001_0203), Some([3, 2, 1, 0]));
        assert_eq!(end(Status::Denied), [0, 0, 0, 0, 1]);
    }

    #[test]
    fn hello_and_answer_are_read_strictly() {
        for mode in [Mode::Small, Mode::Full] {
            assert_eq!(parse_hello(&hello(mode)), Some(Ask::from(mode)));
            for camera in 0..MAX_CAMERAS {
                let ask = Ask {
                    mode,
                    camera,
                    count: true,
                };
                assert_eq!(parse_hello(&hello(ask)), Some(ask));
            }
        }
        for status in [
            Status::Ok,
            Status::Denied,
            Status::Busy,
            Status::NoCamera,
            Status::Failed,
        ] {
            for cameras in 0..=MAX_CAMERAS {
                let said = Answer { status, cameras };
                assert_eq!(parse_answer(&answer(status, cameras)), Some(said));
            }
            assert_eq!(Status::from_byte(status.byte()), Some(status));
        }
        for bad in [
            *b"UCAN\x01\x00\x00\x00",
            *b"UCAM\x02\x00\x00\x00",
            *b"UCAM\x01\x02\x00\x00",
            *b"UCAM\x01\x00\x04\x00",
            *b"UCAM\x01\x00\x00\x02",
            [0; HEAD],
        ] {
            assert_eq!(parse_hello(&bad), None, "{bad:?}");
        }
        assert_eq!(parse_answer(b"UCAM\x01\x05\x00\x00"), None);
        assert_eq!(parse_answer(b"UCAM\x01\x00\x05\x00"), None);
        assert_eq!(parse_answer(b"UCAM\x01\x00\x00\x01"), None);
        assert_eq!(Status::from_byte(9), None);
    }

    #[test]
    fn a_picture_has_a_length_that_fits() {
        assert_eq!(frame_head(0), None);
        assert_eq!(frame_head(MAX_FRAME + 1), None);
        assert!(frame_head(MAX_FRAME).is_some());
    }

    #[test]
    fn a_reader_takes_pictures_and_the_end_and_nothing_else() {
        let mut wire = Vec::new();
        wire.extend_from_slice(&frame_head(3).unwrap());
        wire.extend_from_slice(b"abc");
        wire.extend_from_slice(&cameras(2));
        wire.extend_from_slice(&end(Status::Denied));
        let mut stream = wire.as_slice();
        assert_eq!(next(&mut stream).unwrap(), Item::Picture(b"abc".to_vec()));
        assert_eq!(next(&mut stream).unwrap(), Item::Cameras(2));
        assert_eq!(next(&mut stream).unwrap(), Item::End(Status::Denied));
        assert!(next(&mut stream).is_err(), "nothing after the end");
        // a length beyond the limit, an unknown status, a picture cut short
        let too_long = u32::try_from(MAX_FRAME + 1).unwrap().to_le_bytes();
        assert!(next(&mut too_long.as_slice()).is_err());
        assert!(next(&mut [0u8, 0, 0, 0, 9].as_slice()).is_err());
        assert!(next(&mut [0u8, 0, 0, 0, 0x85].as_slice()).is_err());
        assert!(next(&mut [5u8, 0, 0, 0, 1, 2].as_slice()).is_err());
    }
}
