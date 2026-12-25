//! The subtitle tracks of a Matroska or WebM file: their lines with their times.

use super::{Entry, Head, Packed, Walk};
use crate::ebml::Ebml;
use crate::pictures;
use crate::source::Source;
use crate::text::{Line, Track, MAX_BYTES, MAX_LINES, MAX_SAMPLE};
use crate::Effort;
use std::time::Duration;

/// How long a line without a length is shown at most.
const DEFAULT_LINE: Duration = Duration::from_secs(5);

/// The text of an `S_TEXT/ASS` block: the last of its nine fields, line breaks as such;
/// drawings are left out.
fn ass_text(block: &str) -> Option<String> {
    let text = block.splitn(9, ',').nth(8)?;
    if ["\\p1", "\\p2", "\\p4"].iter().any(|p| text.contains(p)) {
        return None;
    }
    Some(
        text.replace("\\N", "\n")
            .replace("\\n", "\n")
            .replace("\\h", " "),
    )
}

/// The text of one block of a text track of the form `codec`.
fn line_text(codec: &str, data: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(data);
    let text = match codec {
        "S_TEXT/ASS" | "S_TEXT/SSA" | "S_ASS" | "S_SSA" => ass_text(&text)?,
        // WebM: an id line and a settings line in front
        "D_WEBVTT/SUBTITLES" | "D_WEBVTT/CAPTIONS" => text.splitn(3, '\n').nth(2)?.to_owned(),
        _ => text.into_owned(),
    };
    (!text.trim().is_empty()).then_some(text)
}

fn is_text(codec: &str) -> bool {
    matches!(
        codec,
        "S_TEXT/UTF8"
            | "S_TEXT/ASCII"
            | "S_TEXT/WEBVTT"
            | "S_TEXT/ASS"
            | "S_TEXT/SSA"
            | "S_ASS"
            | "S_SSA"
            | "D_WEBVTT/SUBTITLES"
            | "D_WEBVTT/CAPTIONS"
    )
}

/// A subtitle track of a film.
#[derive(Debug, Clone, PartialEq)]
pub enum Subtitles {
    /// Lines of text.
    Text(Track),
    /// Lines that are pictures (Blu-ray, DVD).
    Pictures(pictures::Track),
}

/// The lines of a text track so far, each with whether the file says how long it is shown.
struct Texts<'a> {
    entry: &'a Entry,
    lines: Vec<(Line, bool)>,
}

/// What is collected for a track of the file.
enum Lines<'a> {
    Text(Texts<'a>),
    Pictures(pictures::Collect),
}

impl<'a> Lines<'a> {
    /// For the track `t`; `None`: no subtitles this player can show.
    fn of(source: &Source, t: &'a Entry) -> Option<Lines<'a>> {
        if t.packed == Packed::Unknown {
            return None;
        }
        if is_text(&t.codec) {
            let lines = Vec::new();
            return Some(Lines::Text(Texts { entry: t, lines }));
        }
        let coded = (t.codec.as_str(), t.private.as_slice());
        let collect = pictures::Collect::inside(source, coded, &t.packed, &t.language);
        collect.map(Lines::Pictures)
    }

    /// The finished track; `None`: it has no line.
    fn finish(self) -> Option<Subtitles> {
        match self {
            Lines::Text(texts) => texts.finish().map(Subtitles::Text),
            Lines::Pictures(collect) => collect.finish().map(Subtitles::Pictures),
        }
    }
}

impl Texts<'_> {
    /// Takes the text of one block; `budget`: the bytes that may still be read of the file, and
    /// that its lines may be when they are unpacked.
    fn block(&mut self, e: &mut Ebml, (at, end): (u64, u64), budget: &mut u64, time: Shown) {
        let size = end - at;
        if size > u64::from(MAX_SAMPLE) || size > *budget || self.lines.len() >= MAX_LINES {
            return;
        }
        *budget -= size;
        let data = self.entry.packed.read(e, (at, end), MAX_SAMPLE as usize);
        let Some(text) = data.and_then(|d| line_text(&self.entry.codec, &d)) else {
            return;
        };
        let more = (text.len() as u64).saturating_sub(size);
        let Some(rest) = budget.checked_sub(more) else {
            return;
        };
        *budget = rest;
        let (from, length) = time;
        let to = from + length.unwrap_or(DEFAULT_LINE);
        self.lines.push((Line { from, to, text }, length.is_some()));
    }

    fn finish(self) -> Option<Track> {
        let mut lines = self.lines;
        lines.sort_by_key(|l| l.0.from);
        for i in 1..lines.len() {
            // a line without a length ends with the next one, at most after DEFAULT_LINE
            let next = lines[i].0.from;
            let (line, known) = &mut lines[i - 1];
            if !*known && next > line.from {
                line.to = line.to.min(next);
            }
        }
        (!lines.is_empty()).then(|| Track {
            language: self.entry.language.clone(),
            lines: lines.into_iter().map(|l| l.0).collect(),
        })
    }
}

/// When a block is shown, and for how long when the file says.
type Shown = (Duration, Option<Duration>);

/// The subtitle tracks of the Matroska or WebM file in `source`, in the order of the file; tracks
/// without a line are left out. Not such a file, or none: empty. Every block's head is looked
/// at, so a long film takes a while: the walk ends when `effort` is spent (what was found until
/// then is the answer) or stopped (the answer is empty then).
pub fn subtitle_tracks(source: &Source, effort: &Effort) -> Vec<Subtitles> {
    let mut e = Ebml::within(source, effort);
    let Some(head) = Head::read(&mut e) else {
        return Vec::new();
    };
    let mut tracks: Vec<(u64, Lines)> = Vec::new();
    for t in &head.tracks {
        tracks.extend(Lines::of(source, t).map(|lines| (t.number, lines)));
    }
    if tracks.is_empty() {
        return Vec::new();
    }
    let mut budget = MAX_BYTES;
    let mut walk = Walk::new(e, &head);
    while let Some(b) = walk.next() {
        let Some((_, lines)) = tracks.iter_mut().find(|t| t.0 == b.track) else {
            continue;
        };
        let length = b.length.and_then(|l| i64::try_from(l).ok());
        let length = length.filter(|l| *l > 0).map(|l| head.time(l));
        let (time, place) = (head.time(b.ticks), (b.from, b.to));
        match lines {
            Lines::Text(texts) => texts.block(&mut walk.e, place, &mut budget, (time, length)),
            Lines::Pictures(collect) => collect.block(&mut walk.e, place, time, length),
        }
    }
    if effort.is_stopped() {
        return Vec::new();
    }
    let tracks = tracks.into_iter().map(|t| t.1);
    tracks.filter_map(Lines::finish).collect()
}
