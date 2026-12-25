//! The subtitles while a video plays (part of [`crate::app::MediaApp`]): the tracks found
//! inside a Matroska file and in files of pictures, and the line of this moment: text below the
//! film, a picture over it.

use crate::app::MediaApp;
use crate::app_pictures::Painting;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

impl MediaApp {
    /// Takes the tracks a search found. The first one of a file the person chose is shown; else
    /// the first one of all, when there was none so far.
    pub(crate) fn take_inside(&mut self) -> Result<bool, UiError> {
        let mut done = None;
        for (i, search) in self.subs.searches.iter().enumerate() {
            match search.take() {
                Err(TryRecvError::Empty) => {}
                found => done = Some((i, found.unwrap_or_default())),
            }
        }
        let Some((i, found)) = done else {
            return Ok(false);
        };
        let chosen = self.subs.searches.remove(i).wanted;
        if found.is_empty() {
            self.asking.failed |= chosen;
            self.rebuild()?;
            return Ok(chosen);
        }
        let before = self.subs.tracks.len();
        self.subs.tracks.extend(found);
        let track = match before {
            _ if chosen => Some(before),
            0 => self.subs.by_itself(self.subs.tracks.len()),
            _ => {
                self.rebuild()?;
                return Ok(true);
            }
        };
        self.choose_track(track)?;
        Ok(true)
    }

    /// Whether a subtitle that is a picture lies over the film now.
    pub fn paints_subtitle(&self) -> bool {
        self.subs.painting.as_ref().is_some_and(Painting::shows)
    }

    /// The line of pictures of this moment is another one: it is painted over the film.
    pub(crate) fn paint_line(&mut self) -> Result<bool, UiError> {
        let now = self.time().map_or(Duration::ZERO, |t| t.0);
        let Some(painting) = &mut self.subs.painting else {
            return Ok(false);
        };
        let changed = painting.follow(now);
        if changed {
            self.redraw()?;
        }
        Ok(changed)
    }

    /// The person wants no captions by themselves (`accessibility.captions` off, handed over by
    /// the app launcher): a video starts without them, the menu still offers every track.
    pub fn hide_captions(&mut self) -> Result<(), UiError> {
        self.subs.hidden = true;
        self.choose_track(None)
    }

    /// The subtitle line for the time played, as text (`None`: none is shown now).
    pub fn subtitle(&self) -> Option<&str> {
        let (now, _) = self.time()?;
        crate::subtitles::at(&self.subs.cues, now).map(|c| c.text.as_str())
    }

    /// Puts the subtitle line of this moment below the picture when it changed.
    pub(crate) fn speak(&mut self) -> Result<bool, UiError> {
        let Some(node) = self.nodes.subtitle else {
            return Ok(false);
        };
        let now = self.time().map_or(Duration::ZERO, |t| t.0);
        let cue = crate::subtitles::at(&self.subs.cues, now);
        let start = cue.map(|c| c.from);
        if start == self.seen.cue {
            return Ok(false);
        }
        self.seen.cue = start;
        let text = cue.map_or("", |c| c.text.as_str()).to_owned();
        self.ui.set_label(node, Label::data(&text))?;
        Ok(true)
    }
}
