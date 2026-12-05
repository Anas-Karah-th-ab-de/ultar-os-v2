//! Qwen-BPE-Tokenizer (byte-level, GPT-2-Bytezuordnung) aus den GGUF-Metadaten `tokenizer.ggml.*`.
//!
//! Ablauf `encode`: (1) Sondertoken abtrennen (laengste zuerst, wie llama.cpp), (2) Vor-Tokenisierung
//! nach dem Muster von `tokenizer.ggml.pre` (`qwen35`, `qwen2`) – eigene Umsetzung ohne Regex-Bibliothek,
//! Semantik wie ECMAScript (erste passende Alternative, gierig mit Rueckverfolgung), (3) Bytes jedes Worts
//! in GPT-2-Zeichen, (4) BPE: wiederholt das Paar mit dem kleinsten Rang (bei Gleichstand das linke) mischen.

use std::collections::HashMap;

use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

use crate::gguf::Gguf;

/// ggml-Tokentypen (`tokenizer.ggml.token_type`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenType {
    Normal,
    Unknown,
    Control,
    UserDefined,
    Unused,
    Byte,
}

impl TokenType {
    fn from_i64(v: i64) -> Self {
        match v {
            2 => Self::Unknown,
            3 => Self::Control,
            4 => Self::UserDefined,
            5 => Self::Unused,
            6 => Self::Byte,
            _ => Self::Normal,
        }
    }
}

/// Vor-Tokenisierungsmuster
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreTokenizer {
    /// `(?:'[sS]|...)|[^\r\n\p{L}\p{N}]?[\p{L}\p{M}]+|\p{N}| ?[^\s\p{L}\p{M}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+`
    Qwen35,
    /// wie Qwen35, aber ohne `\p{M}` (Buchstaben nur `\p{L}`)
    Qwen2,
}

pub struct Tokenizer {
    pub tokens: Vec<String>,
    pub types: Vec<TokenType>,
    token_to_id: HashMap<String, u32>,
    /// "links rechts" -> Rang
    merges: HashMap<String, u32>,
    /// Sondertoken (Control/UserDefined/Unknown), laengste zuerst
    specials: Vec<(String, u32, TokenType)>,
    pre: PreTokenizer,
    byte_to_char: [char; 256],
    char_to_byte: HashMap<char, u8>,
    pub bos: Option<u32>,
    pub eos: Option<u32>,
    pub add_bos: bool,
}

#[derive(Debug)]
pub struct TokError(pub String);
impl std::fmt::Display for TokError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "tokenizer: {}", self.0)
    }
}
impl std::error::Error for TokError {}

/// GPT-2-Bytezuordnung: druckbare Bytes bleiben, die uebrigen werden auf 256.. verschoben.
fn byte_map() -> [char; 256] {
    let mut m = ['\0'; 256];
    let mut n = 0u32;
    for b in 0..256u32 {
        let keep = (33..=126).contains(&b) || (161..=172).contains(&b) || (174..=255).contains(&b);
        // b < 256 and 255 + n < 512: both are Unicode scalar values (Latin-1, Latin Extended)
        m[b as usize] = if keep {
            char::from(b as u8)
        } else {
            n += 1;
            char::from_u32(255 + n).unwrap_or(char::REPLACEMENT_CHARACTER)
        };
    }
    m
}

// --- Zeichenklassen wie llama.cpp (kollabierte Darstellung, std::regex-\s) ---

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cat {
    Letter,
    Mark,
    Number,
    Space,
    Other,
}

fn cat(c: char) -> Cat {
    let u = c as u32;
    if u < 128 {
        return match c {
            'A'..='Z' | 'a'..='z' => Cat::Letter,
            '0'..='9' => Cat::Number,
            ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r' => Cat::Space,
            _ => Cat::Other,
        };
    }
    if c.is_whitespace() {
        return Cat::Space;
    }
    match c.general_category_group() {
        GeneralCategoryGroup::Letter => Cat::Letter,
        GeneralCategoryGroup::Mark => Cat::Mark,
        GeneralCategoryGroup::Number => Cat::Number,
        _ => Cat::Other,
    }
}

fn is_crlf(c: char) -> bool {
    c == '\r' || c == '\n'
}

/// Zerlegt `cs` in Woerter (Start, Ende) nach dem Qwen-Muster.
pub fn pre_split(cs: &[char], pre: PreTokenizer) -> Vec<(usize, usize)> {
    let cats: Vec<Cat> = cs.iter().map(|&c| cat(c)).collect();
    let marks_are_letters = pre == PreTokenizer::Qwen35;
    // [\p{L}\p{M}] bzw. \p{L}
    let lm = |k: usize| cats[k] == Cat::Letter || (marks_are_letters && cats[k] == Cat::Mark);
    // [^\s\p{L}\p{M}\p{N}] bzw. [^\s\p{L}\p{N}]
    let other = |k: usize| {
        cats[k] != Cat::Space
            && cats[k] != Cat::Letter
            && cats[k] != Cat::Number
            && !(marks_are_letters && cats[k] == Cat::Mark)
    };
    let n = cs.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let end = match_at(cs, &cats, i, &lm, &other);
        debug_assert!(end > i);
        out.push((i, end));
        i = end;
    }
    out
}

fn match_at(
    cs: &[char],
    cats: &[Cat],
    i: usize,
    lm: &dyn Fn(usize) -> bool,
    other: &dyn Fn(usize) -> bool,
) -> usize {
    let n = cs.len();
    // 1) Kontraktionen (Gross/Klein egal)
    if let Some(e) = contraction(cs, i) {
        return e;
    }
    let extend_lm = |mut j: usize| {
        while j < n && lm(j) {
            j += 1;
        }
        j
    };
    // 2) [^\r\n\p{L}\p{N}]?[\p{L}\p{M}]+
    let prefix_ok = !is_crlf(cs[i]) && cats[i] != Cat::Letter && cats[i] != Cat::Number;
    if prefix_ok && i + 1 < n && lm(i + 1) {
        return extend_lm(i + 1);
    }
    if lm(i) {
        return extend_lm(i);
    }
    // 3) \p{N} (einzeln)
    if cats[i] == Cat::Number {
        return i + 1;
    }
    // 4) ' ?[^\s\p{L}\p{M}\p{N}]+[\r\n]*'
    if let Some(e) = punct_run(cs, i, other) {
        return e;
    }
    // Ab hier ist cs[i] Leerraum
    space_run(cs, cats, i)
}

/// 1) Kontraktion `'s|'t|'re|'ve|'m|'ll|'d` ab `i` (Gross/Klein egal): Ende
fn contraction(cs: &[char], i: usize) -> Option<usize> {
    let n = cs.len();
    if cs[i] != '\'' {
        return None;
    }
    for suf in ["s", "t", "re", "ve", "m", "ll", "d"] {
        let l = suf.len();
        if i + l < n
            && cs[i + 1..=i + l]
                .iter()
                .zip(suf.chars())
                .all(|(a, b)| a.to_ascii_lowercase() == b)
        {
            return Some(i + 1 + l);
        }
    }
    None
}

/// 4) ` ?[^\s\p{L}\p{M}\p{N}]+[\r\n]*` ab `i`: Ende
fn punct_run(cs: &[char], i: usize, other: &dyn Fn(usize) -> bool) -> Option<usize> {
    let n = cs.len();
    let start4 = if cs[i] == ' ' && i + 1 < n && other(i + 1) {
        Some(i + 1)
    } else if other(i) {
        Some(i)
    } else {
        None
    };
    if let Some(mut j) = start4 {
        while j < n && other(j) {
            j += 1;
        }
        while j < n && is_crlf(cs[j]) {
            j += 1;
        }
        return Some(j);
    }
    None
}

/// 5)–7) Leerraum ab `i`: Ende
fn space_run(cs: &[char], cats: &[Cat], i: usize) -> usize {
    let n = cs.len();
    let mut j = i;
    while j < n && cats[j] == Cat::Space {
        j += 1;
    }
    debug_assert!(j > i);
    // 5) \s*[\r\n]+  -> bis hinter den letzten Zeilenumbruch im Leerraumlauf
    if let Some(p) = (i..j).rev().find(|&k| is_crlf(cs[k])) {
        return p + 1;
    }
    // 6) \s+(?!\S)
    if j == n {
        return j;
    }
    if j - 1 > i {
        return j - 1;
    }
    // 7) \s+
    j
}

/// Sondertoken (Steuer-, Nutzer-, Unbekannt-Token mit Text): laengste zuerst, bei gleicher Laenge nach ID
fn specials(tokens: &[String], types: &[TokenType]) -> Vec<(String, u32, TokenType)> {
    let mut specials: Vec<(String, u32, TokenType)> = tokens
        .iter()
        .zip(types)
        .enumerate()
        .filter(|(_, (t, ty))| {
            !t.is_empty()
                && matches!(
                    ty,
                    TokenType::Control | TokenType::UserDefined | TokenType::Unknown
                )
        })
        .map(|(i, (t, ty))| (t.clone(), i as u32, *ty))
        .collect();
    // laengste zuerst; bei gleicher Laenge stabile Reihenfolge nach ID
    specials.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.1.cmp(&b.1)));
    specials
}

fn arr<'a>(g: &'a Gguf, key: &str) -> Result<&'a [crate::gguf::Value], TokError> {
    g.get(key)
        .and_then(|v| v.as_arr())
        .ok_or_else(|| TokError(format!("{key} fehlt")))
}

impl Tokenizer {
    pub fn from_gguf(g: &Gguf) -> Result<Self, TokError> {
        let pre = Self::kind(g)?;
        let tokens: Vec<String> = arr(g, "tokenizer.ggml.tokens")?
            .iter()
            .map(|v| v.as_str().unwrap_or("").to_string())
            .collect();
        let types: Vec<TokenType> =
            match g.get("tokenizer.ggml.token_type").and_then(|v| v.as_arr()) {
                Some(a) => a
                    .iter()
                    .map(|v| match v {
                        crate::gguf::Value::I32(x) => TokenType::from_i64(*x as i64),
                        other => TokenType::from_i64(other.as_u64().unwrap_or(1) as i64),
                    })
                    .collect(),
                None => vec![TokenType::Normal; tokens.len()],
            };
        let merges: HashMap<String, u32> = arr(g, "tokenizer.ggml.merges")?
            .iter()
            .enumerate()
            .filter_map(|(r, v)| v.as_str().map(|s| (s.to_string(), r as u32)))
            .collect();
        let token_to_id: HashMap<String, u32> = tokens
            .iter()
            .enumerate()
            .map(|(i, t)| (t.clone(), i as u32))
            .collect();
        let specials = specials(&tokens, &types);
        let byte_to_char = byte_map();
        let char_to_byte = byte_to_char
            .iter()
            .enumerate()
            .map(|(b, &c)| (c, b as u8))
            .collect();
        let id = |k: &str| g.get(k).and_then(|v| v.as_u64()).map(|v| v as u32);
        Ok(Tokenizer {
            tokens,
            types,
            token_to_id,
            merges,
            specials,
            pre,
            byte_to_char,
            char_to_byte,
            bos: id("tokenizer.ggml.bos_token_id"),
            eos: id("tokenizer.ggml.eos_token_id"),
            add_bos: g
                .get("tokenizer.ggml.add_bos_token")
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                != 0,
        })
    }

    /// Tokenizer-Modell (nur gpt2) und Vor-Tokenisierung
    fn kind(g: &Gguf) -> Result<PreTokenizer, TokError> {
        let model = g
            .get("tokenizer.ggml.model")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if model != "gpt2" {
            return Err(TokError(format!(
                "Tokenizer-Modell {model} nicht unterstuetzt"
            )));
        }
        let pre_name = g
            .get("tokenizer.ggml.pre")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        match pre_name {
            "qwen35" => Ok(PreTokenizer::Qwen35),
            "qwen2" => Ok(PreTokenizer::Qwen2),
            p => Err(TokError(format!(
                "Vor-Tokenisierung {p} nicht unterstuetzt"
            ))),
        }
    }

    pub fn n_vocab(&self) -> usize {
        self.tokens.len()
    }

    pub fn token_id(&self, text: &str) -> Option<u32> {
        self.token_to_id.get(text).copied()
    }

    /// Text -> Token-IDs. `parse_special`: Control-Token im Text erkennen (UserDefined immer).
    pub fn encode(&self, text: &str, parse_special: bool) -> Vec<u32> {
        let mut out = Vec::new();
        if self.add_bos {
            if let Some(b) = self.bos {
                out.push(b);
            }
        }
        for frag in self.partition(text, parse_special) {
            match frag {
                Frag::Token(id) => out.push(id),
                Frag::Raw(s) => self.encode_raw(s, &mut out),
            }
        }
        out
    }

    fn partition<'a>(&self, text: &'a str, parse_special: bool) -> Vec<Frag<'a>> {
        let mut frags = vec![Frag::Raw(text)];
        for (st, id, ty) in &self.specials {
            if !parse_special && matches!(ty, TokenType::Control | TokenType::Unknown) {
                continue;
            }
            let mut next = Vec::with_capacity(frags.len());
            for f in frags {
                match f {
                    Frag::Raw(s) if s.contains(st.as_str()) => {
                        let mut rest = s;
                        while let Some(p) = rest.find(st.as_str()) {
                            if p > 0 {
                                next.push(Frag::Raw(&rest[..p]));
                            }
                            next.push(Frag::Token(*id));
                            rest = &rest[p + st.len()..];
                        }
                        if !rest.is_empty() {
                            next.push(Frag::Raw(rest));
                        }
                    }
                    other => next.push(other),
                }
            }
            frags = next;
        }
        frags
    }

    fn encode_raw(&self, text: &str, out: &mut Vec<u32>) {
        let cs: Vec<char> = text.chars().collect();
        let mut buf = [0u8; 4];
        for (a, b) in pre_split(&cs, self.pre) {
            let mut word = String::new();
            for &c in &cs[a..b] {
                for &byte in c.encode_utf8(&mut buf).as_bytes() {
                    word.push(self.byte_to_char[byte as usize]);
                }
            }
            self.bpe_word(&word, out);
        }
    }

    fn rank(&self, l: &str, r: &str) -> Option<u32> {
        let mut k = String::with_capacity(l.len() + r.len() + 1);
        k.push_str(l);
        k.push(' ');
        k.push_str(r);
        self.merges.get(&k).copied()
    }

    /// BPE eines byte-kodierten Worts
    fn bpe_word(&self, word: &str, out: &mut Vec<u32>) {
        let mut syms: Vec<String> = word.chars().map(|c| c.to_string()).collect();
        loop {
            let mut best: Option<(u32, usize)> = None;
            for i in 0..syms.len().saturating_sub(1) {
                if let Some(r) = self.rank(&syms[i], &syms[i + 1]) {
                    if best.is_none_or(|(br, _)| r < br) {
                        best = Some((r, i));
                    }
                }
            }
            let Some((_, i)) = best else { break };
            let right = syms.remove(i + 1);
            syms[i].push_str(&right);
        }
        for s in syms {
            match self.token_to_id.get(&s) {
                Some(&id) => out.push(id),
                None => {
                    // Rueckfall: jedes Zeichen einzeln (wie llama.cpp, falls vorhanden)
                    for c in s.chars() {
                        if let Some(&id) = self.token_to_id.get(&c.to_string()) {
                            out.push(id);
                        }
                    }
                }
            }
        }
    }

    /// Rohbytes eines Tokens. Sondertoken nur mit `special`.
    pub fn token_bytes(&self, id: u32, special: bool) -> Vec<u8> {
        let i = id as usize;
        if i >= self.tokens.len() {
            return Vec::new();
        }
        match self.types[i] {
            TokenType::Control | TokenType::Unknown | TokenType::Unused => {
                if special {
                    self.tokens[i].as_bytes().to_vec()
                } else {
                    Vec::new()
                }
            }
            TokenType::UserDefined => self.tokens[i].as_bytes().to_vec(),
            _ => self.tokens[i]
                .chars()
                .map(|c| match self.char_to_byte.get(&c) {
                    Some(&b) => vec![b],
                    None => c.to_string().into_bytes(),
                })
                .flatten()
                .collect(),
        }
    }

    pub fn decode(&self, ids: &[u32], special: bool) -> String {
        let bytes: Vec<u8> = ids
            .iter()
            .flat_map(|&id| self.token_bytes(id, special))
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

enum Frag<'a> {
    Raw(&'a str),
    Token(u32),
}

/// Chat-Nachricht fuer die ChatML-Vorlage
pub struct ChatMsg<'a> {
    pub role: &'a str,
    pub content: &'a str,
}

/// ChatML-Vorlage (Qwen): `<|im_start|>rolle\ninhalt<|im_end|>\n` je Nachricht, danach optional der
/// Antwortbeginn `<|im_start|>assistant\n` + `<think>\n` (Denkmodus) bzw. `<think>\n\n</think>\n\n` (ohne).
/// System-/Werkzeugteile der vollen Jinja-Vorlage sind nicht nachgebildet.
pub fn chatml(msgs: &[ChatMsg], add_generation_prompt: bool, enable_thinking: bool) -> String {
    let mut s = String::new();
    for m in msgs {
        s.push_str("<|im_start|>");
        s.push_str(m.role);
        s.push('\n');
        s.push_str(m.content);
        s.push_str("<|im_end|>\n");
    }
    if add_generation_prompt {
        s.push_str("<|im_start|>assistant\n");
        // wie die Vorlage in der GGUF (Qwen3.6): Denkblock offen bzw. leer geschlossen
        if enable_thinking {
            s.push_str("<think>\n");
        } else {
            s.push_str("<think>\n\n</think>\n\n");
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str, pre: PreTokenizer) -> Vec<String> {
        let cs: Vec<char> = s.chars().collect();
        pre_split(&cs, pre)
            .into_iter()
            .map(|(a, b)| cs[a..b].iter().collect())
            .collect()
    }

    #[test]
    fn split_basic() {
        assert_eq!(
            words("Hello world's  end\n\n x", PreTokenizer::Qwen35),
            vec!["Hello", " world", "'s", " ", " end", "\n\n", " x"]
        );
        assert_eq!(words("a  b", PreTokenizer::Qwen35), vec!["a", " ", " b"]);
        assert_eq!(
            words("x = 123;", PreTokenizer::Qwen35),
            vec!["x", " =", " ", "1", "2", "3", ";"]
        );
        assert_eq!(words("end  ", PreTokenizer::Qwen35), vec!["end", "  "]);
    }

    #[test]
    fn byte_map_bijective() {
        let m = byte_map();
        let mut v: Vec<u32> = m.iter().map(|&c| c as u32).collect();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), 256);
        assert_eq!(m[b' ' as usize], '\u{120}');
    }

    #[test]
    fn chatml_format() {
        let s = chatml(
            &[ChatMsg {
                role: "user",
                content: "Hi",
            }],
            true,
            true,
        );
        assert_eq!(
            s,
            "<|im_start|>user\nHi<|im_end|>\n<|im_start|>assistant\n<think>\n"
        );
        let s = chatml(
            &[ChatMsg {
                role: "user",
                content: "Hi",
            }],
            true,
            false,
        );
        assert!(s.ends_with("assistant\n<think>\n\n</think>\n\n"));
    }
}
