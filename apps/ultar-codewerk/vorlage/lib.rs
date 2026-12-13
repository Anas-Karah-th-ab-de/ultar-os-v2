//! The app's logic: plain Rust, no files, no network, no window. `code_test` runs its tests
//! (`#[cfg(test)]` below and the files in `tests/`) in the Code-Werkstatt; the window in
//! `src/main.rs` only shows it. Keep every rule of the app here, so it can be tested.

use serde::{Deserialize, Serialize};

/// One entry of the list.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// What the person typed.
    pub text: String,
}

/// The app's state.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct State {
    /// The entries, oldest first.
    pub entries: Vec<Entry>,
}

impl State {
    /// Adds an entry; empty text is refused.
    pub fn add(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        self.entries.push(Entry { text: text.to_owned() });
        true
    }

    /// Removes entry `n` (nothing happens when there is none).
    pub fn remove(&mut self, n: usize) {
        if n < self.entries.len() {
            self.entries.remove(n);
        }
    }

    /// The state as JSON (what the window keeps in the app's data area).
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// A state from JSON; an unreadable text gives an empty state.
    pub fn from_json(text: &str) -> State {
        serde_json::from_str(text).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_and_removes() {
        let mut s = State::default();
        assert!(s.add(" milk "));
        assert!(!s.add("   "));
        assert_eq!(s.entries[0].text, "milk");
        s.remove(0);
        assert!(s.entries.is_empty());
    }

    #[test]
    fn survives_json() {
        let mut s = State::default();
        s.add("bread");
        assert_eq!(State::from_json(&s.to_json()), s);
    }
}
