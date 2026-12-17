//! How quickly a password is guessed – with zxcvbn (MIT, github.com/shssoichiro/zxcvbn-rs, the
//! Rust port of Dropbox's estimator): dictionaries of common passwords, names and words, keyboard
//! rows, repeats, sequences and dates. A password the estimator puts below
//! [`MIN_SCORE`] (guessed within about a million tries) is refused, whatever its length.
//!
//! Only the first [`CHECKED_CHARS`] characters are judged: the estimate costs time with every
//! character, and a password whose first 64 characters are not easy is not easy as a whole.

use std::cell::Cell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// The lowest accepted score of zxcvbn (0–4): 2 means more than about 10^6 guesses are needed.
pub const MIN_SCORE: u8 = 2;
/// How many characters are judged.
pub const CHECKED_CHARS: usize = 64;

/// The estimate of the last password asked about, by a process-local hash of the password and
/// the user's own words – the wizard asks on every key and every frame.
#[derive(Default, Debug)]
pub struct Strength {
    last: Cell<Option<(u64, u8)>>,
}

impl Strength {
    /// The score (0–4) of `password`; `own` are the user's own words (name, device name), which
    /// make a password that contains them weaker.
    pub fn score(&self, password: &str, own: &[&str]) -> u8 {
        let mut hasher = DefaultHasher::new();
        (password, own).hash(&mut hasher);
        let key = hasher.finish();
        if let Some((last, score)) = self.last.get() {
            if last == key {
                return score;
            }
        }
        let score = estimate(password, own);
        self.last.set(Some((key, score)));
        score
    }

    /// Whether `password` is too easy to guess.
    pub fn weak(&self, password: &str, own: &[&str]) -> bool {
        self.score(password, own) < MIN_SCORE
    }
}

/// Only a remembered estimate: two wizards are equal whatever they asked last.
impl PartialEq for Strength {
    fn eq(&self, _: &Strength) -> bool {
        true
    }
}

impl Clone for Strength {
    fn clone(&self) -> Strength {
        Strength::default()
    }
}

/// The zxcvbn score of the first [`CHECKED_CHARS`] characters.
fn estimate(password: &str, own: &[&str]) -> u8 {
    let end = password
        .char_indices()
        .nth(CHECKED_CHARS)
        .map_or(password.len(), |(at, _)| at);
    let own: Vec<&str> = own.iter().copied().filter(|w| !w.is_empty()).collect();
    u8::from(zxcvbn::zxcvbn(&password[..end], &own).score())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_passwords_are_weak() {
        let s = Strength::default();
        for easy in [
            "12345678",
            "password",
            "qwertyui",
            "11111111",
            "Passwort1",
            "abcd1234",
        ] {
            assert!(s.weak(easy, &[]), "{easy}");
        }
    }

    #[test]
    fn the_users_own_words_count() {
        let s = Strength::default();
        assert!(!s.weak("karamelo-2017", &[]));
        assert!(s.weak("karamelo2017", &["karamelo", "ultar-pc"]));
    }

    #[test]
    fn good_passwords_pass_in_every_script() {
        let s = Strength::default();
        for good in [
            "Wolke-Tisch-Fluss",
            "correct horse battery",
            "قمر-بحر-نخلة-٢٧",
            "t8#Kq2!vR",
        ] {
            assert!(!s.weak(good, &[]), "{good}");
        }
    }

    #[test]
    fn long_passwords_are_judged_by_their_start() {
        let s = Strength::default();
        let long = format!("{}{}", "Wolke-Tisch-Fluss-", "x".repeat(300));
        assert!(!s.weak(&long, &[]));
        assert!(s.weak(&"a".repeat(300), &[]));
    }

    #[test]
    fn the_last_answer_is_kept() {
        let s = Strength::default();
        let first = s.score("Wolke-Tisch-Fluss", &["anas"]);
        assert_eq!(s.score("Wolke-Tisch-Fluss", &["anas"]), first);
        assert_eq!(s.score("12345678", &["anas"]), 0);
    }
}
