//! Manufacturer serial numbers of KM Code Craft devices: `KM1-A0-000123-7`
//! (model, revision, running number, Luhn mod 36 check symbol over all of them).
//! Not an IMEI: IMEIs of the mobile radio come from GSMA-assigned ranges and are only read.

use crate::check::luhn_mod_n;
use std::fmt;

const RADIX: u8 = 36;

fn value(c: char) -> Option<u8> {
    c.to_digit(36).map(|d| d as u8)
}

fn symbol(v: u8) -> char {
    char::from_digit(u32::from(v), 36)
        .unwrap_or('?')
        .to_ascii_uppercase()
}

/// A manufacturer serial number with a correct check symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialNumber {
    model: String,
    revision: String,
    number: u32,
}

impl SerialNumber {
    /// A serial number for `model` (`KM` + 1–3 symbols), `revision` (2 symbols) and `number`
    /// (below 1 000 000). `None` when a part does not fit.
    pub fn new(model: &str, revision: &str, number: u32) -> Option<Self> {
        let model = model.to_ascii_uppercase();
        let revision = revision.to_ascii_uppercase();
        let alnum = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric());
        let fits = model.starts_with("KM")
            && (3..=5).contains(&model.len())
            && alnum(&model)
            && revision.len() == 2
            && alnum(&revision)
            && number < 1_000_000;
        fits.then_some(Self {
            model,
            revision,
            number,
        })
    }

    /// The model (`KM1`).
    pub fn model(&self) -> &str {
        &self.model
    }

    /// The running number.
    pub fn number(&self) -> u32 {
        self.number
    }

    /// Reads `KM1-A0-000123-7`; case does not matter. `None` for a wrong form or check symbol.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().split('-');
        let (model, revision, number, check) =
            (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() || number.len() != 6 || check.chars().count() != 1 {
            return None;
        }
        let serial = Self::new(model, revision, number.parse().ok()?)?;
        (Some(serial.check()) == check.chars().next().map(|c| c.to_ascii_uppercase()))
            .then_some(serial)
    }

    fn check(&self) -> char {
        let body = format!("{}{}{:06}", self.model, self.revision, self.number);
        let values: Vec<u8> = body.chars().filter_map(value).collect();
        symbol(luhn_mod_n(&values, RADIX))
    }
}

impl fmt::Display for SerialNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}-{}-{:06}-{}",
            self.model,
            self.revision,
            self.number,
            self.check()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_refusals() {
        let s = SerialNumber::new("km1", "a0", 123).unwrap();
        let text = s.to_string();
        assert!(text.starts_with("KM1-A0-000123-"));
        assert_eq!(SerialNumber::parse(&text.to_lowercase()), Some(s.clone()));
        let wrong = text.replace("000123", "000124");
        assert_eq!(SerialNumber::parse(&wrong), None);
        assert_eq!(SerialNumber::parse("XX1-A0-000123-0"), None);
        assert_eq!(SerialNumber::new("KM1", "A0", 1_000_000), None);
    }

    #[test]
    fn every_single_symbol_error_is_caught() {
        let text = SerialNumber::new("KM1", "B2", 987_654).unwrap().to_string();
        for (i, c) in text.char_indices() {
            if c == '-' || i == text.len() - 1 {
                continue;
            }
            for r in "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"
                .chars()
                .filter(|r| *r != c)
            {
                let mut wrong = text.clone();
                wrong.replace_range(i..i + 1, &r.to_string());
                assert_eq!(SerialNumber::parse(&wrong), None, "{wrong}");
            }
        }
    }
}
