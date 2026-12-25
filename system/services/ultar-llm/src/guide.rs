//! Wächter für genau ein JSON-Objekt, Byte für Byte – dieselbe Sprache wie `JSON_GBNF` (llama.cpp
//! `grammars/json.gbnf`): Wurzel ist ein Objekt, Leerraum zwischen den Teilen höchstens `" "` oder ein
//! Zeilenumbruch mit bis zu 20 Leerzeichen/Tabs, in einem Schlüssel keine geschweifte und keine spitze Klammer. Abweichung: Exponenten sind gewöhnliche JSON-Exponenten
//! (die GBNF lässt nach der ersten Ziffer nur 1–9 zu); Zahlen sind auf 16 Ziffern je Teil begrenzt.
//!
//! Der Rechenkern `infer` fragt je Token, ob es passt (`allows`), und wählt sonst das beste passende aus
//! den Logits – so bleibt die Spekulation (MTP) auch für die JSON-Antworten des Helfers eingeschaltet.

/// Höchste Schachtelungstiefe
const MAX_DEPTH: usize = 32;
/// Höchste Ziffern je Zahlteil
const MAX_DIGITS: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expect {
    /// Anfang: nur `{`
    Root,
    /// Wert (nach `:` oder `,` im Feld)
    Value,
    /// nach `{`: Schlüssel oder `}`
    KeyOrEnd,
    /// nach `,` im Objekt: Schlüssel
    Key,
    Colon,
    /// nach einem Wert im Objekt
    ObjNext,
    /// nach `[`: Wert oder `]`
    ValueOrEnd,
    /// nach einem Wert im Feld
    ArrNext,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Num {
    Minus,
    Zero,
    Int,
    Dot,
    Frac,
    E,
    ESign,
    Exp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Expect(Expect),
    /// in einer Zeichenkette; `esc`: 0 normal, 1 nach `\`, 2..=5 noch so viele Hex-Ziffern minus 1
    Str {
        key: bool,
        esc: u8,
    },
    Num {
        st: Num,
        digits: u8,
    },
    Lit {
        word: &'static [u8],
        at: u8,
    },
    Done,
}

/// Leerraum seit dem letzten Zeichen, das kein Leerraum war
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gap {
    None,
    Space,
    Newline(u8),
}

#[derive(Clone, Debug)]
pub struct Json {
    stack: Vec<u8>,
    mode: Mode,
    gap: Gap,
}

impl Default for Json {
    fn default() -> Self {
        Self::new()
    }
}

impl Json {
    pub fn new() -> Self {
        Json {
            stack: Vec::new(),
            mode: Mode::Expect(Expect::Root),
            gap: Gap::None,
        }
    }

    /// Ist das Objekt vollständig (dann darf das Ende-Token kommen)?
    pub fn done(&self) -> bool {
        self.mode == Mode::Done
    }

    /// Passen alle Bytes? Ändert den Zustand nur dann.
    pub fn feed_all(&mut self, bytes: &[u8]) -> bool {
        let mut t = self.clone();
        if bytes.iter().all(|&b| t.feed(b)) {
            *self = t;
            true
        } else {
            false
        }
    }

    /// Würden alle Bytes passen?
    pub fn would_accept(&self, bytes: &[u8]) -> bool {
        let mut t = self.clone();
        bytes.iter().all(|&b| t.feed(b))
    }

    /// Ein Byte; `false`: passt nicht (Zustand dann unbestimmt – nur über `feed_all` nutzen)
    fn feed(&mut self, b: u8) -> bool {
        match self.mode {
            Mode::Str { key, esc } => self.string(b, key, esc),
            Mode::Num { st, digits } => self.number(b, st, digits),
            Mode::Lit { word, at } => {
                if word[at as usize] != b {
                    return false;
                }
                if at as usize + 1 == word.len() {
                    self.value_done();
                } else {
                    self.mode = Mode::Lit { word, at: at + 1 };
                }
                true
            }
            Mode::Expect(e) => self.structural(b, Some(e)),
            Mode::Done => self.structural(b, None),
        }
    }

    /// Leerraum (höchstens eine Lücke je Stelle) oder das nächste Zeichen der Struktur
    fn structural(&mut self, b: u8, e: Option<Expect>) -> bool {
        // Wurzel ohne Leerraum davor (wie die GBNF)
        if e == Some(Expect::Root) && b != b'{' {
            return false;
        }
        match (b, self.gap) {
            (b' ', Gap::None) => {
                self.gap = Gap::Space;
                return true;
            }
            (b'\n', Gap::None) => {
                self.gap = Gap::Newline(0);
                return true;
            }
            (b' ' | b'\t', Gap::Newline(n)) if n < 20 => {
                self.gap = Gap::Newline(n + 1);
                return true;
            }
            (b' ' | b'\t' | b'\n' | b'\r', _) => return false,
            _ => {}
        }
        let Some(e) = e else {
            return false;
        };
        self.gap = Gap::None;
        match (e, b) {
            (Expect::Root | Expect::Value | Expect::ValueOrEnd, b'{') => self.open(b'{'),
            (Expect::Value | Expect::ValueOrEnd, b'[') => self.open(b'['),
            (Expect::KeyOrEnd, b'}') | (Expect::ObjNext, b'}') => self.close(b'{'),
            (Expect::ValueOrEnd, b']') | (Expect::ArrNext, b']') => self.close(b'['),
            (Expect::Value | Expect::ValueOrEnd, _) => self.scalar(b),
            (Expect::KeyOrEnd | Expect::Key, b'"') => {
                self.mode = Mode::Str { key: true, esc: 0 };
                true
            }
            (Expect::Colon, b':') => {
                self.mode = Mode::Expect(Expect::Value);
                true
            }
            (Expect::ObjNext, b',') => {
                self.mode = Mode::Expect(Expect::Key);
                true
            }
            (Expect::ArrNext, b',') => {
                self.mode = Mode::Expect(Expect::Value);
                true
            }
            _ => false,
        }
    }

    fn scalar(&mut self, b: u8) -> bool {
        self.mode = match b {
            b'"' => Mode::Str { key: false, esc: 0 },
            b'-' => Mode::Num {
                st: Num::Minus,
                digits: 0,
            },
            b'0' => Mode::Num {
                st: Num::Zero,
                digits: 1,
            },
            b'1'..=b'9' => Mode::Num {
                st: Num::Int,
                digits: 1,
            },
            b't' => Mode::Lit {
                word: b"true",
                at: 1,
            },
            b'f' => Mode::Lit {
                word: b"false",
                at: 1,
            },
            b'n' => Mode::Lit {
                word: b"null",
                at: 1,
            },
            _ => return false,
        };
        true
    }

    fn open(&mut self, c: u8) -> bool {
        if self.stack.len() >= MAX_DEPTH {
            return false;
        }
        self.stack.push(c);
        self.mode = Mode::Expect(if c == b'{' {
            Expect::KeyOrEnd
        } else {
            Expect::ValueOrEnd
        });
        true
    }

    fn close(&mut self, c: u8) -> bool {
        if self.stack.pop() != Some(c) {
            return false;
        }
        self.value_done();
        true
    }

    /// Ein Wert ist zu Ende: weiter im umgebenden Objekt/Feld oder fertig
    fn value_done(&mut self) {
        self.mode = match self.stack.last() {
            None => Mode::Done,
            Some(b'{') => Mode::Expect(Expect::ObjNext),
            Some(_) => Mode::Expect(Expect::ArrNext),
        };
    }

    fn string(&mut self, b: u8, key: bool, esc: u8) -> bool {
        let esc = match esc {
            0 => match b {
                b'"' => {
                    if key {
                        self.mode = Mode::Expect(Expect::Colon);
                    } else {
                        self.value_done();
                    }
                    return true;
                }
                b'\\' => 1,
                0x00..=0x1F | 0x7F => return false,
                b'{' | b'}' | b'<' | b'>' if key => return false,
                _ => 0,
            },
            1 => match b {
                b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => 0,
                b'u' => 5,
                _ => return false,
            },
            n => {
                if !b.is_ascii_hexdigit() {
                    return false;
                }
                if n == 2 {
                    0
                } else {
                    n - 1
                }
            }
        };
        self.mode = Mode::Str { key, esc };
        true
    }

    fn number(&mut self, b: u8, st: Num, digits: u8) -> bool {
        let digit = b.is_ascii_digit();
        let next = match (st, b) {
            (Num::Minus, b'0') => Some((Num::Zero, 1)),
            (Num::Minus, _) if digit => Some((Num::Int, 1)),
            (Num::Int, _) if digit => Some((Num::Int, digits + 1)),
            (Num::Zero | Num::Int, b'.') => Some((Num::Dot, 0)),
            (Num::Dot | Num::Frac, _) if digit => Some((Num::Frac, digits + 1)),
            (Num::Zero | Num::Int | Num::Frac, b'e' | b'E') => Some((Num::E, 0)),
            (Num::E, b'+' | b'-') => Some((Num::ESign, 0)),
            (Num::E | Num::ESign | Num::Exp, _) if digit => Some((Num::Exp, digits + 1)),
            _ => None,
        };
        match next {
            Some((_, d)) if d > MAX_DIGITS => false,
            Some((st, digits)) => {
                self.mode = Mode::Num { st, digits };
                true
            }
            None => {
                // Ende der Zahl: nur in einem vollständigen Zustand, dann gilt das Byte der Struktur
                if !matches!(st, Num::Zero | Num::Int | Num::Frac | Num::Exp) {
                    return false;
                }
                self.value_done();
                self.feed(b)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(s: &str) -> bool {
        let mut j = Json::new();
        j.feed_all(s.as_bytes()) && j.done()
    }

    fn prefix(s: &str) -> bool {
        Json::new().would_accept(s.as_bytes())
    }

    #[test]
    fn gueltige_objekte() {
        for s in [
            "{}",
            "{\"say\":\"hallo\"}",
            "{\"a\": 1, \"b\": [true, false, null, -0.5e+3, \"x\\n\\u00e4\"]}",
            "{\n  \"tool\": \"open\",\n  \"args\": {\"path\": \"/data\"}\n}",
            "{\"say\":\"مرحبا – ä\"} ",
            "{\"n\":0}",
            "{\"n\":[]}",
        ] {
            assert!(ok(s), "{s}");
        }
    }

    #[test]
    fn ungueltiges_wird_abgelehnt() {
        for s in [
            " {}",
            "[]",
            "\"x\"",
            "{\"a\" 1}",
            "{\"a\":01}",
            "{\"a\":1,}",
            "{a:1}",
            "{\"a\":tru}",
            "{\"a\":\"\x01\"}",
            "{\"a\":\"\\x\"}",
            "{}  ",
            "{}\n\n",
            "{} x",
            "{\"a\":1}}",
        ] {
            assert!(!ok(s), "{s}");
        }
    }

    #[test]
    fn anfaenge_und_ende() {
        assert!(prefix("{\"say\":\"hal"));
        assert!(!prefix(" "), "kein Leerraum vor der Wurzel");
        assert!(!prefix("\n"));
        assert!(prefix("{\"a\":-"));
        assert!(prefix("{\"a\":12"));
        assert!(!prefix("{\"a\":-x"));
        let mut j = Json::new();
        assert!(j.feed_all(b"{\"a\":12"));
        assert!(!j.done());
        assert!(j.feed_all(b"}"));
        assert!(j.done());
        // abgelehnte Bytes ändern den Zustand nicht
        assert!(!j.feed_all(b"x"));
        assert!(j.done());
    }

    /// Qwen3 1.7B schrieb `"args":{"}}</think> …`, wo es `"args":{}` meinte (25.12.2026)
    #[test]
    fn in_einem_schluessel_steht_keine_klammer() {
        assert!(prefix(r#"{"tool":"tasks","args":{""#));
        assert!(!prefix(r#"{"tool":"tasks","args":{"}"#));
        assert!(!prefix(r#"{"tool":"tasks","args":{"x</think>"#));
        assert!(ok(r#"{"tool":"tasks","args":{"":"{}<>"}}"#));
    }

    #[test]
    fn leerraum_ist_begrenzt() {
        assert!(ok("{\n\t\t\"a\":1}"));
        assert!(!ok(&format!("{{\n{}\"a\":1}}", " ".repeat(21))));
        assert!(!ok("{  \"a\":1}"));
    }

    #[test]
    fn tiefe_ist_begrenzt() {
        let deep = format!("{{\"a\":{}1{}}}", "[".repeat(31), "]".repeat(31));
        assert!(ok(&deep));
        let too = format!("{{\"a\":{}1{}}}", "[".repeat(32), "]".repeat(32));
        assert!(!ok(&too));
    }
}
