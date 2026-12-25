//! Subtitles that are pictures (part of [`crate::app::MediaApp`], OFFEN-PLAN 9.7c): a line is read
//! and drawn on a thread of its own when its time comes, and fitted to the window once.

use crate::overlay::{self, Overlay};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use ultar_playback::pictures::{Drawn, Track};

/// The size of the film, that of its area in the window in pixels, and the pixels of a point.
type Room = ((u32, u32), (u32, u32), f32);

/// A track of pictures while it is chosen.
pub(crate) struct Painting {
    track: Arc<Track>,
    ask: Sender<usize>,
    drawn: Receiver<(usize, Option<Drawn>)>,
    /// The line of this moment, asked for already.
    line: Option<usize>,
    /// Its pictures, once they are drawn, and how they look in the window.
    shown: Option<Drawn>,
    fitted: Option<(Room, Vec<Overlay>)>,
}

impl Painting {
    /// Begins with `track`; its thread ends with the painting. `None`: there is no thread.
    pub(crate) fn start(track: Arc<Track>) -> Option<Painting> {
        let (ask, asked) = channel::<usize>();
        let (tell, drawn) = channel();
        let own = track.clone();
        let draw = move || {
            while let Ok(mut line) = asked.recv() {
                // after a jump only the last one counts
                while let Ok(newer) = asked.try_recv() {
                    line = newer;
                }
                if tell.send((line, own.draw(line))).is_err() {
                    return;
                }
            }
        };
        let name = "media-subtitle-pictures".to_owned();
        let started = std::thread::Builder::new().name(name).spawn(draw);
        started.ok().map(|_| Painting {
            track,
            ask,
            drawn,
            line: None,
            shown: None,
            fitted: None,
        })
    }

    /// The film is at `now`; `true` when something else is to be seen than before.
    pub(crate) fn follow(&mut self, now: Duration) -> bool {
        let line = self.track.at(now);
        let mut changed = false;
        if line != self.line {
            self.line = line;
            if let Some(line) = line {
                let _ = self.ask.send(line);
            }
            changed = self.shown.take().is_some();
        }
        for (of, drawn) in self.drawn.try_iter() {
            if Some(of) == self.line {
                self.shown = drawn;
                changed = true;
            }
        }
        if changed {
            self.fitted = None;
        }
        changed
    }

    /// What lies over the film now.
    pub(crate) fn over(&mut self, room: Room) -> &[Overlay] {
        let Some(shown) = &self.shown else {
            return &[];
        };
        if self.fitted.as_ref().map(|f| f.0) != Some(room) {
            let (film, area, scale) = room;
            let fitted = overlay::fitted(shown, film, area, scale);
            self.fitted = Some((room, fitted));
        }
        self.fitted.as_ref().map_or(&[], |f| &f.1)
    }

    /// Whether a line is on the screen.
    pub(crate) fn shows(&self) -> bool {
        self.shown.is_some()
    }
}
