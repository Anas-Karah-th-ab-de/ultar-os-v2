//! What the RAR unpacker (`ultar-unrar`, a process of its own without rights) and Files say to
//! each other over the one socket between them. Files never trusts a frame: every length is
//! bounded before anything is read into memory, and a name is only bytes – Files takes it apart
//! with its own checked walk (`fs::archive::parts_of`) like the name of any other archive entry.
//!
//! Order on the socket: Files writes the password (`u16` length, then the bytes; length 0 = none);
//! the unpacker answers with frames until [`Frame::Done`] or [`Frame::Fail`], then ends.
//!
//! | Tag | Frame | Body (little-endian) |
//! |---|---|---|
//! | `H` | [`Frame::Entry`] | kind `u8`, size `u64`, packed size `u64`, [`Written`] (kind `u8`, `i64`), name length `u16`, name |
//! | `D` | [`Frame::Data`] | length `u32` (at most [`MAX_DATA`]), bytes |
//! | `E` | [`Frame::End`] | – (the entry's data was complete and its checksum right) |
//! | `X` | [`Frame::Fail`] | reason `u8` |
//! | `Z` | [`Frame::Done`] | – |

use std::io::{self, Read, Write};

/// Longest entry name a frame may carry (bytes).
pub const MAX_NAME: usize = 4096;
/// Largest data frame (bytes).
pub const MAX_DATA: usize = 1 << 20;
/// Longest password Files hands over (bytes).
pub const MAX_PASSWORD: usize = 512;

/// What an entry of the archive is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A file; its data frames follow, then [`Frame::End`].
    File,
    /// A folder.
    Folder,
    /// A link (symbolic, hard, junction): never made, only reported.
    Link,
    /// A file that needs a password (shown in a look into the archive).
    Locked,
}

/// When an entry was last written, as the archive says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    /// Not said.
    Unknown,
    /// Seconds since 1970.
    At(i64),
    /// The same by the clock of the computer it was packed on.
    Clock(i64),
    /// A date (upper half) and time as DOS wrote them, by that clock.
    Dos(u32),
}

/// Why the unpacker stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Not a RAR archive, or a damaged one (a checksum did not match).
    Damaged,
    /// The archive (or its list of names) needs a password.
    NeedPassword,
    /// The password is wrong.
    BadPassword,
    /// A part the unpacker cannot read (old format, a missing volume, …).
    Unsupported,
    /// An entry asks for more memory than the unpacker may take.
    TooLarge,
    /// Reading or writing failed.
    Io,
}

/// One frame from the unpacker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Frame {
    /// The next entry.
    Entry {
        /// What it is.
        kind: Kind,
        /// Unpacked size (bytes).
        size: u64,
        /// Size in the archive (bytes), for the progress.
        packed: u64,
        /// Its date.
        written: Written,
        /// Its path inside the archive, as the archive says (`/`-separated).
        name: Vec<u8>,
    },
    /// The next bytes of the current file.
    Data(Vec<u8>),
    /// The current file is complete.
    End,
    /// The unpacker stopped.
    Fail(Failure),
    /// Everything was sent.
    Done,
}

impl Kind {
    fn code(self) -> u8 {
        match self {
            Kind::File => 0,
            Kind::Folder => 1,
            Kind::Link => 2,
            Kind::Locked => 3,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => Kind::File,
            1 => Kind::Folder,
            2 => Kind::Link,
            3 => Kind::Locked,
            _ => return None,
        })
    }
}

impl Written {
    fn code(self) -> (u8, i64) {
        match self {
            Written::Unknown => (0, 0),
            Written::At(seconds) => (1, seconds),
            Written::Clock(seconds) => (2, seconds),
            Written::Dos(stamp) => (3, i64::from(stamp)),
        }
    }

    fn from_code(code: u8, at: i64) -> Option<Self> {
        Some(match code {
            0 => Written::Unknown,
            1 => Written::At(at),
            2 => Written::Clock(at),
            3 => Written::Dos(u32::try_from(at).ok()?),
            _ => return None,
        })
    }
}

impl Failure {
    fn code(self) -> u8 {
        match self {
            Failure::Damaged => 0,
            Failure::NeedPassword => 1,
            Failure::BadPassword => 2,
            Failure::Unsupported => 3,
            Failure::TooLarge => 4,
            Failure::Io => 5,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => Failure::Damaged,
            1 => Failure::NeedPassword,
            2 => Failure::BadPassword,
            3 => Failure::Unsupported,
            4 => Failure::TooLarge,
            5 => Failure::Io,
            _ => return None,
        })
    }
}

fn bad(what: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

/// Writes one frame. A name longer than [`MAX_NAME`] or data longer than [`MAX_DATA`] is refused
/// (the unpacker splits data itself, see [`write_data`]).
pub fn write_frame(w: &mut dyn Write, frame: &Frame) -> io::Result<()> {
    match frame {
        Frame::Entry {
            kind,
            size,
            packed,
            written,
            name,
        } => {
            if name.len() > MAX_NAME {
                return Err(bad("name too long"));
            }
            let mut head = Vec::with_capacity(29 + name.len());
            head.push(b'H');
            head.push(kind.code());
            head.extend_from_slice(&size.to_le_bytes());
            head.extend_from_slice(&packed.to_le_bytes());
            let (code, at) = written.code();
            head.push(code);
            head.extend_from_slice(&at.to_le_bytes());
            head.extend_from_slice(&(name.len() as u16).to_le_bytes());
            head.extend_from_slice(name);
            w.write_all(&head)
        }
        Frame::Data(bytes) => write_data(w, bytes),
        Frame::End => w.write_all(b"E"),
        Frame::Fail(why) => w.write_all(&[b'X', why.code()]),
        Frame::Done => w.write_all(b"Z"),
    }
}

/// Writes `bytes` as data frames of at most [`MAX_DATA`] bytes each.
pub fn write_data(w: &mut dyn Write, bytes: &[u8]) -> io::Result<()> {
    for chunk in bytes.chunks(MAX_DATA) {
        w.write_all(b"D")?;
        w.write_all(&(chunk.len() as u32).to_le_bytes())?;
        w.write_all(chunk)?;
    }
    Ok(())
}

fn byte(r: &mut dyn Read) -> io::Result<u8> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

fn u16_of(r: &mut dyn Read) -> io::Result<u16> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)?;
    Ok(u16::from_le_bytes(b))
}

fn u32_of(r: &mut dyn Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn u64_of(r: &mut dyn Read) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

/// Reads one frame; anything out of bounds or unknown is an error (the unpacker is then ended).
pub fn read_frame(r: &mut dyn Read) -> io::Result<Frame> {
    Ok(match byte(r)? {
        b'H' => {
            let kind = Kind::from_code(byte(r)?).ok_or_else(|| bad("entry kind"))?;
            let size = u64_of(r)?;
            let packed = u64_of(r)?;
            let code = byte(r)?;
            let at = u64_of(r)?.cast_signed();
            let written = Written::from_code(code, at).ok_or_else(|| bad("date"))?;
            let len = usize::from(u16_of(r)?);
            if len > MAX_NAME {
                return Err(bad("name too long"));
            }
            let mut name = vec![0u8; len];
            r.read_exact(&mut name)?;
            Frame::Entry {
                kind,
                size,
                packed,
                written,
                name,
            }
        }
        b'D' => {
            let len = u32_of(r)? as usize;
            if len > MAX_DATA {
                return Err(bad("data frame too large"));
            }
            let mut bytes = vec![0u8; len];
            r.read_exact(&mut bytes)?;
            Frame::Data(bytes)
        }
        b'E' => Frame::End,
        b'X' => Frame::Fail(Failure::from_code(byte(r)?).ok_or_else(|| bad("failure"))?),
        b'Z' => Frame::Done,
        _ => return Err(bad("unknown frame")),
    })
}

/// Writes the password Files hands over (none: length 0).
pub fn write_password(w: &mut dyn Write, password: Option<&str>) -> io::Result<()> {
    let bytes = password.unwrap_or("").as_bytes();
    if bytes.len() > MAX_PASSWORD {
        return Err(bad("password too long"));
    }
    w.write_all(&(bytes.len() as u16).to_le_bytes())?;
    w.write_all(bytes)?;
    w.flush()
}

/// Reads the password Files handed over.
pub fn read_password(r: &mut dyn Read) -> io::Result<Option<String>> {
    let len = usize::from(u16_of(r)?);
    if len > MAX_PASSWORD {
        return Err(bad("password too long"));
    }
    let mut bytes = vec![0u8; len];
    r.read_exact(&mut bytes)?;
    let text = String::from_utf8(bytes).map_err(|_| bad("password not UTF-8"))?;
    Ok((!text.is_empty()).then_some(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_come_back_as_written() {
        let frames = [
            Frame::Entry {
                kind: Kind::File,
                size: 7,
                packed: 5,
                written: Written::At(-7),
                name: "a/ب.txt".as_bytes().to_vec(),
            },
            Frame::Data(b"1234567".to_vec()),
            Frame::End,
            Frame::Entry {
                kind: Kind::Link,
                size: 0,
                packed: 0,
                written: Written::Dos(u32::MAX),
                name: b"l".to_vec(),
            },
            Frame::Entry {
                kind: Kind::Folder,
                size: 0,
                packed: 0,
                written: Written::Unknown,
                name: b"o".to_vec(),
            },
            Frame::Fail(Failure::BadPassword),
            Frame::Done,
        ];
        let mut wire = Vec::new();
        for f in &frames {
            write_frame(&mut wire, f).unwrap();
        }
        let mut r = &wire[..];
        for f in &frames {
            assert_eq!(&read_frame(&mut r).unwrap(), f);
        }
        assert!(read_frame(&mut r).is_err());
    }

    #[test]
    fn oversized_and_unknown_frames_are_refused_before_reading_them() {
        let mut big = vec![b'D'];
        big.extend_from_slice(&((MAX_DATA as u32) + 1).to_le_bytes());
        assert!(read_frame(&mut &big[..]).is_err());
        assert!(read_frame(&mut &b"Q"[..]).is_err());
        assert!(read_frame(&mut &[b'H', 9][..]).is_err());
        assert!(read_frame(&mut &[b'X', 99][..]).is_err());
        let mut odd = vec![b'H', 0];
        odd.extend_from_slice(&[0u8; 16]);
        odd.extend_from_slice(&[4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        // (a kind of date nobody knows)
        assert!(read_frame(&mut &odd[..]).is_err());
        let mut long = vec![b'H', 0];
        long.extend_from_slice(&[0u8; 25]);
        long.extend_from_slice(&((MAX_NAME as u16) + 1).to_le_bytes());
        assert!(read_frame(&mut &long[..]).is_err());
    }

    #[test]
    fn large_data_is_split_into_bounded_frames() {
        let data = vec![7u8; MAX_DATA * 2 + 3];
        let mut wire = Vec::new();
        write_data(&mut wire, &data).unwrap();
        let mut r = &wire[..];
        let mut back = Vec::new();
        while let Ok(Frame::Data(d)) = read_frame(&mut r) {
            assert!(d.len() <= MAX_DATA);
            back.extend_from_slice(&d);
        }
        assert_eq!(back, data);
    }

    #[test]
    fn the_password_comes_back_and_none_is_empty() {
        let mut wire = Vec::new();
        write_password(&mut wire, Some("şifre 123")).unwrap();
        write_password(&mut wire, None).unwrap();
        let mut r = &wire[..];
        assert_eq!(read_password(&mut r).unwrap().as_deref(), Some("şifre 123"));
        assert_eq!(read_password(&mut r).unwrap(), None);
        let long = "x".repeat(MAX_PASSWORD + 1);
        assert!(write_password(&mut Vec::new(), Some(&long)).is_err());
    }
}
