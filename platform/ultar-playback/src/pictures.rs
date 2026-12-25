//! Subtitles that lie in a film as pictures: a Blu-ray's (PGS: `S_HDMV/PGS` in Matroska, `.sup`
//! beside the film) and a DVD's (VobSub: `S_VOBSUB`, `.idx` with `.sub`). A [`Track`] knows when
//! each line is shown and where its data lies; the picture is read and drawn when it is needed, so
//! a whole film costs no memory. The files are hostile input: the number of lines, the bytes read
//! for one and the pixels drawn are bounded, and what makes no sense shows nothing.

mod files;
mod pgs;
mod vobsub;

use crate::ebml::Ebml;
use crate::mkv::Packed;
use crate::source::Source;
pub use files::{idx_tracks, sub_track, sup_track};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Most lines of a track.
pub const MAX_LINES: usize = 20_000;
/// Longest side of a film's picture, and most pixels drawn for one line.
pub const MAX_SIDE: u32 = 4096;
pub const MAX_PIXELS: usize = 4 << 20;
/// Most bytes of one line, packed and unpacked.
const MAX_LINE: usize = 4 << 20;
/// Most display sets a line of a Blu-ray is drawn from (as a rule it is one).
const MAX_SETS: usize = 64;
/// A line that does not say when it ends, and has none behind it, stays this long; one that says
/// more than an hour does not say it.
const LAST: Duration = Duration::from_secs(5);
const HOUR: Duration = Duration::from_secs(3600);

fn be16(b: &[u8], at: usize) -> Option<u16> {
    let two = b.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([two[0], two[1]]))
}

/// One picture of a line and where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    /// Its first column and row on the film's picture.
    pub x: u32,
    pub y: u32,
    /// Its size.
    pub width: u32,
    pub height: u32,
    /// Blue, green, red and how opaque, for each pixel.
    pub bgra: Vec<u8>,
}

impl Patch {
    /// The part of the picture that leaves out `[across, down]` and is `[wide, high]`.
    fn part(self, [across, down, wide, high]: [u32; 4]) -> Patch {
        let width = wide.min(self.width.saturating_sub(across));
        let height = high.min(self.height.saturating_sub(down));
        let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
        for row in down..down + height {
            let from = (row as usize * self.width as usize + across as usize) * 4;
            bgra.extend_from_slice(&self.bgra[from..from + width as usize * 4]);
        }
        Patch {
            width,
            height,
            bgra,
            ..self
        }
    }
}

/// What is shown at one time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    /// The size of the film's picture the places count on (often not that of the film as it was
    /// packed later).
    pub canvas: (u32, u32),
    /// The pictures, the later ones above.
    pub patches: Vec<Patch>,
}

/// When a line is shown and where its data lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Line {
    from: Duration,
    to: Duration,
    at: u64,
    end: u64,
    /// It can be drawn without the ones before it.
    begins: bool,
    /// It shows something (else it only ends the one before).
    shows: bool,
}

/// How the data of a track is written.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Form {
    /// Blu-ray; `headed`: every piece has "PG" and its time in front (a `.sup` file).
    Pgs { headed: bool },
    /// DVD, in a Matroska file.
    Vobsub(vobsub::Head),
    /// DVD, in the packets of a `.sub` file under this number.
    Packets(vobsub::Head, u8),
}

/// A track of picture subtitles.
#[derive(Clone)]
pub struct Track {
    /// The language the file names (empty when it names none).
    pub language: String,
    source: Source,
    form: Form,
    packed: Packed,
    lines: Vec<Line>,
}

impl std::fmt::Debug for Track {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (language, lines) = (&self.language, self.lines.len());
        write!(f, "Track({language}, {lines} lines)")
    }
}

/// Two tracks are the same when they are read from the same places in the same way.
impl PartialEq for Track {
    fn eq(&self, other: &Track) -> bool {
        self.lines == other.lines && self.form == other.form && self.language == other.language
    }
}

impl Track {
    /// How many times something is shown.
    pub fn len(&self) -> usize {
        self.lines.iter().filter(|l| l.shows).count()
    }

    /// Nothing is ever shown.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The number of the line shown at `now`.
    pub fn at(&self, now: Duration) -> Option<usize> {
        let started = self.lines.partition_point(|l| l.from <= now);
        let last = started.checked_sub(1)?;
        let line = self.lines[last];
        (line.shows && now < line.to).then_some(last)
    }

    /// When the line `n` is shown.
    pub fn time(&self, n: usize) -> Option<(Duration, Duration)> {
        self.lines.get(n).map(|l| (l.from, l.to))
    }

    /// Reads the line `n` and draws it. This reads the file: not on a window's thread.
    pub fn draw(&self, n: usize) -> Option<Drawn> {
        let line = self.lines.get(n)?;
        let mut file = Ebml::new(&self.source);
        match &self.form {
            Form::Pgs { headed } => {
                let from = self.lines[..=n].iter().rposition(|l| l.begins);
                let from = from.unwrap_or(0).max((n + 1).saturating_sub(MAX_SETS));
                let mut epoch = pgs::Epoch::default();
                for line in &self.lines[from..=n] {
                    let data = self.data(&mut file, line)?;
                    epoch.take(pgs::Pieces {
                        data: &data,
                        headed: *headed,
                    });
                }
                epoch.draw()
            }
            Form::Vobsub(head) => vobsub::draw(&self.data(&mut file, line)?, head),
            Form::Packets(head, number) => {
                let whole = files::packets(&mut file, line.at, line.end, *number)?;
                vobsub::draw(&whole, head)
            }
        }
    }

    fn data(&self, file: &mut Ebml, line: &Line) -> Option<Vec<u8>> {
        let data = file.range(line.at, line.end, MAX_LINE)?;
        self.packed.open(data, MAX_LINE)
    }
}

/// Collects the lines of one track while a file is walked through.
pub(crate) struct Collect {
    track: Track,
    /// The end of a line is known (else the next one ends it).
    known: Vec<bool>,
}

impl Collect {
    /// For the track `codec` of a Matroska file, whose head is `private`; `None`: no pictures.
    pub(crate) fn inside(
        source: &Source,
        (codec, private): (&str, &[u8]),
        packed: &Packed,
        language: &str,
    ) -> Option<Collect> {
        let form = match codec {
            "S_HDMV/PGS" => Form::Pgs { headed: false },
            "S_VOBSUB" => {
                // (the head may be packed as the lines are)
                let text = String::from_utf8_lossy(private);
                Form::Vobsub(vobsub::Head::read(&text))
            }
            _ => return None,
        };
        let mut collect = Collect::new(source, form, language);
        collect.track.packed = packed.clone();
        Some(collect)
    }

    fn new(source: &Source, form: Form, language: &str) -> Collect {
        Collect {
            track: Track {
                language: language.to_owned(),
                source: source.clone(),
                form,
                packed: Packed::Plain,
                lines: Vec::new(),
            },
            known: Vec::new(),
        }
    }

    /// Takes the block from `at` to `end`, shown at `time` for `length` (when the file says).
    pub(crate) fn block(
        &mut self,
        file: &mut Ebml,
        (at, end): (u64, u64),
        time: Duration,
        length: Option<Duration>,
    ) {
        let track = &self.track;
        let (begins, shows, from, long) = match &track.form {
            Form::Pgs { headed } => {
                // the composition stands in front: a few bytes tell all
                let some = file.range(at, end.min(at + 512), 512);
                let some = some.and_then(|d| track.packed.start(d, 64));
                let Some(head) = some.and_then(|d| pgs::composition(&d, *headed)) else {
                    return;
                };
                (head.begins, head.shows, time, length)
            }
            _ => {
                let data = file.range(at, end, MAX_LINE);
                let Some(line) = data.and_then(|d| track.packed.open(d, MAX_LINE)) else {
                    return;
                };
                let (from, to) = vobsub::times(&line);
                let long = length.or(to.and_then(|to| to.checked_sub(from)));
                (true, true, time + from, long)
            }
        };
        self.add(from, long, (at, end), (begins, shows));
    }

    fn add(
        &mut self,
        from: Duration,
        long: Option<Duration>,
        (at, end): (u64, u64),
        (begins, shows): (bool, bool),
    ) {
        if self.track.lines.len() >= MAX_LINES || end <= at {
            return;
        }
        let long = long.filter(|l| !l.is_zero() && *l < HOUR);
        self.known.push(long.is_some());
        self.track.lines.push(Line {
            from,
            to: from + long.unwrap_or(LAST),
            at,
            end,
            begins,
            shows,
        });
    }

    /// The track, its lines in the order of their time; `None` when it never shows anything.
    pub(crate) fn finish(self) -> Option<Track> {
        let mut track = self.track;
        let mut lines: Vec<(Line, bool)> = track.lines.into_iter().zip(self.known).collect();
        lines.sort_by_key(|(line, _)| line.from);
        // a Blu-ray's line stays until the next set changes or clears it, however late
        let stays = matches!(track.form, Form::Pgs { .. });
        for i in 0..lines.len().saturating_sub(1) {
            let next = lines[i + 1].0.from;
            let (line, known) = &mut lines[i];
            if next < line.to || (stays && !*known) {
                line.to = next;
            }
        }
        track.lines = lines.into_iter().map(|(line, _)| line).collect();
        (!track.is_empty()).then_some(track)
    }
}

/// Goes through the lines of a file outside of Matroska until `stop`.
fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed)
}

#[cfg(test)]
#[path = "pictures/tests.rs"]
mod tests;
