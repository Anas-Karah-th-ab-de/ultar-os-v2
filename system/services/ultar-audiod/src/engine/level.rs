//! The level of the microphone for Settings › Sound and the shell (`audio.level`): the
//! loudest sample of every 100 ms as 0–100 (−60 dBFS to full scale), only while somebody
//! watches. Watching opens the microphone like a recording and names the watcher in
//! `audio.mic_state`.

use super::{Engine, Event};
use ultar_audio_stream::CARD_RATE;

/// Frames of one level (100 ms).
pub const LEVEL_FRAMES: usize = (CARD_RATE / 10) as usize;

/// The level being measured.
#[derive(Default)]
pub(super) struct Level {
    /// Who watches (bus identities).
    pub(super) users: Vec<String>,
    peak: f32,
    frames: usize,
}

/// The loudest sample `peak` (full scale 1.0) as 0–100: −60 dBFS and below is 0.
pub fn percent(peak: f32) -> u8 {
    if peak <= 0.001 {
        return 0;
    }
    let db = 20.0 * peak.min(1.0).log10();
    ((db + 60.0) / 60.0 * 100.0).round().clamp(0.0, 100.0) as u8
}

impl Engine {
    /// Who watches the level now (empty: nobody, the measuring stops).
    pub fn set_level_watch(&mut self, users: Vec<String>) {
        if users.is_empty() {
            self.echo.level = Level::default();
        } else {
            self.echo.level.users = users;
        }
    }

    /// Somebody watches the level.
    pub(super) fn level_watched(&self) -> bool {
        !self.echo.level.users.is_empty()
    }

    /// Measures `mic` (mono, card rate) and tells a level every [`LEVEL_FRAMES`].
    pub(super) fn measure(&mut self, mic: &[f32]) {
        if !self.level_watched() {
            return;
        }
        let l = &mut self.echo.level;
        for s in mic {
            l.peak = l.peak.max(s.abs());
            l.frames += 1;
            if l.frames >= LEVEL_FRAMES {
                self.events.push(Event::Level(percent(l.peak)));
                l.peak = 0.0;
                l.frames = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_runs_from_minus_60_db_to_full() {
        assert_eq!(percent(0.0), 0);
        assert_eq!(percent(0.000_5), 0);
        assert_eq!(percent(1.0), 100);
        assert_eq!(percent(2.0), 100);
        assert_eq!(percent(0.031_6), 50); // −30 dBFS
    }
}
