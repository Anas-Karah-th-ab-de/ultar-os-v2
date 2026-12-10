//! Confirmed delivery: a record the writer waits for until the log service stored it
//! (SECURITY-AUDIT S-06, plan 5.4).
//!
//! A [`super::Logger`] hands records over and forgets them: "taken" means "in the socket".
//! A writer that must not go on before its record is *stored* – the helper's record of a
//! change before the change is made – sends it as a confirm request and waits for the answer:
//!
//! ```text
//! request := frame of wire version 2: the body of version 1 with the first byte 2
//! reply   := len:u16le body           (log service -> writer, same connection)
//! body    := 1 seq:u64le link:[u8;32] stored, synced to disk and chained:
//!                                     its position and its link in the hash chain
//!          | 0                        not stored (refused, rate limit, disk down, ...)
//! ```
//!
//! The log service answers only on listeners started for it (`--confirm`); everywhere else a
//! version 2 frame is malformed and nobody answers – the writer gives up after its wait, as it
//! does when the log service is down. Requests on one connection are answered in order; the
//! writer sends the next one only after the answer and drops the connection when an answer is
//! late, so a late answer is never taken for the next record's.

use super::wire::{decode_body, encode_body, FrameReader, OwnedRecord, WireError, WIRE_VERSION};
use super::Record;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Version byte of a confirm request.
pub const WIRE_VERSION_CONFIRM: u8 = 2;
/// Length of a link of the log's hash chain.
pub const LINK_LEN: usize = 32;
/// Body length of the answer "stored".
pub const STORED_LEN: usize = 1 + 8 + LINK_LEN;

/// The log service's answer to a confirm request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reply {
    /// Stored, synced to disk and chained.
    Stored {
        /// Position of the record in the log.
        seq: u64,
        /// Its link in the hash chain (`ulog verify --anchor SEQ:LINK` checks it later).
        link: [u8; LINK_LEN],
    },
    /// Not stored.
    Refused,
}

/// Encodes `record` as a confirm request frame.
pub fn encode_request(record: &Record) -> Result<Vec<u8>, WireError> {
    let mut body = encode_body(record)?;
    body[0] = WIRE_VERSION_CONFIRM;
    let mut frame = Vec::with_capacity(body.len() + 2);
    frame.extend_from_slice(&(body.len() as u16).to_le_bytes());
    frame.extend_from_slice(&body);
    Ok(frame)
}

/// Decodes a body of version 1 or 2: the record, and whether the writer waits for an answer.
/// As strict as [`decode_body`].
pub fn decode_request(body: &[u8]) -> Result<(OwnedRecord, bool), WireError> {
    match body.first() {
        Some(&WIRE_VERSION_CONFIRM) => {
            let mut plain = body.to_vec();
            plain[0] = WIRE_VERSION;
            Ok((decode_body(&plain)?, true))
        }
        _ => Ok((decode_body(body)?, false)),
    }
}

/// Encodes `reply` as a frame.
pub fn encode_reply(reply: &Reply) -> Vec<u8> {
    let mut body = Vec::with_capacity(STORED_LEN);
    match reply {
        Reply::Stored { seq, link } => {
            body.push(1);
            body.extend_from_slice(&seq.to_le_bytes());
            body.extend_from_slice(link);
        }
        Reply::Refused => body.push(0),
    }
    let mut frame = (body.len() as u16).to_le_bytes().to_vec();
    frame.extend_from_slice(&body);
    frame
}

/// Decodes the body of an answer; `None` for anything else.
pub fn decode_reply(body: &[u8]) -> Option<Reply> {
    match body {
        [0] => Some(Reply::Refused),
        [1, rest @ ..] if rest.len() == 8 + LINK_LEN => {
            let (seq, link) = rest.split_at(8);
            Some(Reply::Stored {
                seq: u64::from_le_bytes(seq.try_into().ok()?),
                link: link.try_into().ok()?,
            })
        }
        _ => None,
    }
}

/// A connection for confirm requests to the log service's socket at one path, opened when
/// needed and dropped after any error or late answer.
#[derive(Debug)]
pub struct ConfirmLink {
    path: PathBuf,
    stream: Option<UnixStream>,
}

impl ConfirmLink {
    /// A link to the socket at `path` (nothing is connected yet).
    pub fn to(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            stream: None,
        }
    }

    /// Sends `record` and waits at most `wait` for the answer. `None`: no answer in time
    /// (not connected, the log service is down, or it does not confirm on this socket).
    pub fn send(&mut self, record: &Record, wait: Duration) -> Option<Reply> {
        let frame = encode_request(record).ok()?;
        let answer = self.exchange(&frame, Instant::now() + wait);
        if answer.is_none() {
            self.stream = None;
        }
        answer
    }

    fn exchange(&mut self, frame: &[u8], until: Instant) -> Option<Reply> {
        if self.stream.is_none() {
            self.stream = Some(UnixStream::connect(&self.path).ok()?);
        }
        let stream = self.stream.as_mut()?;
        let left = || {
            until
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
        };
        stream.set_write_timeout(Some(left()?)).ok()?;
        stream.write_all(frame).ok()?;
        let mut frames = FrameReader::new();
        let mut buffer = [0u8; STORED_LEN + 2];
        loop {
            stream.set_read_timeout(Some(left()?)).ok()?;
            let read = stream.read(&mut buffer).ok().filter(|n| *n > 0)?;
            let mut reply = None;
            frames
                .push(&buffer[..read], |body| reply = reply.or(decode_reply(body)))
                .ok()?;
            if reply.is_some() {
                // one answer per request: anything after it is not this record's
                return reply.filter(|_| frames.buffered() == 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::Level;
    use std::os::unix::net::UnixListener;

    fn record() -> Record {
        Record::new(Level::Notice, "agent.audit.intent").count("request", 7)
    }

    #[test]
    fn a_request_is_a_record_of_version_two_and_decodes_as_the_record() {
        let frame = encode_request(&record()).unwrap();
        assert_eq!(frame[2], WIRE_VERSION_CONFIRM);
        let (decoded, wants) = decode_request(&frame[2..]).unwrap();
        assert!(wants);
        assert_eq!(decoded.key, "agent.audit.intent");
        let plain = super::super::wire::encode_body(&record()).unwrap();
        assert_eq!(decode_request(&plain).unwrap(), (decoded, false));
        // the strict decoder of version 1 refuses version 2 (a log service that does not
        // confirm counts it as malformed and does not answer)
        assert_eq!(decode_body(&frame[2..]), Err(WireError::Version));
        assert_eq!(decode_request(&[3, 1]), Err(WireError::Version));
        assert_eq!(decode_request(&[]), Err(WireError::Size));
        let mut damaged = frame[2..].to_vec();
        damaged.push(0);
        assert_eq!(decode_request(&damaged), Err(WireError::Trailing));
    }

    #[test]
    fn an_answer_is_stored_with_its_place_or_refused_and_nothing_else() {
        let stored = Reply::Stored {
            seq: 42,
            link: [7; LINK_LEN],
        };
        let frame = encode_reply(&stored);
        assert_eq!(frame.len(), 2 + STORED_LEN);
        assert_eq!(decode_reply(&frame[2..]), Some(stored));
        assert_eq!(
            decode_reply(&encode_reply(&Reply::Refused)[2..]),
            Some(Reply::Refused)
        );
        for wrong in [
            &[][..],
            &[2],
            &[0, 0],
            &frame[2..STORED_LEN],
            &[1; STORED_LEN + 1],
        ] {
            assert_eq!(decode_reply(wrong), None, "{wrong:?}");
        }
    }

    fn answering(path: &Path, answers: Vec<Option<Reply>>) {
        let listener = UnixListener::bind(path).unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut frames = FrameReader::new();
            let mut answers = answers.into_iter();
            let mut buffer = [0u8; 2048];
            while let Ok(read) = stream.read(&mut buffer) {
                if read == 0 {
                    return;
                }
                let mut out = Vec::new();
                let _ = frames.push(&buffer[..read], |body| {
                    assert!(decode_request(body).unwrap().1);
                    if let Some(Some(reply)) = answers.next() {
                        out.extend(encode_reply(&reply));
                    }
                });
                let _ = stream.write_all(&out);
            }
        });
    }

    #[test]
    fn the_link_waits_for_the_answer_and_drops_a_connection_that_is_late() {
        let dir = std::env::temp_dir().join(format!("log-confirm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log.sock");
        let wait = Duration::from_millis(300);
        let mut link = ConfirmLink::to(&path);
        // nobody listens
        assert_eq!(link.send(&record(), wait), None);
        let stored = Reply::Stored {
            seq: 1,
            link: [1; LINK_LEN],
        };
        answering(&path, vec![Some(stored), Some(Reply::Refused), None]);
        assert_eq!(link.send(&record(), wait), Some(stored));
        assert_eq!(link.send(&record(), wait), Some(Reply::Refused));
        // no answer in time: nothing confirmed, and the connection is given up
        let started = Instant::now();
        assert_eq!(link.send(&record(), wait), None);
        assert!(started.elapsed() >= wait);
        assert!(link.stream.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
