//! "Continue on another device" (OFFEN-PLAN 6.4): the file that plays and the second it is at, as
//! the address says it (`#t=83`). While it plays the second moves on by itself: the address also
//! says when it was reached, and the other device counts on from there – so the device mesh, which
//! sleeps meanwhile, hears only of a start, a pause and a jump.

use crate::app::MediaApp;
use std::fs::File;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ultar_pick::{Continued, Picker, Showing};
use ultar_place::Place;
use ultar_playback::player::Status;
use ultar_playback::source::Source;

/// Longest time counted on from a place (the two clocks may differ, a film may have been left
/// playing): with more, only the second itself counts.
const COUNTED: u64 = 12 * 60 * 60;

/// A place in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// The second.
    pub second: u64,
    /// When it was reached (Unix seconds) and played on from; `None`: it stood there.
    pub since: Option<u64>,
}

impl Spot {
    /// The place an address names behind its file (`#t=83&since=1766630000`); `None`: none.
    pub fn of(uri: &str) -> Option<Spot> {
        let (_, place) = uri.split_once('#')?;
        let number = |name: &str| {
            let mut parts = place.split('&').filter_map(|p| p.split_once('='));
            let (_, value) = parts.find(|(n, _)| *n == name)?;
            value.parse::<u64>().ok()
        };
        Some(Spot {
            second: number("t")?,
            since: number("since"),
        })
    }

    /// The address of this place in the file `file` ([`Spot::of`] reads it).
    pub fn in_file(self, file: &str) -> String {
        match self.since {
            Some(since) => format!("{file}#t={}&since={since}", self.second),
            None => format!("{file}#t={}", self.second),
        }
    }

    /// The second it is at `now` (Unix seconds) in a file of `length` (`None`: not known).
    pub fn at(self, now: u64, length: Option<u64>) -> u64 {
        let passed = self.since.and_then(|since| now.checked_sub(since));
        let on = passed.filter(|p| *p <= COUNTED).map(|p| self.second + p);
        let inside = |second: &u64| length.is_none_or(|length| *second < length);
        on.filter(inside).unwrap_or(self.second)
    }
}

/// What the window keeps for it.
#[derive(Default)]
pub(crate) struct Going {
    /// Where the file shall go on as soon as it plays: the address named it.
    start: Option<Spot>,
    /// The file that is open, to be offered for handing over.
    file: Option<Arc<File>>,
    /// The place said last.
    said: Option<Spot>,
}

impl Going {
    /// `source` plays from now on.
    pub(crate) fn with(source: &Source) -> Going {
        let file = match source {
            Source::File(file, _) => Some(file.clone()),
            Source::Memory(_) => None,
        };
        Going {
            file,
            ..Going::default()
        }
    }
}

fn unix_now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

impl MediaApp {
    /// The file shall go on where the address `uri` says.
    pub(crate) fn starts_at(&mut self, uri: &str) {
        self.going.start = Spot::of(uri);
    }

    /// Goes to that place once the file plays.
    pub(crate) fn go_on(&mut self) {
        if !matches!(self.status(), Some(Status::Playing | Status::Paused)) {
            return;
        }
        let Some((spot, player)) = self.going.start.take().zip(self.player.as_ref()) else {
            return;
        };
        let length = player.position().1.map(|length| length.as_secs());
        player.seek(Duration::from_secs(spot.at(unix_now(), length)));
    }

    /// The place at `now` (Unix seconds): the one said last as long as it still holds, to a
    /// second or two – the sound card's clock is not the wall's.
    pub fn spot(&mut self, now: u64) -> Option<Spot> {
        let (at, _) = self.time()?;
        let (second, plays) = (at.as_secs(), self.status() == Some(Status::Playing));
        let holds = |s: &Spot| s.since.is_some() == plays && s.at(now, None).abs_diff(second) <= 2;
        let new = Spot {
            second,
            since: plays.then_some(now),
        };
        let spot = self.going.said.filter(holds).unwrap_or(new);
        self.going.said = Some(spot);
        Some(spot)
    }

    /// Tells the device mesh what plays, when that changed; `clock` is any clock that runs on.
    pub fn tell(&mut self, shared: &mut Continued, clock: Duration) {
        let Some(bus) = self.asking.picker.as_ref().and_then(Picker::bus).cloned() else {
            return;
        };
        let playable = matches!(
            self.status(),
            Some(Status::Playing | Status::Paused | Status::Ended)
        );
        let spot = self.spot(unix_now()).filter(|_| playable);
        // a file the person chose in the picker has no address here
        let known = self.place.as_ref().filter(|p| !p.folder.is_empty());
        let address = known.map_or_else(|| "files:///".to_owned(), Place::address);
        let place = spot.map(|spot| spot.in_file(&address));
        let file = self.going.file.as_ref().filter(|_| playable);
        let key = file.and_then(|file| ultar_pick::file_key(file));
        let title = self.position().map_or("", |(name, _, _)| name);
        let shows = Showing {
            title,
            place: place.as_deref(),
            file: key.as_deref(),
            unsaved: None,
        };
        let open = || file?.try_clone().ok();
        shared.tell(&bus, clock, shows, open, || None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_goes_on_while_the_file_plays_and_stands_when_it_is_paused() {
        let paused = Spot::of("files://downloads/a.mp3#t=83").unwrap();
        assert_eq!((paused.second, paused.since), (83, None));
        assert_eq!(paused.at(5_000, Some(100)), 83);
        let played = Spot {
            second: 83,
            since: Some(1_000),
        };
        assert_eq!(Spot::of(&played.in_file("files:///")), Some(played));
        assert_eq!(played.at(1_010, Some(200)), 93, "ten seconds later");
        // past the end, a clock that is behind, or a day later: the second itself
        assert_eq!(played.at(1_500, Some(200)), 83);
        assert_eq!(played.at(900, Some(200)), 83);
        assert_eq!(played.at(1_000 + COUNTED + 1, None), 83);
        for other in ["files://a/b.mp3", "files://a/b.mp3#line=3", "x#t=-1"] {
            assert_eq!(Spot::of(other), None, "{other}");
        }
    }
}
