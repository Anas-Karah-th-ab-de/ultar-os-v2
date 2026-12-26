//! One plain HTTP request per connection.
//!
//! The gate writes the head of a request anew for the site: what the engine tells a proxy
//! (`GET http://host/path`) a site need not understand, and a small server in a router or a
//! printer does not. It does so for the first request of a connection. Whatever came after it on
//! the same connection would go on as the engine wrote it, unread: in the wrong form, and to the
//! site of the first request also when it is meant for another. So nothing does.
//!
//! * The site is asked to end the connection (`Connection: close`). Some keep it all the same and
//!   do not say so (found on 25.12.2026 with a device whose second request came as
//!   `GET http://192.168.77.1/`). The engine would use it again: the answer tells it not to
//!   ([`Head`]).
//! * What the engine sends behind its request ends the connection ([`Body`]). It asks again on
//!   another one then, which the gate reads from the beginning.

use super::Refusal;
use std::borrow::Cow;

/// The longest head of an answer that is read; a longer one goes on as it is.
const MAX_HEAD: usize = 64 * 1024;

/// What still belongs to a request, behind its head.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Body {
    /// So many bytes.
    Bytes(u64),
    /// Chunks (RFC 9112, 7.1): a line with the length of the next part, that part, and so on; the
    /// end is a part of no length and an empty line.
    Chunks(Chunk),
}

/// Where in the chunks it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Chunk {
    /// In the line with a length: the digits so far, their number, whether they are over.
    Length(u64, u8, bool),
    /// In a part, its line end with it: so many bytes are to come.
    Part(u64),
    /// In the lines behind the last part: whether something stands in this one.
    Last(bool),
    /// Over, or not to be understood.
    Over,
}

impl Body {
    /// That of a request with these header lines. Whose end two readers could see at two places
    /// (two lengths, or a length and chunks) is refused: what one takes for the body the other
    /// would take for the next request.
    pub(super) fn of<'a>(headers: impl Iterator<Item = &'a str>) -> Result<Body, Refusal> {
        let mut body = None;
        for (name, value) in headers.filter_map(|line| line.split_once(':')) {
            let (name, value) = (name.trim(), value.trim());
            let this = if name.eq_ignore_ascii_case("content-length") {
                let digits = !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit());
                let length = value.parse().ok().filter(|_| digits);
                Body::Bytes(length.ok_or(Refusal::BadRequest)?)
            } else if name.eq_ignore_ascii_case("transfer-encoding") {
                if !value.eq_ignore_ascii_case("chunked") {
                    return Err(Refusal::BadRequest);
                }
                Body::Chunks(Chunk::Length(0, 0, false))
            } else {
                continue;
            };
            if body.replace(this).is_some_and(|before| before != this) {
                return Err(Refusal::BadRequest);
            }
        }
        Ok(body.unwrap_or(Body::Bytes(0)))
    }

    /// How many of the next `bytes` belong to it.
    pub(super) fn take(&mut self, bytes: &[u8]) -> usize {
        match self {
            Body::Bytes(missing) => {
                let of_it = at_most(bytes, *missing);
                *missing -= of_it as u64;
                of_it
            }
            Body::Chunks(at) => {
                let mut taken = 0;
                while taken < bytes.len() && *at != Chunk::Over {
                    taken += at.step(&bytes[taken..]);
                }
                taken
            }
        }
    }
}

/// How many of `bytes` there are, `missing` at most.
fn at_most(bytes: &[u8], missing: u64) -> usize {
    usize::try_from(missing).map_or(bytes.len(), |missing| missing.min(bytes.len()))
}

impl Chunk {
    /// Takes the next of `bytes` (there is one); how many.
    fn step(&mut self, bytes: &[u8]) -> usize {
        let byte = bytes[0];
        *self = match (*self, byte) {
            (Chunk::Part(missing), _) => {
                let of_it = at_most(bytes, missing);
                *self = match missing - of_it as u64 {
                    0 => Chunk::Length(0, 0, false),
                    missing => Chunk::Part(missing),
                };
                return of_it;
            }
            (Chunk::Length(_, 0, _), b'\n') => Chunk::Over,
            (Chunk::Length(0, ..), b'\n') => Chunk::Last(false),
            // (the two bytes of its line end belong to a part)
            (Chunk::Length(length, ..), b'\n') => Chunk::Part(length.saturating_add(2)),
            (Chunk::Length(length, digits, false), b) if b.is_ascii_hexdigit() => {
                let digit = u64::from((b as char).to_digit(16).unwrap_or(0));
                // (longer than anything: nobody means that)
                match digits < 15 {
                    true => Chunk::Length(length * 16 + digit, digits + 1, false),
                    false => Chunk::Over,
                }
            }
            // (what stands behind the digits is about that part)
            (Chunk::Length(length, digits, _), _) => Chunk::Length(length, digits, true),
            (Chunk::Last(false), b'\n') => Chunk::Over,
            (Chunk::Last(_), b'\n') => Chunk::Last(false),
            (Chunk::Last(some), b) => Chunk::Last(some || b != b'\r'),
            (Chunk::Over, _) => Chunk::Over,
        };
        1
    }
}

/// The head of the site's answer: the engine is told in it that the connection ends.
#[derive(Debug, Default)]
pub(super) struct Head {
    /// What came of it so far.
    came: Vec<u8>,
    /// It is through; the rest goes on as it comes.
    through: bool,
}

impl Head {
    /// Takes the next bytes of the site; what goes on to the engine now.
    pub(super) fn pass<'a>(&mut self, bytes: &'a [u8]) -> Cow<'a, [u8]> {
        if self.through {
            return Cow::Borrowed(bytes);
        }
        self.came.extend_from_slice(bytes);
        let mut out = Vec::new();
        // (what does not begin like an answer of HTTP/1 has no head)
        let start = self.came.len().min(5);
        self.through = self.came[..start] != b"HTTP/"[..start];
        while !self.through {
            let Some(end) = end_of_head(&self.came) else {
                self.through = self.came.len() > MAX_HEAD;
                break;
            };
            let rest = self.came.split_off(end);
            let head = std::mem::replace(&mut self.came, rest);
            // "100 Continue" and the like: the answer comes behind it
            let early = status(&head).is_some_and(|s| s.starts_with(b"1") && s != b"101");
            if early {
                out.extend(head);
            } else {
                out.extend(closing(&head));
                self.through = true;
            }
        }
        if self.through {
            out.append(&mut self.came);
        }
        Cow::Owned(out)
    }

    /// The site ended in the middle of it: what came goes on.
    pub(super) fn rest(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.came)
    }
}

/// Where the head ends, its empty line with it (some devices write lines without `\r`).
fn end_of_head(bytes: &[u8]) -> Option<usize> {
    let ends = bytes.iter().enumerate().filter(|(_, b)| **b == b'\n');
    let mut ends = ends.map(|(at, _)| at + 1);
    ends.find_map(|next| match &bytes[next..] {
        [b'\n', ..] => Some(next + 1),
        [b'\r', b'\n', ..] => Some(next + 2),
        _ => None,
    })
}

fn status(head: &[u8]) -> Option<&[u8]> {
    let line = head.split(|b| *b == b'\r' || *b == b'\n').next()?;
    line.split(|b| *b == b' ').nth(1)
}

/// The same head with `Connection: close`, whatever it said about the connection.
fn closing(head: &[u8]) -> Vec<u8> {
    let mut lines = head.split_inclusive(|b| *b == b'\n');
    let mut out = lines.next().unwrap_or_default().to_vec();
    out.extend_from_slice(b"Connection: close\r\n");
    let mut gone = false;
    for line in lines {
        // (a line that begins with a space goes on with the one before)
        if !matches!(line.first(), Some(b' ' | b'\t')) {
            let name = line.split(|b| *b == b':').next().unwrap_or_default();
            let about = ["connection", "keep-alive", "proxy-connection"];
            gone = about
                .iter()
                .any(|a| name.eq_ignore_ascii_case(a.as_bytes()));
        }
        if !gone {
            out.extend_from_slice(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(headers: &str) -> Result<Body, Refusal> {
        Body::of(headers.lines())
    }

    #[test]
    fn a_request_ends_where_it_says() {
        assert_eq!(body("Host: a"), Ok(Body::Bytes(0)));
        let mut post = body("Host: a\ncontent-length: 5").unwrap();
        let taken = [&b"ab"[..], b"cdeGET", b"x"].map(|bytes| post.take(bytes));
        assert_eq!(taken, [2, 3, 0]);
        // the same length twice is one, two are none
        let twice = body("Content-Length: 5\nContent-Length: 5");
        assert_eq!(twice, Ok(Body::Bytes(5)));
        for unclear in [
            "Content-Length: 5\nContent-Length: 6",
            "Content-Length: 5\nTransfer-Encoding: chunked",
            "Transfer-Encoding: gzip, chunked",
            "Content-Length: +5",
            "Content-Length:",
            "Content-Length: 99999999999999999999",
        ] {
            assert_eq!(body(unclear), Err(Refusal::BadRequest), "{unclear}");
        }
    }

    #[test]
    fn chunks_end_with_the_empty_one_however_they_come() {
        let sent = b"4;name=x\r\nab\r\n\r\nB\r\n0123456789a\r\n0\r\nA: b\r\n\r\n";
        for piece in 1..=sent.len() {
            let mut chunks = body("Transfer-Encoding: Chunked").unwrap();
            for part in sent.chunks(piece) {
                assert_eq!(chunks.take(part), part.len(), "in pieces of {piece}");
            }
            assert_eq!(chunks.take(b"GET / HTTP/1.1\r\n"), 0);
        }
        // what stands behind it does not belong to it, also when it comes at once
        let mut chunks = body("Transfer-Encoding: chunked").unwrap();
        let both = b"1\r\na\r\n0\r\n\r\nGET http://b/ HTTP/1.1";
        assert_eq!(chunks.take(both), 11);
        // no length, or one nobody sends: nothing goes on behind it
        for broken in [&b"\r\nGET /"[..], b"fffffffffffffffff\r\nGET /"] {
            let mut chunks = body("Transfer-Encoding: chunked").unwrap();
            assert!(chunks.take(broken) < broken.len() - 4, "{broken:?}");
            assert_eq!(chunks.take(b"GET /"), 0);
        }
    }

    /// What the engine gets of `answer` when it comes in pieces of `piece` bytes.
    fn passed(answer: &[u8], piece: usize) -> String {
        let mut head = Head::default();
        let mut out: Vec<u8> = Vec::new();
        for part in answer.chunks(piece) {
            out.extend_from_slice(&head.pass(part));
        }
        out.extend(head.rest());
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn every_answer_says_that_the_connection_ends() {
        let close = "Connection: close\r\n";
        for (answer, wanted) in [
            // the test device: not a word about the connection
            (
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
                format!("HTTP/1.1 200 OK\r\n{close}Content-Length: 2\r\n\r\nok"),
            ),
            (
                "HTTP/1.0 200 OK\r\nCONNECTION: Keep-Alive,\r\n x\r\nKeep-Alive: 5\r\nA: b\r\n\r\n",
                format!("HTTP/1.0 200 OK\r\n{close}A: b\r\n\r\n"),
            ),
            // lines without `\r`, and an answer that looks like another head behind the first
            (
                "HTTP/1.1 404 Not Found\nA: b\n\nHTTP/1.1 200 OK\r\n\r\n",
                format!("HTTP/1.1 404 Not Found\n{close}A: b\n\nHTTP/1.1 200 OK\r\n\r\n"),
            ),
            (
                "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 201 Made\r\n\r\nx",
                format!("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 201 Made\r\n{close}\r\nx"),
            ),
            // no head at all, and one that breaks off
            ("<html>\n\nalt", "<html>\n\nalt".to_owned()),
            ("HTTP/1.1 200 OK\r\nA:", "HTTP/1.1 200 OK\r\nA:".to_owned()),
            ("HT", "HT".to_owned()),
        ] {
            for piece in 1..=answer.len() {
                let said = passed(answer.as_bytes(), piece);
                assert_eq!(said, wanted, "in pieces of {piece}");
            }
        }
        let long = "a".repeat(MAX_HEAD + 1000);
        let long = format!("HTTP/1.1 200 OK\r\nA: {long}\r\n\r\nx");
        assert!(passed(long.as_bytes(), 1000) == long, "it goes on as it is");
        // a short head in front of a long body that came with it
        let large = format!("HTTP/1.1 200 OK\r\n\r\n{}", "a".repeat(2 * MAX_HEAD));
        let said = passed(large.as_bytes(), large.len());
        assert!(said.starts_with("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\na"));
        assert_eq!(said.len(), large.len() + close.len());
    }
}
