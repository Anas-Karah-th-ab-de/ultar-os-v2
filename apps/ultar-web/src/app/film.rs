//! Whether the page shows a film: large pictures keep coming by themselves. While one can be
//! seen the screen is neither dimmed nor dark and nothing is locked (`Request::KeepAwake`). The
//! engine says nothing about videos; what counts is what the person sees.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How far back the pictures count.
const SPAN: Duration = Duration::from_secs(4);
/// Pictures within [`SPAN`] that make a film: ten a second. A blinking caret or a page that
/// turns its picture every few seconds is none.
const LEAST: usize = 40;
/// A picture counts when it changes at least this part of the page (1/n): no spinner does.
const PART: u64 = 8;

/// The pictures that came lately.
#[derive(Debug, Default)]
pub struct Film {
    frames: VecDeque<Instant>,
}

impl Film {
    /// A picture came that changes `changed` of the page's `page` pixels.
    pub fn frame(&mut self, now: Instant, changed: u64, page: u64) {
        if page > 0 && changed.saturating_mul(PART) >= page {
            if self.frames.len() > LEAST {
                self.frames.pop_front();
            }
            self.frames.push_back(now);
        }
    }

    /// A film plays now.
    pub fn plays(&self, now: Instant) -> bool {
        let recent = |t: &&Instant| now.saturating_duration_since(**t) <= SPAN;
        self.frames.iter().filter(recent).count() >= LEAST
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_large_pictures_that_keep_coming_are_a_film() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut film = Film::default();
        for i in 0..60 {
            film.frame(at(i * 40), 500, 1000);
        }
        assert!(film.plays(at(60 * 40)));
        assert!(!film.plays(at(60 * 40 + 5000)), "it stopped");
        let mut spinner = Film::default();
        let mut caret = Film::default();
        for i in 0..200 {
            spinner.frame(at(i * 16), 60, 1000);
            caret.frame(at(i * 500), 1000, 1000);
        }
        assert!(!spinner.plays(at(200 * 16)) && !caret.plays(at(200 * 500)));
        spinner.frame(at(0), 5, 0);
        assert!(film.frames.len() <= LEAST + 1, "bounded");
    }
}
