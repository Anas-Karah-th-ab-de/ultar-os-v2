//! The readable device code `UGK-XXXX-XXXX-XXXX-C`: 60 bits derived from the installation secret
//! in Crockford base32, then one Damm check symbol against typing errors.

use crate::base32;
use crate::check::{damm32, damm32_valid};
use crate::secret::Secret;
use std::fmt;

const LABEL: &str = "ultar-ugk-v1";
const PREFIX: &str = "UGK";
/// Number of base32 symbols carrying the code (60 bits).
pub const BODY_SYMBOLS: usize = 12;

/// The device code. Compare and store it in this form; [`fmt::Display`] gives the dashed text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceCode([u8; BODY_SYMBOLS + 1]);

impl DeviceCode {
    /// The code of the installation that owns `secret`.
    pub fn of(secret: &Secret) -> Self {
        let digest = secret.derive(LABEL, b"");
        let body = base32::groups(&digest, BODY_SYMBOLS);
        let mut symbols = [0u8; BODY_SYMBOLS + 1];
        symbols[..BODY_SYMBOLS].copy_from_slice(&body);
        symbols[BODY_SYMBOLS] = damm32(&body);
        Self(symbols)
    }

    /// Reads a code typed by a person: case, dashes, spaces and the `UGK` prefix are optional,
    /// `I`/`L`/`O` are read as `1`/`1`/`0`. `None` for a wrong length, symbol or check symbol.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let rest = match text.get(..PREFIX.len()) {
            Some(p) if p.eq_ignore_ascii_case(PREFIX) => &text[PREFIX.len()..],
            _ => text,
        };
        let values = rest
            .chars()
            .filter(|c| *c != '-' && !c.is_whitespace())
            .map(base32::value)
            .collect::<Option<Vec<u8>>>()?;
        let symbols: [u8; BODY_SYMBOLS + 1] = values.try_into().ok()?;
        damm32_valid(&symbols).then_some(Self(symbols))
    }
}

impl fmt::Display for DeviceCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(PREFIX)?;
        for (i, v) in self.0.iter().enumerate() {
            if i % 4 == 0 {
                f.write_str("-")?;
            }
            write!(f, "{}", base32::symbol(*v))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(seed: u8) -> DeviceCode {
        DeviceCode::of(&Secret::from_bytes([seed; 32]))
    }

    #[test]
    fn format_and_round_trip() {
        let c = code(1);
        let text = c.to_string();
        assert_eq!(text.len(), "UGK-XXXX-XXXX-XXXX-C".len());
        assert!(text.starts_with("UGK-"));
        assert_eq!(DeviceCode::parse(&text), Some(c));
        assert_eq!(
            DeviceCode::parse(&text.to_lowercase().replace('-', " ")),
            Some(c)
        );
        assert_eq!(DeviceCode::parse(&text[4..]), Some(c));
    }

    #[test]
    fn typing_errors_are_refused() {
        let text = code(2).to_string();
        let mut wrong: Vec<char> = text.chars().collect();
        let i = 5;
        wrong[i] = if wrong[i] == 'A' { 'B' } else { 'A' };
        assert_eq!(DeviceCode::parse(&wrong.iter().collect::<String>()), None);
        assert_eq!(DeviceCode::parse(&text[..text.len() - 1]), None);
        assert_eq!(DeviceCode::parse("UGK-UUUU-UUUU-UUUU-U"), None);
    }

    #[test]
    fn known_vector_stays_fixed() {
        // Pins the derivation: a change here changes every device code in the field.
        assert_eq!(code(0).to_string(), "UGK-W12W-8MBM-5BK7-W");
        assert_ne!(code(0), code(1));
    }

    #[test]
    fn no_collisions_in_a_large_sample() {
        let mut seen = std::collections::HashSet::new();
        for i in 0u32..200_000 {
            let mut bytes = [0u8; 32];
            bytes[..4].copy_from_slice(&i.to_le_bytes());
            assert!(seen.insert(DeviceCode::of(&Secret::from_bytes(bytes))));
        }
    }
}
