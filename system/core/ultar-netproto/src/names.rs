//! What a name service needs to read of a question to ask the right server (OFFEN-PLAN 8.2b, split
//! DNS): the name and nothing else. Question and answer are passed on as they came, only the number
//! changes; what is not exactly one ordinary question is refused, not guessed at.

/// Longest name (RFC 1035 §3.1).
pub const NAME_MAX: usize = 253;
/// Largest message over UDP (EDNS0 as resolvers ask for it), over TCP 64 KiB.
pub const UDP_MAX: usize = 4096;
const HEAD: usize = 12;

/// Answer codes (RFC 1035 §4.1.1).
pub const SERVFAIL: u8 = 2;
/// Refused.
pub const REFUSED: u8 = 5;

/// A question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// The name asked for, in small letters, without the dot at its end (empty: the root).
    pub name: String,
    /// Where the question ends in the message.
    end: usize,
}

/// Reads the one question of `m`. `None`: an answer, another operation, no or several questions, a
/// name that is none (a pointer, too long, characters that no host name and no service name has).
pub fn question(m: &[u8]) -> Option<Question> {
    let flags = *m.get(2)?;
    if flags & 0xf8 != 0 || m.get(4..6)? != [0, 1] || m.get(6..8)? != [0, 0] {
        return None;
    }
    let (mut at, mut name) = (HEAD, String::new());
    loop {
        let len = usize::from(*m.get(at)?);
        at += 1;
        if len == 0 {
            break;
        }
        let label = m.get(at..at + len).filter(|_| len <= 63)?;
        at += len;
        if !name.is_empty() {
            name.push('.');
        }
        for b in label {
            let ok = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'*');
            name.push(ok.then(|| b.to_ascii_lowercase() as char)?);
        }
        if name.len() > NAME_MAX {
            return None;
        }
    }
    m.get(at..at + 4)?; // type and class
    Some(Question { name, end: at + 4 })
}

impl Question {
    /// Whether the name is `ending` or lies below it (`firma.example`: also `a.firma.example`, not
    /// `meinefirma.example`).
    pub fn under(&self, ending: &str) -> bool {
        let rest = self.name.strip_suffix(ending);
        rest.is_some_and(|r| r.is_empty() || r.ends_with('.'))
    }

    /// Whether `answer` answers this question of the message `asked`: its number (which was `id` on
    /// the way out) and the question itself.
    pub fn answered_by(&self, asked: &[u8], id: u16, answer: &[u8]) -> bool {
        let same = |a: &[u8], b: &[u8]| a.eq_ignore_ascii_case(b);
        answer.len() >= self.end
            && answer[..2] == id.to_be_bytes()
            && answer[2] & 0x80 != 0
            && answer[4..6] == [0, 1]
            && same(&answer[HEAD..self.end], &asked[HEAD..self.end])
    }

    /// The answer "`code`" to the message `asked` it was read from.
    pub fn refusal(&self, asked: &[u8], code: u8) -> Vec<u8> {
        let mut a = asked[..self.end].to_vec();
        a[2] = 0x80 | asked[2] & 1; // an answer; recursion wanted as asked
        a[3] = 0x80 | code; // recursion there
        a[6..HEAD].fill(0);
        a
    }
}

/// Whether `s` can be the ending of names (`firma.example`): small letters, digits and `-`, no empty
/// part, no dot at the ends.
pub fn valid_ending(s: &str) -> bool {
    let ok = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_';
    let label = |l: &str| (1..=63).contains(&l.len()) && l.bytes().all(ok);
    s.len() <= NAME_MAX && s.split('.').all(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(name: &str) -> Vec<u8> {
        let mut m = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 1];
        for l in name.split('.').filter(|l| !l.is_empty()) {
            m.push(l.len() as u8);
            m.extend_from_slice(l.as_bytes());
        }
        m.extend_from_slice(&[0, 0, 1, 0, 1]);
        m.extend_from_slice(&[0, 0, 41, 16, 0, 0, 0, 0, 0, 0, 0]); // EDNS0
        m
    }

    #[test]
    fn the_name_decides_and_only_whole_parts_count() {
        let q = question(&ask("Intern.Firma.Example")).unwrap();
        assert_eq!(q.name, "intern.firma.example");
        assert!(q.under("firma.example") && q.under("intern.firma.example") && q.under("example"));
        assert!(!q.under("rma.example") && !q.under("a.intern.firma.example") && !q.under("firma"));
        assert!(!question(&ask("meinefirma.example"))
            .unwrap()
            .under("firma.example"));
        let root = question(&ask("")).unwrap();
        assert!(root.name.is_empty() && !root.under("example"));
        assert!(question(&ask("_ldap._tcp.firma.example"))
            .unwrap()
            .under("firma.example"));
    }

    #[test]
    fn an_answer_has_the_number_and_the_question() {
        let asked = ask("a.example");
        let q = question(&asked).unwrap();
        let mut good = asked.clone();
        (good[0], good[1], good[2]) = (0xab, 0xcd, 0x81);
        assert!(q.answered_by(&asked, 0xabcd, &good));
        assert!(!q.answered_by(&asked, 0xabce, &good), "another number");
        assert!(
            !q.answered_by(&asked, 0x1234, &asked),
            "a question is no answer"
        );
        let mut other = good.clone();
        other[13] = b'b';
        assert!(!q.answered_by(&asked, 0xabcd, &other), "another name");
        assert!(!q.answered_by(&asked, 0xabcd, &good[..15]), "cut");
        let no = q.refusal(&asked, REFUSED);
        assert_eq!((no[0], no[1], no[3] & 15), (0x12, 0x34, REFUSED));
        assert!(q.answered_by(&asked, 0x1234, &no) && no.len() == q.end);
    }

    #[test]
    fn what_is_no_single_question_is_not_read() {
        let good = ask("a.example");
        for (at, byte) in [
            (2, 0x81),
            (2, 0x28),
            (5, 2),
            (5, 0),
            (7, 1),
            (12, 0xc0),
            (12, 64),
            (13, b' '),
        ] {
            let mut m = good.clone();
            m[at] = byte;
            assert_eq!(question(&m), None, "{at}: {byte:#x}");
        }
        for n in 0..12 + 11 + 4 {
            assert_eq!(question(&good[..n]), None, "{n} bytes");
        }
        let long = vec!["abcdefghi"; 26].join(".");
        assert_eq!(question(&ask(&long)), None);
        // whatever comes: no panic, and what is read ends within the message
        let mut x = 7u32;
        for _ in 0..200_000 {
            let mut m = good.clone();
            for _ in 0..3 {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let i = (x >> 8) as usize % m.len();
                m[i] = (x >> 24) as u8;
            }
            m.truncate(1 + (x >> 4) as usize % m.len());
            if let Some(q) = question(&m) {
                assert!(q.end <= m.len());
                assert!(q.answered_by(
                    &m,
                    u16::from_be_bytes([m[0], m[1]]),
                    &q.refusal(&m, SERVFAIL)
                ));
            }
        }
    }

    #[test]
    fn endings_a_person_may_name() {
        for good in ["firma.example", "local", "a-1.b2", "_tcp.x"] {
            assert!(valid_ending(good), "{good}");
        }
        for bad in [
            "",
            ".",
            "firma.",
            ".firma",
            "a..b",
            "Firma",
            "a b",
            "ü.de",
            "*.x",
            &"a".repeat(64),
        ] {
            assert!(!valid_ending(bad), "{bad}");
        }
    }
}
