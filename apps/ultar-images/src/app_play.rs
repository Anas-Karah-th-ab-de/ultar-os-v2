//! An animation in the window (part of [`crate::app::ImagesApp`]): which of its pictures is
//! shown when, and how long the window may sleep.

use crate::app::{ImagesApp, Shown};
use crate::decode::Film;
use std::time::{Duration, Instant};

/// So often the window looks whether what is down on the text still rests.
const REST: Duration = Duration::from_millis(40);

/// The animation that plays.
pub(crate) struct Playing {
    film: Film,
    /// The picture shown, and until when.
    at: usize,
    until: Instant,
    /// Rounds still to play (`None`: no end).
    remaining: Option<u32>,
}

impl Playing {
    /// `film` from its first picture on.
    pub fn of(film: Film) -> Playing {
        Playing {
            at: 0,
            until: Instant::now() + film.frames[0].1,
            remaining: film.times,
            film,
        }
    }
}

impl ImagesApp {
    /// Moves an animation on to the picture of the moment `now`; `true` when another one is
    /// shown. While the text of the picture is read or marked, or a part is cut out of it, it
    /// stands still.
    pub fn play(&mut self, now: Instant) -> bool {
        if self.text.busy() || self.cutting() {
            return false;
        }
        let Some(p) = &mut self.playing else {
            return false;
        };
        let before = p.at;
        while now >= p.until {
            if p.at + 1 == p.film.frames.len() {
                if let Some(remaining) = &mut p.remaining {
                    *remaining = remaining.saturating_sub(1);
                    if *remaining == 0 {
                        // the last picture stays
                        break;
                    }
                }
                p.at = 0;
            } else {
                p.at += 1;
            }
            let shown_for = p.film.frames[p.at].1;
            // after a pause (window hidden, a slow machine) it goes on, it does not race
            p.until = (p.until + shown_for).max(now);
            if p.until == now {
                p.until += shown_for;
                break;
            }
        }
        if p.at != before {
            self.shown = Shown::Picture(p.film.frames[p.at].0.clone());
        }
        p.at != before
    }

    /// How long the window may wait before it asks again: until the next picture of an
    /// animation or of the slide show, at most `most`.
    pub fn wait(&self, most: Duration) -> Duration {
        let most = self.show_wait(most);
        // (what rests on the text marks a word soon)
        let most = match self.text.pick.rests() {
            true => most.min(REST),
            false => most,
        };
        let next = self.playing.as_ref().filter(|p| p.remaining != Some(0));
        next.map_or(most, |p| {
            let rest = p.until.saturating_duration_since(Instant::now());
            rest.clamp(Duration::from_millis(5), most)
        })
    }
}
