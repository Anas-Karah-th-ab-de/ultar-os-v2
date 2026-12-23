//! The text tracks of a Matroska or WebM file: their lines with their times.

use super::{Entry, Head, Packed, Walk};
use crate::ebml::Ebml;
use crate::source::Source;
use crate::text::{Line, Track, MAX_BYTES, MAX_LINES, MAX_SAMPLE};
use std::sync::atomic::{AtomicBool, Ordering};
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

/// The text tracks of the Matroska or WebM file in `source`, in the order of the file; tracks
/// without a line are left out. Not such a file, or none: empty. Every block's head is looked
/// at, so a long film takes a while: `stop` ends the walk (the answer is empty then).
pub fn text_tracks(source: &Source, stop: &AtomicBool) -> Vec<Track> {
    let mut e = Ebml::new(source);
    let Some(head) = Head::read(&mut e) else {
        return Vec::new();
    };
    let wanted = |t: &&Entry| is_text(&t.codec) && t.packed != Packed::Unknown;
    let entries: Vec<Entry> = head.tracks.iter().filter(wanted).cloned().collect();
    if entries.is_empty() {
        return Vec::new();
    }
    // a line without a length ends with the next one, at most after DEFAULT_LINE
    let mut lines: Vec<Vec<(Line, bool)>> = vec![Vec::new(); entries.len()];
    let mut budget = MAX_BYTES;
    let mut walk = Walk::new(e, &head);
    while let Some(b) = walk.next() {
        if stop.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let Some(i) = entries.iter().position(|t| t.number == b.track) else {
            continue;
        };
        let size = b.to - b.from;
        if size > budget {
            break;
        }
        if size > u64::from(MAX_SAMPLE) || lines[i].len() >= MAX_LINES {
            continue;
        }
        budget -= size;
        let data = walk.e.range(b.from, b.to, MAX_SAMPLE as usize);
        let data = data.and_then(|d| entries[i].packed.open(d, MAX_SAMPLE as usize));
        let Some(text) = data.and_then(|d| line_text(&entries[i].codec, &d)) else {
            continue;
        };
        let from = head.time(b.ticks);
        let length = b.length.and_then(|l| i64::try_from(l).ok());
        let length = length.filter(|l| *l > 0).map(|l| head.time(l));
        let to = from + length.unwrap_or(DEFAULT_LINE);
        lines[i].push((Line { from, to, text }, length.is_some()));
    }
    let tracks = entries.into_iter().zip(lines);
    tracks
        .filter(|(_, lines)| !lines.is_empty())
        .map(|(t, mut lines)| {
            lines.sort_by_key(|l| l.0.from);
            for i in 1..lines.len() {
                let next = lines[i].0.from;
                let (line, known) = &mut lines[i - 1];
                if !*known && next > line.from {
                    line.to = line.to.min(next);
                }
            }
            Track {
                language: t.language,
                lines: lines.into_iter().map(|l| l.0).collect(),
            }
        })
        .collect()
}
