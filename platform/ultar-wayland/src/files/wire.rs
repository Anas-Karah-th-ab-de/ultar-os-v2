//! D-Bus messages as bytes: only what the bus in the cell needs (little endian, no descriptors).
//! Everything read here comes from the app: every length is checked, nothing is guessed.

/// Largest message taken.
pub const MAX_MESSAGE: usize = 1 << 20;
/// Kinds of messages.
pub const CALL: u8 = 1;
/// An answer.
pub const RETURN: u8 = 2;
/// An error answer.
pub const ERROR: u8 = 3;
/// A signal.
pub const SIGNAL: u8 = 4;
/// The caller wants no answer.
pub const NO_REPLY: u8 = 1;

/// One message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Msg {
    /// [`CALL`], [`RETURN`], [`ERROR`] or [`SIGNAL`].
    pub kind: u8,
    /// Flags.
    pub flags: u8,
    /// Its number.
    pub serial: u32,
    /// The number it answers (0: none).
    pub reply_to: u32,
    /// The text fields of the header by their code 1–8 (path, interface, member, error, –,
    /// destination, sender, signature); empty: not there.
    pub fields: [String; 9],
    /// The body.
    pub body: Vec<u8>,
}

/// Codes of the header's text fields.
pub mod field {
    /// Object path.
    pub const PATH: usize = 1;
    /// Interface.
    pub const INTERFACE: usize = 2;
    /// Member.
    pub const MEMBER: usize = 3;
    /// Name of the error.
    pub const ERROR: usize = 4;
    /// Destination.
    pub const DESTINATION: usize = 6;
    /// Sender.
    pub const SENDER: usize = 7;
    /// Signature of the body.
    pub const SIGNATURE: usize = 8;
}

/// Why bytes are no message.
#[derive(Debug, PartialEq, Eq)]
pub struct Broken;

/// Reads values one after the other.
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    /// A reader at the start of `bytes`.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn align(&mut self, to: usize) {
        self.at = self.at.next_multiple_of(to);
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let part = self.bytes.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(part)
    }

    /// One byte.
    pub fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    /// A number (also a boolean).
    pub fn u32(&mut self) -> Option<u32> {
        self.align(4);
        let b = self.take(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn ended(&mut self, len: usize) -> Option<&'a str> {
        let text = self.take(len)?;
        (self.byte()? == 0 && !text.contains(&0)).then_some(())?;
        std::str::from_utf8(text).ok()
    }

    /// A text or an object path.
    pub fn text(&mut self) -> Option<&'a str> {
        let len = self.u32()? as usize;
        self.ended(len)
    }

    fn signature(&mut self) -> Option<&'a str> {
        let len = self.byte()? as usize;
        self.ended(len)
    }

    /// Steps over one value of the type at the start of `sig`; the rest of `sig`.
    fn skip<'s>(&mut self, sig: &'s [u8], depth: u8) -> Option<&'s [u8]> {
        if depth > 16 {
            return None;
        }
        let rest = &sig[type_len(sig, 0)?..];
        match sig[0] {
            b'y' => drop(self.byte()?),
            b'n' | b'q' => {
                self.align(2);
                self.take(2)?;
            }
            b'b' | b'i' | b'u' | b'h' => drop(self.u32()?),
            b'x' | b't' | b'd' => {
                self.align(8);
                self.take(8)?;
            }
            b's' | b'o' => drop(self.text()?),
            b'g' => drop(self.signature()?),
            b'v' => {
                let inner = self.signature()?.as_bytes();
                self.skip(inner, depth + 1)?.is_empty().then_some(())?;
            }
            b'a' => {
                let len = self.u32()? as usize;
                self.align(alignment(*sig.get(1)?));
                self.take(len)?;
            }
            b'(' => {
                self.align(8);
                let mut inner = &sig[1..type_len(sig, 0)? - 1];
                while !inner.is_empty() {
                    inner = self.skip(inner, depth + 1)?;
                }
            }
            _ => return None,
        }
        Some(rest)
    }

    /// The options of a call (`a{sv}`): its texts and booleans (`"1"`/`"0"`) by name; any other
    /// value is stepped over.
    pub fn options(&mut self) -> Option<Vec<(&'a str, &'a str)>> {
        let len = self.u32()? as usize;
        self.align(8);
        let end = self
            .at
            .checked_add(len)
            .filter(|e| *e <= self.bytes.len())?;
        let mut found = Vec::new();
        while self.at < end {
            self.align(8);
            let name = self.text()?;
            let sig = self.signature()?;
            match sig {
                "s" => found.push((name, self.text()?)),
                "b" => found.push((name, if self.u32()? == 0 { "0" } else { "1" })),
                sig => drop(self.skip(sig.as_bytes(), 0)?.is_empty().then_some(())?),
            }
        }
        (self.at == end).then_some(found)
    }
}

/// Length of the one complete type at the start of `sig`.
fn type_len(sig: &[u8], depth: u8) -> Option<usize> {
    if depth > 32 {
        return None;
    }
    match *sig.first()? {
        b'a' => Some(1 + type_len(&sig[1..], depth + 1)?),
        open @ (b'(' | b'{') => {
            let close = if open == b'(' { b')' } else { b'}' };
            let mut at = 1;
            while *sig.get(at)? != close {
                at += type_len(&sig[at..], depth + 1)?;
            }
            Some(at + 1)
        }
        b')' | b'}' => None,
        _ => Some(1),
    }
}

fn alignment(of: u8) -> usize {
    match of {
        b'y' | b'g' | b'v' => 1,
        b'n' | b'q' => 2,
        b'x' | b't' | b'd' | b'(' | b'{' => 8,
        _ => 4,
    }
}

/// Writes values one after the other.
#[derive(Clone, Default, Debug)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    fn align(&mut self, to: usize) {
        self.0.resize(self.0.len().next_multiple_of(to), 0);
    }

    /// A number (also a boolean).
    pub fn u32(mut self, n: u32) -> Self {
        self.align(4);
        self.0.extend_from_slice(&n.to_le_bytes());
        self
    }

    /// A text or an object path.
    pub fn text(self, text: &str) -> Self {
        let mut out = self.u32(text.len() as u32);
        out.0.extend_from_slice(text.as_bytes());
        out.0.push(0);
        out
    }

    /// A signature.
    pub fn signature(mut self, sig: &str) -> Self {
        self.0.push(sig.len() as u8);
        self.0.extend_from_slice(sig.as_bytes());
        self.0.push(0);
        self
    }

    /// An array whose elements align to `align`, written by `fill`.
    pub fn array(self, align: usize, fill: impl FnOnce(Self) -> Self) -> Self {
        let mut out = self.u32(0);
        let length_at = out.0.len() - 4;
        out.align(align);
        let start = out.0.len();
        let mut out = fill(out);
        let len = (out.0.len() - start) as u32;
        out.0[length_at..length_at + 4].copy_from_slice(&len.to_le_bytes());
        out
    }

    /// Texts (`as`).
    pub fn texts<'t>(self, texts: impl IntoIterator<Item = &'t str>) -> Self {
        self.array(4, |w| texts.into_iter().fold(w, Self::text))
    }

    /// Starts an entry of a dictionary.
    pub fn entry(mut self) -> Self {
        self.align(8);
        self
    }
}

impl Msg {
    /// The text field `code` (empty: not there).
    pub fn get(&self, code: usize) -> &str {
        &self.fields[code]
    }

    fn with(mut self, code: usize, text: &str) -> Self {
        text.clone_into(&mut self.fields[code]);
        self
    }

    /// The same message with a body of the type `sig`.
    pub fn body(self, sig: &str, body: Writer) -> Self {
        let mut msg = self.with(field::SIGNATURE, sig);
        msg.body = body.0;
        msg
    }

    /// The answer to `self` from `sender`.
    pub fn answer(&self, sender: &str) -> Self {
        let msg = Self {
            kind: RETURN,
            flags: NO_REPLY,
            reply_to: self.serial,
            ..Self::default()
        };
        msg.with(field::SENDER, sender)
            .with(field::DESTINATION, self.get(field::SENDER))
    }

    /// The error `name` as the answer to `self`.
    pub fn error(&self, sender: &str, name: &str, text: &str) -> Self {
        let mut msg = self.answer(sender).with(field::ERROR, name);
        msg.kind = ERROR;
        msg.body("s", Writer::default().text(text))
    }

    /// A signal of `sender` for `to` (empty: for everybody who asked for it).
    pub fn signal(sender: &str, to: &str, path: &str, interface: &str, member: &str) -> Self {
        let msg = Self {
            kind: SIGNAL,
            flags: NO_REPLY,
            ..Self::default()
        };
        msg.with(field::SENDER, sender)
            .with(field::DESTINATION, to)
            .with(field::PATH, path)
            .with(field::INTERFACE, interface)
            .with(field::MEMBER, member)
    }

    /// The first message in `bytes` and its length; `None`: not whole yet.
    pub fn parse(bytes: &[u8]) -> Result<Option<(Self, usize)>, Broken> {
        if bytes.len() < 16 {
            return Ok(None);
        }
        let mut head = Reader::new(bytes);
        let start = head.take(4).ok_or(Broken)?;
        if start[0] != b'l' || start[3] != 1 || !(CALL..=SIGNAL).contains(&start[1]) {
            return Err(Broken);
        }
        let (body_len, serial) = (head.u32().ok_or(Broken)?, head.u32().ok_or(Broken)?);
        let fields_len = head.u32().ok_or(Broken)?;
        let (body_len, fields_len) = (body_len as usize, fields_len as usize);
        if serial == 0 || body_len > MAX_MESSAGE || fields_len > 1 << 16 {
            return Err(Broken);
        }
        let body_at = (16 + fields_len).next_multiple_of(8);
        let Some(body) = bytes.get(body_at..body_at + body_len) else {
            return Ok(None);
        };
        let mut msg = Self {
            kind: start[1],
            flags: start[2],
            serial,
            body: body.to_vec(),
            ..Self::default()
        };
        let mut fields = Reader::new(&bytes[..16 + fields_len]);
        fields.at = 16;
        msg.read_fields(&mut fields).ok_or(Broken)?;
        Ok(Some((msg, body_at + body_len)))
    }

    fn read_fields(&mut self, fields: &mut Reader<'_>) -> Option<()> {
        while fields.at < fields.bytes.len() {
            fields.align(8);
            let code = fields.byte()? as usize;
            match (code, fields.signature()?) {
                (1, "o") | (2 | 3 | 4 | 6 | 7, "s") => {
                    fields.text()?.clone_into(&mut self.fields[code]);
                }
                (8, "g") => fields.signature()?.clone_into(&mut self.fields[code]),
                (5, "u") => self.reply_to = fields.u32()?,
                (_, sig) => drop(fields.skip(sig.as_bytes(), 0)?.is_empty().then_some(())?),
            }
        }
        Some(())
    }

    /// The message as bytes.
    pub fn bytes(&self) -> Vec<u8> {
        let head = Writer(vec![b'l', self.kind, self.flags, 1]);
        let head = head.u32(self.body.len() as u32).u32(self.serial);
        let mut out = head.array(8, |mut w| {
            for (code, text) in self
                .fields
                .iter()
                .enumerate()
                .filter(|(_, t)| !t.is_empty())
            {
                w = w.entry();
                w.0.push(code as u8);
                w = match code {
                    field::PATH => w.signature("o").text(text),
                    field::SIGNATURE => w.signature("g").signature(text),
                    _ => w.signature("s").text(text),
                };
            }
            if self.reply_to != 0 {
                w = w.entry();
                w.0.push(5);
                w = w.signature("u").u32(self.reply_to);
            }
            w
        });
        out.align(8);
        out.0.extend_from_slice(&self.body);
        out.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_read_as_it_was_written() {
        let options = Writer::default().text("w").array(8, |w| {
            let w = w
                .entry()
                .text("current_name")
                .signature("s")
                .text("a b.txt");
            let w = w.entry().text("filters").signature("a(sa(us))");
            let w = w.array(8, |w| {
                w.entry()
                    .text("Text")
                    .array(8, |w| w.entry().u32(0).text("*"))
            });
            w.entry().text("directory").signature("b").u32(1)
        });
        let mut msg = Msg::signal(":1.2", "x.y", "/a", "i.f", "M").body("sa{sv}", options);
        msg.serial = 7;
        msg.reply_to = 3;
        let mut bytes = msg.bytes();
        let whole = bytes.len();
        bytes.extend_from_slice(b"next");
        assert_eq!(Msg::parse(&bytes), Ok(Some((msg.clone(), whole))));
        let mut body = Reader::new(&msg.body);
        assert_eq!(body.text(), Some("w"));
        let want = vec![("current_name", "a b.txt"), ("directory", "1")];
        assert_eq!(body.options(), Some(want));
        for cut in 0..whole {
            assert_eq!(Msg::parse(&bytes[..cut]), Ok(None), "{cut}");
        }
    }

    #[test]
    fn damaged_bytes_never_do_more_than_end_the_connection() {
        let body = Writer::default().text("a").array(8, |w| {
            let w = w.entry().text("k").signature("a{sv}");
            w.array(8, |w| {
                w.entry().text("x").signature("v").signature("u").u32(9)
            })
        });
        let mut msg = Msg::signal(":1.2", "", "/a", "i.f", "M").body("sa{sv}", body);
        msg.serial = 1;
        let good = msg.bytes();
        let mut seed = 0x1234_5678_u32;
        for _ in 0..20_000 {
            let mut bad = good.clone();
            for _ in 0..3 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = (seed >> 8) as usize % bad.len();
                bad[at] = seed as u8;
            }
            if let Ok(Some((msg, _))) = Msg::parse(&bad) {
                let mut body = Reader::new(&msg.body);
                let _ = body.text().and_then(|_| body.options());
            }
        }
    }
}
