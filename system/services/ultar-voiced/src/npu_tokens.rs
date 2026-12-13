//! What the NPU whisper networks need besides the networks: their description
//! (`whisper-<name>.json` of `tools/npu/whisper.py`), the byte-level tokens of `vocab.json`,
//! and the guard against greedy decoding that repeats itself.

use crate::engine::EngineError;

/// What `tools/npu/whisper.py` writes next to the networks (`whisper-<name>.json`).
#[derive(serde::Deserialize, Debug, Clone)]
pub struct Meta {
    pub layers: usize,
    pub heads: usize,
    pub head_dim: usize,
    pub mel: usize,
    pub slots: usize,
    pub sot: i64,
    pub eot: i64,
    pub transcribe: i64,
    pub no_timestamps: i64,
    pub languages: std::collections::HashMap<String, i64>,
    pub suppress: Vec<i64>,
    pub begin_suppress: Vec<i64>,
}

/// GPT-2's byte-level alphabet: every byte as a printable character.
pub(crate) fn byte_of_char() -> std::collections::HashMap<char, u8> {
    let mut bytes: Vec<u32> = (33..127).chain(161..173).chain(174..256).collect();
    let mut chars = bytes.clone();
    let mut extra = 0;
    for b in 0..256u32 {
        if !bytes.contains(&b) {
            bytes.push(b);
            chars.push(256 + extra);
            extra += 1;
        }
    }
    chars
        .into_iter()
        .zip(bytes)
        .filter_map(|(c, b)| Some((char::from_u32(c)?, u8::try_from(b).ok()?)))
        .collect()
}

/// The bytes of every token id, from `vocab.json` (token → id).
pub fn read_vocab(json: &[u8]) -> Result<Vec<Vec<u8>>, EngineError> {
    let map: std::collections::HashMap<String, usize> =
        serde_json::from_slice(json).map_err(|_| EngineError::Failed("vocab".into()))?;
    let table = byte_of_char();
    let mut out = vec![Vec::new(); map.values().max().map_or(0, |m| m + 1)];
    for (token, id) in map {
        out[id] = token
            .chars()
            .filter_map(|c| table.get(&c).copied())
            .collect();
    }
    Ok(out)
}

/// Greedy decoding can fall into a loop ("x x x x …"): when the tokens end in the same block
/// three times in a row (a single token four times), the length that keeps it once.
pub fn looping(tokens: &[i64]) -> Option<usize> {
    let n = tokens.len();
    (1..=16).find_map(|p| {
        let times = if p == 1 { 4 } else { 3 };
        if n < times * p {
            return None;
        }
        let last = &tokens[n - p..];
        (1..times)
            .all(|k| &tokens[n - (k + 1) * p..n - k * p] == last)
            .then_some(n - (times - 1) * p)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_level_tokens_decode_to_utf8() {
        let vocab = read_vocab(r#"{"Hello": 0, "Ġworld": 1, "ØŃ": 2}"#.as_bytes()).unwrap();
        assert_eq!(vocab[0], b"Hello");
        assert_eq!(vocab[1], b" world");
        assert_eq!(String::from_utf8(vocab[2].clone()).unwrap(), "ح");
        assert_eq!(byte_of_char().len(), 256);
    }

    #[test]
    fn loops_are_cut_to_one_round() {
        assert_eq!(looping(&[1, 2, 3]), None);
        assert_eq!(looping(&[5, 7, 7, 7]), None);
        assert_eq!(looping(&[5, 7, 7, 7, 7]), Some(2));
        assert_eq!(looping(&[9, 1, 2, 1, 2, 1, 2]), Some(3));
        assert_eq!(looping(&[1, 2, 3, 1, 2, 3, 1, 2, 3]), Some(3));
        assert_eq!(looping(&[1, 2, 1, 2]), None);
    }
}
