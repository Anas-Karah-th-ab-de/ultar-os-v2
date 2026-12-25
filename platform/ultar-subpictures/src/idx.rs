//! The text beside a DVD's subtitles (`.idx`): which languages there are, when each line is shown
//! and where its packets begin in the `.sub` file. (Size and colours: [`crate::vobsub::Head`].)

use std::time::Duration;

/// Most languages of a file (a DVD has at most as many), and lines of one.
pub const MAX_LANGUAGES: usize = 32;
pub const MAX_LINES: usize = 20_000;

/// A language: its number in the packets, its name and its lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    /// 0–31.
    pub number: u8,
    /// The code the file names (`de`).
    pub name: String,
    /// When each line is shown and where its packets begin.
    pub lines: Vec<(Duration, u64)>,
}

/// `hh:mm:ss:mmm`.
fn clock(text: &str) -> Option<Duration> {
    let mut parts = text.trim().split(':');
    let mut number = || {
        let number: u64 = parts.next()?.trim().parse().ok()?;
        (number < 1000).then_some(number)
    };
    let (hours, minutes, seconds, millis) = (number()?, number()?, number()?, number()?);
    let seconds = (hours * 60 + minutes) * 60 + seconds;
    Some(Duration::from_millis(seconds * 1000 + millis))
}

/// The languages `index` names, in its order.
pub fn languages(index: &str) -> Vec<Language> {
    let mut all: Vec<Language> = Vec::new();
    for line in index.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        match name.trim() {
            // id: en, index: 0
            "id" => {
                if all.len() >= MAX_LANGUAGES {
                    break;
                }
                let (name, number) = value.split_once(',').unwrap_or((value, ""));
                let number = number.trim().strip_prefix("index:");
                let number = number.and_then(|n| n.trim().parse::<u8>().ok());
                let number = number.filter(|n| *n < 32);
                all.push(Language {
                    number: number.unwrap_or(all.len() as u8),
                    name: name.trim().chars().take(16).collect(),
                    lines: Vec::new(),
                });
            }
            // timestamp: 00:00:01:101, filepos: 0000003000
            "timestamp" => {
                let place = value.split_once(',').and_then(|(time, place)| {
                    let place = place.trim().strip_prefix("filepos:")?;
                    let place = u64::from_str_radix(place.trim(), 16).ok()?;
                    Some((clock(time)?, place))
                });
                if let (Some(place), Some(language)) = (place, all.last_mut()) {
                    if language.lines.len() < MAX_LINES {
                        language.lines.push(place);
                    }
                }
            }
            _ => {}
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_and_their_lines_are_read() {
        let index = "# VobSub index file, v7\nlangidx: 0\n\nid: en, index: 3\n\
timestamp: 00:00:01:101, filepos: 0000003000\ntimestamp: 01:02:03:004, filepos: zz\n\
# alt: Deutsch\nid: de\ntimestamp: 01:02:03:004, filepos: 00000ff800\ntimestamp: 9:9, filepos: 0\n";
        let all = languages(index);
        let ms = Duration::from_millis;
        let seen: Vec<_> = all
            .iter()
            .map(|l| (l.number, l.name.as_str(), l.lines.as_slice()))
            .collect();
        let second = [(ms(3_723_004), 0xff800)];
        assert_eq!(
            seen,
            [(3, "en", &[(ms(1101), 0x3000)][..]), (1, "de", &second)]
        );
    }

    #[test]
    fn a_text_without_an_end_is_bounded() {
        let many = "id: x\n".repeat(99);
        assert_eq!(languages(&many).len(), MAX_LANGUAGES);
        let lines = "timestamp: 0:0:0:0, filepos: 1\n".repeat(MAX_LINES + 9);
        assert!(languages(&lines).is_empty(), "no language before the lines");
        let lines = format!("id: {}\n{lines}", "x".repeat(99));
        let all = languages(&lines);
        assert_eq!((all[0].name.len(), all[0].lines.len()), (16, MAX_LINES));
        assert!(languages("timestamp: 999999999999:0:0:0, filepos: 1").is_empty());
    }
}
