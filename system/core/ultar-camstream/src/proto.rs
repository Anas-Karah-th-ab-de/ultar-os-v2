//! The stream protocol between the camera service and whoever reads its pictures.
//!
//! ```text
//! app     → service   "UCAM" 1 <mode> 0 0             hello (8 bytes); mode 0: small, 1: full
//! service → app       "UCAM" 1 <status> 0 0           answer (8 bytes); not 0: closed after it
//! service → app       <length, u32 LE> <JPEG>         one picture, at the pace of the camera
//! service → app       0 0 0 0 <status>                the end, then closed
//! ```
//!
//! The app sends nothing after its hello; closing the socket ends the stream. A reader
//! that falls behind loses pictures, never the newest one. Statuses: [`Status`].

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

/// Which picture the app wants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// The small picture (320×240 on the Ultar kernel): a preview.
    Small,
    /// The full picture (up to 1280×720 on the Ultar kernel): a photo.
    Full,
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

fn head(byte: u8) -> [u8; HEAD] {
    let [a, b, c, d] = MAGIC;
    [a, b, c, d, VERSION, byte, 0, 0]
}

fn head_byte(bytes: &[u8; HEAD]) -> Option<u8> {
    let ok = bytes[..4] == MAGIC && bytes[4] == VERSION && bytes[6..] == [0, 0];
    ok.then_some(bytes[5])
}

/// The hello of an app.
pub fn hello(mode: Mode) -> [u8; HEAD] {
    head(match mode {
        Mode::Small => 0,
        Mode::Full => 1,
    })
}

/// Reads a hello (`None`: not one).
pub fn parse_hello(bytes: &[u8; HEAD]) -> Option<Mode> {
    match head_byte(bytes)? {
        0 => Some(Mode::Small),
        1 => Some(Mode::Full),
        _ => None,
    }
}

/// The service's answer to a hello.
pub fn answer(status: Status) -> [u8; HEAD] {
    head(status.byte())
}

/// Reads an answer (`None`: not one).
pub fn parse_answer(bytes: &[u8; HEAD]) -> Option<Status> {
    Status::from_byte(head_byte(bytes)?)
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

/// What a reader finds next in a stream.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Item {
    /// A picture (a complete JPEG).
    Picture(Vec<u8>),
    /// The service ended the stream.
    End(Status),
}

/// Sends the hello on `stream` and reads the answer (blocking).
pub fn greet<S: Read + Write>(stream: &mut S, mode: Mode) -> io::Result<Status> {
    stream.write_all(&hello(mode))?;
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
        let mut status = [0u8; 1];
        stream.read_exact(&mut status)?;
        return Status::from_byte(status[0]).map(Item::End).ok_or_else(bad);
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
        assert_eq!(answer(Status::Ok), *b"UCAM\x01\x00\x00\x00");
        assert_eq!(answer(Status::Busy), *b"UCAM\x01\x02\x00\x00");
        assert_eq!(frame_head(0x0001_0203), Some([3, 2, 1, 0]));
        assert_eq!(end(Status::Denied), [0, 0, 0, 0, 1]);
    }

    #[test]
    fn hello_and_answer_are_read_strictly() {
        for mode in [Mode::Small, Mode::Full] {
            assert_eq!(parse_hello(&hello(mode)), Some(mode));
        }
        for status in [
            Status::Ok,
            Status::Denied,
            Status::Busy,
            Status::NoCamera,
            Status::Failed,
        ] {
            assert_eq!(parse_answer(&answer(status)), Some(status));
            assert_eq!(Status::from_byte(status.byte()), Some(status));
        }
        for bad in [
            *b"UCAN\x01\x00\x00\x00",
            *b"UCAM\x02\x00\x00\x00",
            *b"UCAM\x01\x02\x00\x00",
            *b"UCAM\x01\x00\x01\x00",
            *b"UCAM\x01\x00\x00\x01",
            [0; HEAD],
        ] {
            assert_eq!(parse_hello(&bad), None, "{bad:?}");
        }
        assert_eq!(parse_answer(b"UCAM\x01\x05\x00\x00"), None);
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
        wire.extend_from_slice(&end(Status::Denied));
        let mut stream = wire.as_slice();
        assert_eq!(next(&mut stream).unwrap(), Item::Picture(b"abc".to_vec()));
        assert_eq!(next(&mut stream).unwrap(), Item::End(Status::Denied));
        assert!(next(&mut stream).is_err(), "nothing after the end");
        // a length beyond the limit, an unknown status, a picture cut short
        let too_long = u32::try_from(MAX_FRAME + 1).unwrap().to_le_bytes();
        assert!(next(&mut too_long.as_slice()).is_err());
        assert!(next(&mut [0u8, 0, 0, 0, 9].as_slice()).is_err());
        assert!(next(&mut [5u8, 0, 0, 0, 1, 2].as_slice()).is_err());
    }
}
