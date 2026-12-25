//! The few DER encodings a certificate, a CMS signature and a time stamp need (ITU-T X.690).

/// `SEQUENCE`.
pub const SEQUENCE: u8 = 0x30;
/// `SET` / `SET OF`.
pub const SET: u8 = 0x31;
/// `INTEGER`.
pub const INTEGER: u8 = 0x02;
/// `BIT STRING`.
pub const BIT_STRING: u8 = 0x03;
/// `OCTET STRING`.
pub const OCTET_STRING: u8 = 0x04;
/// `OBJECT IDENTIFIER`.
pub const OID: u8 = 0x06;
/// `UTF8String`.
pub const UTF8: u8 = 0x0c;
/// `UTCTime`.
pub const UTC_TIME: u8 = 0x17;
/// `GeneralizedTime`.
pub const GENERALIZED_TIME: u8 = 0x18;
/// `BOOLEAN`.
pub const BOOLEAN: u8 = 0x01;
/// `NULL`.
pub const NULL: u8 = 0x05;

/// One element: tag, length (definite, shortest form), content.
pub fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let n = content.len();
    let mut out = Vec::with_capacity(n + 6);
    out.push(tag);
    if n < 0x80 {
        out.push(n as u8);
    } else {
        let bytes = n.to_be_bytes();
        let skip = bytes.iter().take_while(|b| **b == 0).count();
        out.push(0x80 | (bytes.len() - skip) as u8);
        out.extend_from_slice(&bytes[skip..]);
    }
    out.extend_from_slice(content);
    out
}

/// A `SEQUENCE` of already encoded elements.
pub fn seq(parts: &[Vec<u8>]) -> Vec<u8> {
    tlv(SEQUENCE, &parts.concat())
}

/// A `SET OF` of already encoded elements, sorted as DER asks (X.690 §11.6).
pub fn set_of(mut parts: Vec<Vec<u8>>) -> Vec<u8> {
    parts.sort();
    tlv(SET, &parts.concat())
}

/// A non-negative `INTEGER` from its big-endian bytes.
pub fn unsigned(bytes: &[u8]) -> Vec<u8> {
    let start = bytes.iter().take_while(|b| **b == 0).count();
    let digits = &bytes[start.min(bytes.len().saturating_sub(1))..];
    let mut content = Vec::with_capacity(digits.len() + 1);
    if digits.first().is_none_or(|b| b & 0x80 != 0) {
        content.push(0);
    }
    content.extend_from_slice(digits);
    tlv(INTEGER, &content)
}

/// An `OBJECT IDENTIFIER` from its encoded content bytes.
pub fn oid(content: &[u8]) -> Vec<u8> {
    tlv(OID, content)
}

/// A `BIT STRING` without unused bits.
pub fn bits(content: &[u8]) -> Vec<u8> {
    tlv(BIT_STRING, &[&[0u8][..], content].concat())
}

/// One element read back: its tag, its content and what follows it.
pub fn read(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = input.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (len, rest) = if first < 0x80 {
        (usize::from(first), rest)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 4 || rest.len() < count {
            return None;
        }
        let len = rest[..count]
            .iter()
            .fold(0usize, |n, b| (n << 8) | usize::from(*b));
        (len, &rest[count..])
    };
    (rest.len() >= len).then(|| (tag, &rest[..len], &rest[len..]))
}

/// The first element of `input`, whole (tag and length included), and what follows it.
pub fn whole(input: &[u8]) -> Option<(&[u8], &[u8])> {
    let (_, _, rest) = read(input)?;
    Some((&input[..input.len() - rest.len()], rest))
}

/// Elements read one after the other, each with the tag it has to have.
#[derive(Clone, Copy)]
pub struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    /// The elements inside `element`, which has the tag `tag` and nothing after it.
    pub fn of(element: &'a [u8], tag: u8) -> Option<Self> {
        let (found, content, rest) = read(element)?;
        (found == tag && rest.is_empty()).then_some(Self(content))
    }

    /// The next element, whole.
    pub fn whole(&mut self, tag: u8) -> Option<&'a [u8]> {
        if self.0.first() != Some(&tag) {
            return None;
        }
        let (element, rest) = whole(self.0)?;
        self.0 = rest;
        Some(element)
    }

    /// The content of the next element.
    pub fn next(&mut self, tag: u8) -> Option<&'a [u8]> {
        let (_, content, _) = read(self.whole(tag)?)?;
        Some(content)
    }

    /// The elements inside the next element.
    pub fn inside(&mut self, tag: u8) -> Option<Self> {
        self.next(tag).map(Self)
    }

    /// The next element, whole, whatever it is.
    pub fn any(&mut self) -> Option<&'a [u8]> {
        let (element, rest) = whole(self.0)?;
        self.0 = rest;
        Some(element)
    }

    /// Goes past the next element, whatever it is.
    pub fn skip(&mut self) -> Option<()> {
        self.0 = whole(self.0)?.1;
        Some(())
    }

    /// Nothing is left.
    pub fn end(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_read_in_order_with_their_tags() {
        let one = seq(&[unsigned(&[5]), tlv(OCTET_STRING, &[7, 8])]);
        let mut f = Fields::of(&one, SEQUENCE).unwrap();
        assert!(f.next(OID).is_none(), "another tag: nothing is taken");
        assert_eq!(f.next(INTEGER), Some(&[5u8][..]));
        assert_eq!(f.whole(OCTET_STRING), Some(&[4u8, 2, 7, 8][..]));
        assert!(f.end() && f.next(INTEGER).is_none() && f.skip().is_none());
        assert!(Fields::of(&one, SET).is_none());
        let longer = [&one[..], &[0]].concat();
        assert!(
            Fields::of(&longer, SEQUENCE).is_none(),
            "something after it"
        );
        assert!(read(&[0x30, 0x80, 0, 0]).is_none(), "no definite length");
    }

    #[test]
    fn lengths_and_integers_are_shortest_form() {
        assert_eq!(tlv(OCTET_STRING, &[7; 3]), [4, 3, 7, 7, 7]);
        let long = tlv(OCTET_STRING, &[0; 300]);
        assert_eq!(&long[..4], &[4, 0x82, 1, 44]);
        assert_eq!(unsigned(&[0, 0, 5]), [2, 1, 5]);
        assert_eq!(unsigned(&[0x80]), [2, 2, 0, 0x80]);
        assert_eq!(unsigned(&[0, 0]), [2, 1, 0]);
        let (tag, content, rest) = read(&long).unwrap();
        assert_eq!((tag, content.len(), rest.len()), (OCTET_STRING, 300, 0));
        assert!(read(&long[..long.len() - 1]).is_none(), "cut");
    }

    #[test]
    fn a_set_of_is_sorted() {
        let set = set_of(vec![vec![4, 1, 9], vec![2, 1, 1]]);
        assert_eq!(set, [0x31, 6, 2, 1, 1, 4, 1, 9]);
    }
}
