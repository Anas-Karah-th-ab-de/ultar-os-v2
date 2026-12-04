//! Subtitles: the `.srt` file beside a video (same name, other ending). The file is hostile
//! input: its size, the number of its lines and the length of each are bounded, and markup
//! (`<i>`, `{\an8}`) is taken out rather than interpreted.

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

/// `hh:mm:ss,mmm` (also with a dot, also without hours).
fn time(text: &str) -> Option<Duration> {
    let (clock, millis) = text.trim().split_once([',', '.'])?;
    let millis: u64 = millis.trim().parse().ok().filter(|m| *m < 1000)?;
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

/// The lines of an SRT file, in the order of their start. What cannot be read is left out.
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

/// The line shown at `at`.
pub fn at(cues: &[Cue], at: Duration) -> Option<&Cue> {
    // the last line that has started; lines that overlap give the later one
    let started = cues.partition_point(|c| c.from <= at);
    cues[..started].iter().rev().take(4).find(|c| at < c.to)
}

/// The name of the subtitle file that belongs to the video `name`.
pub fn name_for(name: &str) -> Option<String> {
    let (stem, _) = name.rsplit_once('.')?;
    (!stem.is_empty()).then(|| format!("{stem}.srt"))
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
        }
    }
}
