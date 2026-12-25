//! Reading a line: the line is cut out, brought to the model's height and read from start to
//! end in thin columns; each column names a character or nothing, repeats collapse (CTC). Every
//! character is a [`Mark`] with its place on the line, so that two readings of a line can be laid
//! over each other ([`crate::numbers`]). The model reads what it sees from left to right, so an
//! Arabic line comes out backwards and is turned into reading order - numbers and Latin words
//! inside it keep their direction.

use crate::picture::{Picture, Strip};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tract_onnx::prelude::*;
use ultar_hal_npu::{Net, Npu};

/// Height of a line as the model takes it.
pub const HEIGHT: usize = 48;
/// The widths the model is prepared for; a line takes the narrowest that holds it.
pub const WIDTHS: [usize; 4] = [160, 320, 640, 1280];

/// So much of a strip's height the model for both scripts always gets: closer to the writing it
/// sees more of the thin letters of Arabic.
pub const CLOSE: f32 = 0.7;
/// The model for Latin gets all of it: whether an "s" is a capital the room around it says.
pub const WHOLE: f32 = 1.0;

type Model = std::sync::Arc<TypedRunnableModel>;

/// The model that reads lines, and its characters.
pub struct Reader {
    path: PathBuf,
    /// Prepared per width, on first use.
    models: HashMap<usize, Model>,
    /// Character of every class after "nothing" (class 0).
    chars: Vec<String>,
    /// The NPU, if the reading runs there (blobs `npu/<stem>-<width>.blob` beside the model).
    npu: Option<Arc<Npu>>,
    /// Loaded per width on first use; `None`: no blob for that width (then `tract`).
    nets: HashMap<usize, Option<Net>>,
    /// So much of a strip's height is always read ([`CLOSE`], [`WHOLE`]).
    least: f32,
}

/// A character a model named on a line, in the order it was seen (from the left).
#[derive(Clone, PartialEq, Debug)]
pub struct Mark {
    /// The character.
    pub text: String,
    /// How likely it is (0..=1).
    pub sure: f32,
    /// Where it was named, as a part of the line's length (0..=1): from.
    pub from: f32,
    /// ... and to.
    pub to: f32,
}

/// The classes named along a line (`classes` per column, likelihoods) as characters: the best
/// class of every column, repeats and "nothing" removed. `used`: the part of the columns the line
/// takes (the rest is padding).
pub fn decode(probs: &[f32], classes: usize, chars: &[String], used: f32) -> Vec<Mark> {
    let columns = (probs.len() / classes.max(1)) as f32 * used.max(1e-3);
    let mut marks: Vec<Mark> = Vec::new();
    let mut last = 0usize;
    for (i, column) in probs.chunks_exact(classes.max(1)).enumerate() {
        let (best, p) =
            column.iter().enumerate().fold(
                (0, f32::MIN),
                |b, (i, p)| if *p > b.1 { (i, *p) } else { b },
            );
        let (from, to) = (i as f32 / columns, (i + 1) as f32 / columns);
        if best != 0 && best == last {
            if let Some(m) = marks.last_mut() {
                (m.sure, m.to) = (m.sure.max(p), to.min(1.0));
            }
        } else if let Some(c) = best.checked_sub(1).and_then(|c| chars.get(c)) {
            marks.push(Mark {
                text: c.clone(),
                sure: p,
                from: from.min(1.0),
                to: to.min(1.0),
            });
        }
        last = best;
    }
    marks
}

/// How sure a reading is: the mean over its characters (0: none).
pub fn sure(marks: &[Mark]) -> f32 {
    marks.iter().map(|m| m.sure).sum::<f32>() / marks.len().max(1) as f32
}

/// The characters as they were seen, from the left.
pub fn seen(marks: &[Mark]) -> String {
    marks.iter().map(|m| m.text.as_str()).collect()
}

/// Whether `c` is an Arabic letter or digit.
pub fn arabic(c: char) -> bool {
    matches!(c as u32, 0x0600..=0x06FF | 0x0750..=0x077F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

/// Whether `c` is an Arabic letter: what makes a line an Arabic one (its digits do not).
pub fn arabic_letter(c: char) -> bool {
    arabic(c) && !matches!(c as u32, 0x0600..=0x061F | 0x0660..=0x066C | 0x06D4 | 0x06F0..=0x06F9)
}

/// Whether `c` is a digit of either script.
pub fn digit(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '٠'..='٩' | '۰'..='۹')
}

/// Signs that join Latin words and numbers when they stand between two of them: "14:30", "a@b.de".
const JOINTS: &str = ":*./+-@_&=#~?%'";
/// ... and the parts of a number: the comma, the Arabic signs of the decimals and the thousands,
/// the Arabic comma.
const COMMAS: &str = ",\u{66b}\u{66c}\u{60c}";
/// Signs that belong to the number they touch: percent, dollar, euro, pound, degree.
const UNITS: &str = "%$\u{20ac}\u{a3}\u{b0}";
/// ... and those of them that are written after it: in an Arabic line they stand on its left.
const AFTER: &str = "%\u{b0}";

/// Which characters of an Arabic line, as it is seen from the left, keep their direction: Latin
/// words and numbers (of either script) with what joins them and one space between two of them
/// (a telephone number in groups is printed to be read from the left in any line).
fn upright(chars: &[char]) -> Vec<bool> {
    let words = |c: &char| c.is_ascii_alphanumeric() || digit(*c);
    let mut up: Vec<bool> = chars.iter().map(words).collect();
    let words: Vec<usize> = (0..chars.len()).filter(|i| up[*i]).collect();
    for pair in words.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let joined = match &chars[a + 1..b] {
            [' '] => true,
            [c] if COMMAS.contains(*c) => digit(chars[a]) && digit(chars[b]),
            between => between.iter().all(|c| JOINTS.contains(*c)),
        };
        up[a + 1..b].fill(joined);
    }
    for i in words.into_iter().filter(|i| chars[*i].is_ascii_digit()) {
        if let Some(l) = i.checked_sub(1).filter(|l| !up[*l]) {
            let c = chars[l];
            up[l] = "+-".contains(c) || UNITS.contains(c) && !AFTER.contains(c);
        }
        if let Some(c) = chars.get(i + 1).filter(|_| !up[i + 1]) {
            up[i + 1] = UNITS.contains(*c);
        }
    }
    bracketed(chars, &mut up);
    up
}

/// "Ultar OS (Beta)": brackets around Latin words behind Latin words go with them.
fn bracketed(chars: &[char], up: &mut [bool]) {
    for open in (0..chars.len()).filter(|i| chars[*i] == '(') {
        let close = (open + 1..chars.len()).find(|i| !up[*i]);
        let Some(close) = close.filter(|c| chars[*c] == ')') else {
            continue;
        };
        let latin = |c: &char| c.is_ascii_alphabetic();
        let before = chars[..open].iter().rposition(|c| *c != ' ');
        let behind = before.filter(|b| open - b <= 2 && latin(&chars[*b]));
        if let Some(b) = behind.filter(|_| chars[open..close].iter().any(latin)) {
            up[b..=open].fill(true);
            up[close] = true;
        }
    }
}

/// A bracket as it is written, for one seen in a line that runs from the right.
fn mirrored(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '«' => '»',
        '»' => '«',
        '<' => '>',
        '>' => '<',
        c => c,
    }
}

/// The characters of a line as they are read, each with its number as seen from the left.
fn order(seen: &[char]) -> Vec<(usize, char)> {
    let all = || seen.iter().copied().enumerate();
    if !seen.iter().copied().any(arabic) {
        return all().collect();
    }
    let up = upright(seen);
    let mut parts: Vec<Vec<(usize, char)>> = Vec::new();
    for (i, c) in all() {
        let goes_on = up[i] && i > 0 && up[i - 1];
        match parts.last_mut().filter(|_| goes_on) {
            Some(run) => run.push((i, c)),
            None if up[i] => parts.push(vec![(i, c)]),
            None => parts.push(vec![(i, mirrored(c))]),
        }
    }
    parts.into_iter().rev().flatten().collect()
}

/// A line as seen from left to right, in reading order: unchanged without Arabic letters,
/// else reversed with its Latin words and numbers kept as they are.
pub fn reading_order(seen: &str) -> String {
    let chars: Vec<char> = seen.chars().collect();
    order(&chars).into_iter().map(|(_, c)| c).collect()
}

/// The text of `marks` in reading order, and where each of its characters stands: its middle, as a
/// part of the line's length (0..=1) from the left end.
pub fn in_reading_order(marks: &[Mark]) -> (String, Vec<f32>) {
    let place = |m: &Mark| (m.from + m.to) / 2.0;
    let seen: Vec<(char, f32)> = marks
        .iter()
        .flat_map(|m| m.text.chars().map(move |c| (c, place(m))))
        .collect();
    let chars: Vec<char> = seen.iter().map(|(c, _)| *c).collect();
    let read = order(&chars).into_iter();
    read.map(|(i, c)| (c, seen[i].1)).unzip()
}

impl Reader {
    /// Loads the characters; the model is prepared per width when first needed.
    /// `least`: so much of a strip's height is always read ([`CLOSE`], [`WHOLE`]).
    pub fn load(
        (model, chars): (&Path, &Path),
        npu: Option<&Arc<Npu>>,
        least: f32,
    ) -> TractResult<Reader> {
        let text = std::fs::read_to_string(chars)?;
        let mut chars: Vec<String> = text.lines().map(str::to_owned).collect();
        // the last class is the space between words
        chars.push(" ".to_owned());
        Ok(Reader {
            path: model.to_owned(),
            models: HashMap::new(),
            chars,
            npu: npu.cloned(),
            nets: HashMap::new(),
            least,
        })
    }

    /// The NPU net for `width`, loaded on first use (`None`: no NPU or no blob for this width).
    fn net(&mut self, width: usize) -> Option<&mut Net> {
        if !self.nets.contains_key(&width) {
            let net = self.npu.as_ref().and_then(|npu| {
                let dir = self.path.parent()?;
                let stem = self.path.file_stem()?.to_str()?;
                crate::npu::load(npu, dir, &format!("{stem}-{width}"))
            });
            self.nets.insert(width, net);
        }
        self.nets.get_mut(&width).and_then(Option::as_mut)
    }

    fn model(&mut self, width: usize) -> TractResult<&Model> {
        if !self.models.contains_key(&width) {
            let model = tract_onnx::onnx()
                // the file names sizes that only hold for its own free input size
                .with_ignore_output_shapes(true)
                .with_ignore_value_info(true)
                .model_for_path(&self.path)?
                .with_input_fact(0, f32::fact([1, 3, HEIGHT, width]).into())?
                .into_optimized()?
                .into_runnable()?;
            self.models.insert(width, model);
        }
        Ok(&self.models[&width])
    }

    /// Reads the line in `strip` of `picture`: its characters as seen from the left.
    pub fn read(&mut self, picture: &Picture, strip: Strip) -> TractResult<Vec<Mark>> {
        let longest = WIDTHS[3] as f32 / HEIGHT as f32;
        let strip = crate::ink::close(picture, strip, self.least, longest);
        let wide = (strip.w * HEIGHT as f32 / strip.h.max(1.0)).ceil() as usize;
        let width = WIDTHS
            .iter()
            .copied()
            .find(|w| *w >= wide)
            .unwrap_or(WIDTHS[3]);
        let used = wide.clamp(1, width);
        let mut t = tract_ndarray::Array4::<f32>::zeros((1, 3, HEIGHT, width));
        for y in 0..HEIGHT {
            for x in 0..used {
                let along = (x as f32 + 0.5) * strip.w / used as f32;
                let (px, py) = strip.at(along, (y as f32 + 0.5) * strip.h / HEIGHT as f32);
                let c = picture.sample(px - 0.5, py - 0.5);
                for k in 0..3 {
                    t[[0, k, y, x]] = c[2 - k] / 127.5 - 1.0;
                }
            }
        }
        let chars = self.chars.clone();
        let (flat, classes) = match self.net(width) {
            Some(net) => {
                let flat = crate::npu::run(net, t.as_slice().unwrap_or(&[]))?;
                let classes = net
                    .args()
                    .filter(|a| a.output)
                    .find_map(|a| a.dims.last().copied());
                (flat, classes.unwrap_or(1))
            }
            None => {
                let out = self.model(width)?.run(tvec!(t.into_tensor().into()))?;
                let probs = out[0].to_plain_array_view::<f32>()?;
                let classes = probs.shape().last().copied().unwrap_or(1);
                (probs.iter().copied().collect::<Vec<f32>>(), classes)
            }
        };
        let part = used as f32 / width as f32;
        Ok(decode(&flat, classes, &chars, part))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_become_characters_once() {
        let chars: Vec<String> = ["a", "b", " "].iter().map(|s| (*s).to_owned()).collect();
        // classes: nothing, a, b, space; columns: a a - b b - b space
        let col = |i: usize| {
            (0..4)
                .map(|k| if k == i { 0.9 } else { 0.03 })
                .collect::<Vec<f32>>()
        };
        let probs: Vec<f32> = [1, 1, 0, 2, 2, 0, 2, 3]
            .iter()
            .flat_map(|i| col(*i))
            .collect();
        let marks = decode(&probs, 4, &chars, 1.0);
        assert_eq!(seen(&marks), "abb ");
        assert!((sure(&marks) - 0.9).abs() < 1e-6);
        // eight columns: the first letter in the first two, the last in the last one
        assert_eq!((marks[0].from, marks[0].to), (0.0, 0.25));
        assert_eq!((marks[3].from, marks[3].to), (0.875, 1.0));
        // half of the columns are padding: the places are those on the line
        let half = decode(&probs, 4, &chars, 0.5);
        assert_eq!((half[0].from, half[0].to), (0.0, 0.5));
        assert!(decode(&[], 4, &chars, 1.0).is_empty() && sure(&[]) == 0.0);
    }

    #[test]
    fn an_arabic_line_is_turned_and_its_numbers_stay() {
        let seen = |logical: &str| logical.chars().rev().collect::<String>();
        assert_eq!(reading_order("Ultar OS 2.0"), "Ultar OS 2.0");
        let word = "\u{633}\u{644}\u{627}\u{645}";
        assert_eq!(reading_order(&seen(word)), word);
        // word, space, number: seen from the left the number comes first and reads forwards
        let release = "\u{627}\u{644}\u{625}\u{635}\u{62f}\u{627}\u{631}";
        let line = format!("2.0 {}", seen(release));
        assert_eq!(reading_order(&line), format!("{release} 2.0"));
        // a Latin name of two words inside an Arabic line keeps its order and its space
        let line = format!("Ultar OS {}", seen(word));
        assert_eq!(reading_order(&line), format!("{word} Ultar OS"));
        // numbers of either script are written from the left, with what stands inside them
        for number in [
            "19,90",
            "02.12.2026",
            "14:30",
            "٢٠٢٦",
            "١٩٫٩٠",
            "0151 2345678",
        ] {
            let line = format!("{number} {}", seen(release));
            assert_eq!(reading_order(&line), format!("{release} {number}"));
        }
        // the sign of a percentage or a degree stands on its left, and is written after the number
        for (stands, written) in [("٪١٥", "١٥٪"), ("%15", "15%"), ("°21", "21°")] {
            let line = format!("{stands} {}", seen(word));
            assert_eq!(reading_order(&line), format!("{word} {written}"));
        }
        // a comma between words is no part of a number
        let line = format!("{} ،{}", seen(word), seen(release));
        assert_eq!(reading_order(&line), format!("{release}، {word}"));
    }

    #[test]
    fn signs_belong_to_what_they_join_and_brackets_open_where_the_reading_begins() {
        let seen = |logical: &str| logical.chars().rev().collect::<String>();
        let word = "\u{633}\u{644}\u{627}\u{645}";
        // a colon behind the word and the full stop at the end are no part of the number
        assert_eq!(
            reading_order(&format!("15 :{}", seen(word))),
            format!("{word}: 15")
        );
        assert_eq!(
            reading_order(&format!("15:{}", seen(word))),
            format!("{word}:15")
        );
        assert_eq!(
            reading_order(&format!(".15 {}", seen(word))),
            format!("{word} 15.")
        );
        // what joins two words or numbers, a sign before a number and its unit stay with them
        for part in [
            "info@ultar.example",
            "http://a.b/c",
            "+49 151 23",
            "15%",
            "19€",
            "25/12/2026",
        ] {
            let line = format!("{part} {}", seen(word));
            assert_eq!(reading_order(&line), format!("{word} {part}"));
        }
        // a pair of numbers with a dash and blanks between them runs from the right
        assert_eq!(
            reading_order(&format!("20 - 10 {}", seen(word))),
            format!("{word} 10 - 20")
        );
        // brackets are seen as they are printed: the one that opens stands on the right
        let line = format!("(2.0) {}", seen(word));
        assert_eq!(reading_order(&line), format!("{word} (2.0)"));
        let line = format!("({}) {}", seen(word), seen(word));
        assert_eq!(reading_order(&line), format!("{word} ({word})"));
        let line = format!("Ultar OS (Beta) {}", seen(word));
        assert_eq!(reading_order(&line), format!("{word} Ultar OS (Beta)"));
    }

    #[test]
    fn every_character_keeps_its_place_on_the_line() {
        // seen from the left: the number, then the word backwards
        let marks: Vec<Mark> = "12 \u{645}\u{644}"
            .chars()
            .zip([0.1, 0.2, 0.3, 0.6, 0.8])
            .map(|(c, at)| Mark {
                text: c.to_string(),
                sure: 0.9,
                from: at,
                to: at,
            })
            .collect();
        let (text, places) = in_reading_order(&marks);
        assert_eq!(text, "\u{644}\u{645} 12");
        assert_eq!(places, [0.8, 0.6, 0.3, 0.1, 0.2]);
    }
}
