//! The subtitles while a video plays (part of [`crate::app::MediaApp`]): the tracks found
//! inside a Matroska file, and the line of this moment below the picture.

use crate::app::MediaApp;
use std::time::Duration;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

impl MediaApp {
    /// Takes the text tracks found inside a Matroska file; without a subtitle file beside it
    /// (and none added meanwhile) the first one is shown.
    pub(crate) fn take_inside(&mut self) -> Result<bool, UiError> {
        let Some(search) = &self.subs.inside else {
            return Ok(false);
        };
        let found = match search.take() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(false),
            found => found.unwrap_or_default(),
        };
        self.subs.inside = None;
        if found.is_empty() {
            return Ok(false);
        }
        let first = self.subs.tracks.is_empty();
        self.subs.tracks.extend(found);
        let track = match first {
            true => self.subs.by_itself(self.subs.tracks.len()),
            false => self.subs.track,
        };
        self.choose_track(track)?;
        Ok(true)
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
