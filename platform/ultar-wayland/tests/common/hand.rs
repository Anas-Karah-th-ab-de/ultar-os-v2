//! What a person does with a program on the screen of the tests: keys, words, waiting for a window.

use super::Harness;
use std::time::Duration;

/// Key codes the tests press.
pub const CTRL: u16 = 29;
pub const SHIFT: u16 = 42;

/// How long a real program may take for something.
pub const LONG: Duration = Duration::from_secs(60);

/// Left, top, right and bottom edge on the screen.
pub type Edges = (u32, u32, u32, u32);

/// Whether two pixels differ more than the shadow of a window makes them (4 on the dark ground of
/// the tests, its title bar 22).
fn apart(a: u32, b: u32) -> bool {
    let mut both = a.to_le_bytes().into_iter().zip(b.to_le_bytes());
    both.any(|(a, b)| a.abs_diff(b) > 12)
}

impl Harness {
    /// Types a word (letters and spaces) in the English layout.
    pub fn write(&mut self, word: &str) {
        const ROWS: [(&str, u16); 3] = [("qwertyuiop", 16), ("asdfghjkl", 30), ("zxcvbnm", 44)];
        for c in word.chars() {
            let key = ROWS
                .iter()
                .find_map(|(row, first)| Some(first + row.find(c)? as u16));
            self.tap(key.unwrap_or(57));
            self.pump(40);
        }
    }

    /// Presses `key` while `modifiers` are held.
    pub fn with(&mut self, modifiers: &[u16], key: u16) {
        modifiers.iter().for_each(|m| self.key(*m, true));
        self.tap(key);
        modifiers.iter().rev().for_each(|m| self.key(*m, false));
    }

    /// How many pixels differ clearly from the screen `before`, and the edges around them.
    pub fn changed(&self, before: &[u32]) -> (usize, Edges) {
        let frame = self.frame();
        let width = frame.width();
        let mut n = 0;
        let mut edges = (u32::MAX, u32::MAX, 0, 0);
        for (i, (now, then)) in frame.data().iter().zip(before).enumerate() {
            if apart(*now, *then) {
                let (x, y) = (i as u32 % width, i as u32 / width);
                n += 1;
                edges.0 = edges.0.min(x);
                edges.1 = edges.1.min(y);
                edges.2 = edges.2.max(x);
                edges.3 = edges.3.max(y);
            }
        }
        (n, edges)
    }

    /// Waits until the program's first window is there and has come to rest; its edges.
    pub fn first_window(&mut self, empty: &[u32], what: &str) -> Edges {
        let there = self.pump_until(LONG, |h| h.changed(empty).0 > 60_000);
        self.pump(2500);
        self.shot(what);
        let (n, edges) = self.changed(empty);
        assert!(there, "{what}: no window ({n} pixels)");
        edges
    }
}
