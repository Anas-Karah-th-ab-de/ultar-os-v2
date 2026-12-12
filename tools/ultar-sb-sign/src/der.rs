//! The few DER pieces Authenticode and the ceremony certificates need: encoding of fixed
//! structures and a reader for the fields taken from a certificate. No general ASN.1.

/// Tag-length-value with the definite length form.
pub fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len() + 6);
    out.push(tag);
    let len = content.len();
    if len < 0x80 {
        out.push(len as u8);
    } else {
        let bytes = len.to_be_bytes();
        let skip = bytes.iter().take_while(|b| **b == 0).count();
        out.push(0x80 | (bytes.len() - skip) as u8);
        out.extend_from_slice(&bytes[skip..]);
    }
    out.extend_from_slice(content);
    out
}

/// SEQUENCE of the already encoded `parts`.
pub fn seq(parts: &[&[u8]]) -> Vec<u8> {
    tlv(0x30, &parts.concat())
}

/// SET OF the encoded `items`, sorted as DER requires (by their encodings).
pub fn set_of(mut items: Vec<Vec<u8>>) -> Vec<u8> {
    items.sort();
    tlv(0x31, &items.concat())
}

/// Context-specific constructed tag `[n]` around `content` (EXPLICIT, or IMPLICIT of a constructed type).
pub fn ctx(n: u8, content: &[u8]) -> Vec<u8> {
    tlv(0xa0 | n, content)
}

/// OBJECT IDENTIFIER from its dotted form (only for the constants of this crate, which the tests pin).
pub fn oid(dotted: &str) -> Vec<u8> {
    let arcs: Vec<u64> = dotted.split('.').filter_map(|a| a.parse().ok()).collect();
    let mut body = Vec::new();
    if arcs.len() >= 2 {
        push_base128(&mut body, arcs[0] * 40 + arcs[1]);
        for a in &arcs[2..] {
            push_base128(&mut body, *a);
        }
    }
    tlv(0x06, &body)
}

fn push_base128(out: &mut Vec<u8>, mut v: u64) {
    let mut tmp = vec![(v & 0x7f) as u8];
    v >>= 7;
    while v > 0 {
        tmp.push(0x80 | (v & 0x7f) as u8);
        v >>= 7;
    }
    tmp.reverse();
    out.extend_from_slice(&tmp);
}

/// NULL.
pub fn null() -> Vec<u8> {
    vec![0x05, 0x00]
}

/// OCTET STRING.
pub fn octets(b: &[u8]) -> Vec<u8> {
    tlv(0x04, b)
}

/// BIT STRING without unused bits.
pub fn bits(b: &[u8]) -> Vec<u8> {
    let mut c = Vec::with_capacity(b.len() + 1);
    c.push(0);
    c.extend_from_slice(b);
    tlv(0x03, &c)
}

/// INTEGER from big-endian magnitude bytes (non-negative).
pub fn uint(be: &[u8]) -> Vec<u8> {
    let skip = be.iter().take_while(|b| **b == 0).count();
    let mut body: Vec<u8> = be[skip.min(be.len().saturating_sub(1))..].to_vec();
    if body.is_empty() {
        body.push(0);
    }
    if body[0] & 0x80 != 0 {
        body.insert(0, 0);
    }
    tlv(0x02, &body)
}

/// INTEGER of a small number.
pub fn small(n: u64) -> Vec<u8> {
    uint(&n.to_be_bytes())
}

/// UTF8String.
pub fn utf8(s: &str) -> Vec<u8> {
    tlv(0x0c, s.as_bytes())
}

/// AlgorithmIdentifier with NULL parameters.
pub fn alg(dotted: &str) -> Vec<u8> {
    seq(&[&oid(dotted), &null()])
}

/// One TLV read from DER.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tlv<'a> {
    /// The identifier octet.
    pub tag: u8,
    /// The content octets.
    pub content: &'a [u8],
    /// The whole encoding (tag, length, content).
    pub raw: &'a [u8],
}

/// Reads consecutive TLVs (definite lengths only, as DER requires).
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    /// A reader over `data`.
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// True when everything was read.
    pub fn done(&self) -> bool {
        self.pos >= self.data.len()
    }

    /// The next TLV, `None` at the end or on a malformed encoding.
    pub fn next_tlv(&mut self) -> Option<Tlv<'a>> {
        let start = self.pos;
        let tag = *self.data.get(start)?;
        if tag & 0x1f == 0x1f {
            return None; // high tag numbers do not occur in what we read
        }
        let first = *self.data.get(start + 1)?;
        let (len, head) = if first < 0x80 {
            (first as usize, 2)
        } else {
            let n = (first & 0x7f) as usize;
            if n == 0 || n > 4 {
                return None;
            }
            let mut len = 0usize;
            for i in 0..n {
                len = (len << 8) | *self.data.get(start + 2 + i)? as usize;
            }
            (len, 2 + n)
        };
        let end = start.checked_add(head)?.checked_add(len)?;
        let content = self.data.get(start + head..end)?;
        self.pos = end;
        Some(Tlv {
            tag,
            content,
            raw: &self.data[start..end],
        })
    }

    /// The next TLV, which must carry `tag`.
    pub fn take(&mut self, tag: u8) -> Option<Tlv<'a>> {
        self.next_tlv().filter(|t| t.tag == tag)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn known_encodings() {
        assert_eq!(
            oid("2.16.840.1.101.3.4.2.1"),
            [0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01]
        );
        assert_eq!(
            oid("1.3.6.1.4.1.311.2.1.4"),
            [0x06, 0x0a, 0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x02, 0x01, 0x04]
        );
        assert_eq!(
            oid("1.2.840.113549.1.7.2"),
            [0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02]
        );
        assert_eq!(small(1), [0x02, 0x01, 0x01]);
        assert_eq!(small(0), [0x02, 0x01, 0x00]);
        assert_eq!(uint(&[0x80]), [0x02, 0x02, 0x00, 0x80]);
        assert_eq!(uint(&[0, 0, 5]), [0x02, 0x01, 0x05]);
        let long = tlv(0x04, &[0u8; 300]);
        assert_eq!(&long[..4], &[0x04, 0x82, 0x01, 0x2c]);
    }

    #[test]
    fn set_of_is_sorted_and_reader_round_trips() {
        let s = set_of(vec![vec![0x04, 0x01, 0x02], vec![0x02, 0x01, 0x09]]);
        assert_eq!(s, [0x31, 0x06, 0x02, 0x01, 0x09, 0x04, 0x01, 0x02]);
        let mut r = Reader::new(&s);
        let t = r.take(0x31).map(|t| t.content.to_vec()).unwrap_or_default();
        assert!(r.done());
        let mut inner = Reader::new(&t);
        assert_eq!(inner.take(0x02).map(|t| t.content), Some(&[9u8][..]));
        assert_eq!(inner.take(0x04).map(|t| t.content), Some(&[2u8][..]));
        assert!(inner.next_tlv().is_none());
        assert!(Reader::new(&[0x30, 0x85, 0, 0, 0, 0, 1])
            .next_tlv()
            .is_none());
        assert!(Reader::new(&[0x30, 0x05, 0]).next_tlv().is_none());
    }
}
