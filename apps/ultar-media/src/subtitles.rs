//! Subtitles: the file beside a video (same name, ending `.srt`, `.vtt`, `.ass` or `.ssa`) or,
//! when there is none, the text track inside an MP4 file (`ultar_playback::text`). A file is
//! hostile input: its size, the number of its lines and the length of each are bounded, and
//! markup (`<i>`, `<c.x>`, `{\an8}`) is taken out rather than interpreted.

use std::time::Duration;

/// Largest subtitle file read.
pub const MAX_FILE: u64 = 2 << 20;
/// Most lines of a file taken.
pub const MAX_CUES: usize = 20_000;
/// Longest text of one line shown (characters).
pub const MAX_TEXT: usize = 300;

/// One line of the subtitles and when it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    /// From this time …
    pub from: Duration,
    /// … until this one.
    pub to: Duration,
    /// What is shown (one line; the file's line breaks became spaces).
    pub text: String,
}

/// `hh:mm:ss,mmm` (also with a dot, also without hours; one or two digits after the dot are
/// tenths or hundredths, as in `.ass`).
fn time(text: &str) -> Option<Duration> {
    let (clock, fraction) = text.trim().split_once([',', '.'])?;
    let fraction = fraction.trim();
    let scale = match fraction.len() {
        1 => 100,
        2 => 10,
        3 => 1,
        _ => return None,
    };
    let millis: u64 = fraction.parse::<u64>().ok()? * scale;
    let mut seconds = 0u64;
    for part in clock.split(':') {
        let n: u64 = part.trim().parse().ok().filter(|n| *n < 100_000)?;
        seconds = seconds.checked_mul(60)?.checked_add(n)?;
    }
    Some(Duration::from_millis(
        seconds.checked_mul(1000)?.checked_add(millis)?,
    ))
}

/// The text without markup and control characters, at most [`MAX_TEXT`] characters.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut inside = None;
    for c in text.chars() {
        match (inside, c) {
            (None, '<') => inside = Some('>'),
            (None, '{') => inside = Some('}'),
            (Some(end), c) if c == end => inside = None,
            (Some(_), _) => {}
            (None, c) if c.is_control() => out.push(' '),
            (None, c) => out.push(c),
        }
    }
    let joined = out.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(MAX_TEXT).collect()
}

/// A line of `text` shown from `from` to `to`, made plain (`None`: nothing to show).
pub fn cue(from: Duration, to: Duration, text: &str) -> Option<Cue> {
    let text = plain(text);
    (from < to && !text.is_empty()).then_some(Cue { from, to, text })
}

/// The lines of a subtitle file named `name`: `.ass`/`.ssa` by their own form, every other
/// (`.srt`, `.vtt`) as blocks of a time line and text.
pub fn parse_named(name: &str, file: &str) -> Vec<Cue> {
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_lowercase());
    match ending.as_deref() {
        Some("ass" | "ssa") => parse_ass(file),
        _ => parse(file),
    }
}

/// The lines of an SRT or WebVTT file, in the order of their start (the `WEBVTT` header,
/// `NOTE` and `STYLE` blocks have no time line and are left out, cue settings behind the end
/// time are ignored). What cannot be read is left out.
pub fn parse(file: &str) -> Vec<Cue> {
    let mut cues = Vec::new();
    let text = file.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    for block in text.split("\n\n") {
        if cues.len() >= MAX_CUES {
            break;
        }
        let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
        let Some((from, to)) = lines.next().and_then(|l| l.split_once("-->")) else {
            continue;
        };
        // the end may be followed by a position ("X1:… Y1:…")
        let to = to.split_whitespace().next().unwrap_or("");
        let (Some(from), Some(to)) = (time(from), time(to)) else {
            continue;
        };
        let text = plain(&lines.collect::<Vec<_>>().join(" "));
        if from < to && !text.is_empty() {
            cues.push(Cue { from, to, text });
        }
    }
    cues.sort_by_key(|c| c.from);
    cues
}

/// The lines of an Advanced SubStation file (`.ass`, `.ssa`): the `Dialogue:` lines of its
/// `[Events]`, their columns as its `Format:` line names them (`Text` is the last and may hold
/// commas). `\N` and `\n` become spaces, override blocks `{…}` are taken out, drawings
/// (`{\p1}`) are left out.
pub fn parse_ass(file: &str) -> Vec<Cue> {
    let text = file.trim_start_matches('\u{feff}');
    let mut in_events = false;
    let mut columns: Option<(usize, usize, usize, usize)> = None;
    let mut cues = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_events = line.eq_ignore_ascii_case("[events]");
            continue;
        }
        if !in_events {
            continue;
        }
        if let Some(format) = line.strip_prefix("Format:") {
            let names: Vec<String> = format.split(',').map(|n| n.trim().to_lowercase()).collect();
            let find = |n: &str| names.iter().position(|x| x == n);
            columns = match (find("start"), find("end"), find("text")) {
                // the text is the last column: every comma after it belongs to the text
                (Some(start), Some(end), Some(text)) if text + 1 == names.len() => {
                    Some((start, end, text, names.len()))
                }
                _ => None,
            };
            continue;
        }
        let Some(dialogue) = line.strip_prefix("Dialogue:") else {
            continue;
        };
        if cues.len() >= MAX_CUES {
            break;
        }
        // a file without a Format line: the usual columns of version 4+
        let (start, end, at, count) = columns.unwrap_or((1, 2, 9, 10));
        let fields: Vec<&str> = dialogue.splitn(count, ',').collect();
        let (Some(from), Some(to), Some(raw)) = (
            fields.get(start).and_then(|t| time(t)),
            fields.get(end).and_then(|t| time(t)),
            fields.get(at),
        ) else {
            continue;
        };
        if raw.contains("\\p1") || raw.contains("\\p2") || raw.contains("\\p4") {
            continue;
        }
        let raw = raw
            .replace("\\N", " ")
            .replace("\\n", " ")
            .replace("\\h", " ");
        cues.extend(cue(from, to, &raw));
    }
    cues.sort_by_key(|c| c.from);
    cues
}

/// The line shown at `at`.
pub fn at(cues: &[Cue], at: Duration) -> Option<&Cue> {
    // the last line that has started; lines that overlap give the later one
    let started = cues.partition_point(|c| c.from <= at);
    cues[..started].iter().rev().take(4).find(|c| at < c.to)
}

/// Endings of subtitle files beside a video, in the order they are looked for.
pub const ENDINGS: [&str; 4] = ["srt", "vtt", "ass", "ssa"];

/// The names of the subtitle files that may belong to the video `name`, in the order they
/// are looked for.
pub fn names_for(name: &str) -> Vec<String> {
    let Some((stem, _)) = name.rsplit_once('.') else {
        return Vec::new();
    };
    if stem.is_empty() {
        return Vec::new();
    }
    ENDINGS.iter().map(|e| format!("{stem}.{e}")).collect()
}

/// The name of the `.srt` file that belongs to the video `name`.
pub fn name_for(name: &str) -> Option<String> {
    names_for(name).into_iter().next()
}

/// The lines of the first text track of an MP4 file (`ultar_playback::text`), made plain.
pub fn of_track(lines: &[ultar_playback::text::Line]) -> Vec<Cue> {
    lines
        .iter()
        .take(MAX_CUES)
        .filter_map(|l| cue(l.from, l.to, &l.text))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Hello</i>\r\nthere\r\n\r\n\
2\n00:00:03.000 --> 00:00:04.000 X1:10 Y1:20\n{\\an8}مرحبا\n\n\
garbage\n\n3\n00:01:00,000 --> 00:00:59,000\nbackwards\n\n4\n1:02:03,004 --> 1:02:04,000\nlate\x1b[31m\n";

    #[test]
    fn an_srt_file_becomes_lines_in_time() {
        let cues = parse(FILE);
        let seen: Vec<_> = cues
            .iter()
            .map(|c| (c.from.as_millis(), c.text.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (1000, "Hello there"),
                (3000, "مرحبا"),
                (3_723_004, "late [31m")
            ]
        );
        let ms = Duration::from_millis;
        assert_eq!(at(&cues, ms(999)), None);
        assert_eq!(
            at(&cues, ms(1000)).map(|c| c.text.as_str()),
            Some("Hello there")
        );
        assert_eq!(at(&cues, ms(2500)), None);
        assert_eq!(at(&cues, ms(3500)).map(|c| c.text.as_str()), Some("مرحبا"));
        assert_eq!(
            name_for("film.final.mp4").as_deref(),
            Some("film.final.srt")
        );
        assert_eq!(name_for("film"), None);
    }

    #[test]
    fn a_webvtt_file_becomes_lines_in_time() {
        let file = "WEBVTT - film\n\nNOTE a comment --> not a time\nstill note\n\nSTYLE\n::cue { color: red }\n\n\
intro\n00:01.000 --> 00:02.500 align:start line:10%\n<c.yellow>Hello</c> <00:01.500>there\n\n\
00:00:03.000 --> 00:00:04.000\n<v Anna>مرحبا\n";
        let seen: Vec<_> = parse_named("film.VTT", file)
            .into_iter()
            .map(|c| (c.from.as_millis(), c.to.as_millis(), c.text))
            .collect();
        assert_eq!(
            seen,
            [
                (1000, 2500, "Hello there".to_owned()),
                (3000, 4000, "مرحبا".to_owned())
            ]
        );
    }

    #[test]
    fn an_ass_file_becomes_lines_in_time() {
        let file = "\u{feff}[Script Info]\nTitle: x\nDialogue: 0,0:00:09.00,0:00:10.00,not,,0,0,0,,not an event\n\n\
[V4+ Styles]\nFormat: Name, Fontname\nStyle: Default,Arial\n\n\
[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
Dialogue: 0,0:00:01.50,0:00:03.00,Default,,0,0,0,,{\\an8}Hello,\\Nworld, again\n\
Comment: 0,0:00:02.00,0:00:03.00,Default,,0,0,0,,a comment\n\
Dialogue: 0,0:00:04.00,0:00:05.00,Default,,0,0,0,,{\\p1}m 0 0 l 100 0 100 100\n\
Dialogue: 0,1:00:00.5,1:00:01.0,Default,,0,0,0,,مرحبا\n\
Dialogue: 0,0:00:07.00,0:00:06.00,Default,,0,0,0,,backwards\n\
Dialogue: broken\n";
        let seen: Vec<_> = parse_named("film.ass", file)
            .into_iter()
            .map(|c| (c.from.as_millis(), c.to.as_millis(), c.text))
            .collect();
        assert_eq!(
            seen,
            [
                (1500, 3000, "Hello, world, again".to_owned()),
                (3_600_500, 3_601_000, "مرحبا".to_owned())
            ]
        );
        // a file without a Format line takes the usual columns; another order is followed
        let other = "[Events]\nFormat: Start, End, Text\nDialogue: 0:00:01.00,0:00:02.00,a, b\n";
        assert_eq!(parse_ass(other)[0].text, "a, b");
        let bare = "[Events]\nDialogue: 0,0:00:01.00,0:00:02.00,D,,0,0,0,,x\n";
        assert_eq!(parse_ass(bare)[0].text, "x");
        assert_eq!(
            names_for("a.b.mkv"),
            ["a.b.srt", "a.b.vtt", "a.b.ass", "a.b.ssa"]
        );
        assert!(names_for(".mkv").is_empty() && names_for("mkv").is_empty());
    }

    #[test]
    fn hostile_files_are_bounded_and_never_panic() {
        assert!(parse("").is_empty() && parse("-->").is_empty());
        assert!(parse("99999999999999999999:00,0 --> 1:00,0\nx").is_empty());
        let long = format!("0:00,0 --> 0:01,0\n{}", "ش".repeat(5000));
        assert_eq!(parse(&long)[0].text.chars().count(), MAX_TEXT);
        let many = "0:00,0 --> 0:01,0\nx\n\n".repeat(MAX_CUES + 50);
        assert_eq!(parse(&many).len(), MAX_CUES);
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        for _ in 0..500 {
            let text: String = (0..200)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    b"0123456789:,.-> \n<>{}x"[(seed % 22) as usize] as char
                })
                .collect();
            let _ = parse(&text);
            let _ = parse_ass(&format!("[Events]\nDialogue:{text}"));
        }
        let many = "[Events]\nDialogue: 0,0:00:00.00,0:00:01.00,D,,0,0,0,,x\n".to_owned()
            + &"Dialogue: 0,0:00:00.00,0:00:01.00,D,,0,0,0,,x\n".repeat(MAX_CUES + 5);
        assert_eq!(parse_ass(&many).len(), MAX_CUES);
        assert!(time("0:01.0000").is_none() && time("0:01.").is_none());
    }
}
