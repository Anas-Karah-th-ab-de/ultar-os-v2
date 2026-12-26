//! Picking text on the picture that was read, as on a page (OFFEN-PLAN 5.17): every line has its
//! frame where it lies, also a slanted one. A tap copies a line, a drag marks words across lines, a
//! long press marks one word, and the ends of what is marked can be taken hold of again. The
//! keyboard and a screen reader get to every line. The app draws the picture, says where a point
//! of its window lies on it ([`Place`]) and carries out what is asked for ([`Picked`]).

use crate::mark::{self, Colour, Corners};
use crate::words::{corners_of, words};
use std::time::Instant;
use ultar_bus::messages::ocr::{from_the_right, plain, rows, table, TextLine}; // physical
use ultar_office::hidden::HiddenWord;
use ultar_ui::event::{Key, Modifiers};
use ultar_ui::finger::HOLD;
use ultar_ui::tokens::{size, state};
use ultar_ui::widgets::PictureText;
use ultar_ui::{Point, Rect};

/// So far beside a word (points) a finger and the pointer still mean it, or an end of the marks.
const BESIDE: (f32, f32) = (12.0, 3.0);
const END: (f32, f32) = (24.0, 8.0);
/// A pointer that moved less than this (points) still clicks.
const CLICK: f32 = 4.0;
/// Radius of the knob at an end of the marks, width of a frame and of the one the keyboard is on.
const KNOB: f32 = 7.0;
const FRAME: (f32, f32) = (2.0, 4.0);
/// How much of the accent lies over marked words (as in a text field).
const TINT: f32 = state::SELECTION_OPACITY;
/// Marks are found along the lines: a step across them counts so much more.
const ACROSS: f32 = 8.0;
/// The arrows along a line.
const ARROWS: [Key; 2] = [Key::ArrowLeft, Key::ArrowRight]; // physical

/// A point of the window, and where it lies on the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// In the window (points).
    pub pos: Point,
    /// On the picture, in the pixels the lines are given in.
    pub on: (f32, f32),
    /// So many of these pixels make one point.
    pub per: f32,
}

/// What a tap, a mark or a key asks of the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    /// Other words are marked: the picture is to be drawn again.
    Marks,
    /// This text goes to the clipboard.
    Copy(String),
}

/// How the lines are drawn on the picture.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// The accent colour.
    pub accent: Colour,
    /// Pixels of the drawn area that make one point.
    pub scale: f32,
    /// Pixels of the picture that make one point ([`Place::per`]).
    pub per: f32,
}

/// A word: its line and its place in it, both in reading order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Spot {
    line: usize,
    word: usize,
}

struct Line {
    text: TextLine,
    words: Vec<HiddenWord>,
}

/// The pointer or a finger that is down.
#[derive(Clone, Copy)]
struct Hand {
    from: Place,
    since: Instant,
    /// It marks from this word on (`None`: it has not moved yet).
    marks: Option<Spot>,
    /// A drag is not the text's: it moves the picture ([`Pick::slide`]).
    slides: bool,
    /// It holds a knob: so far from it lies the word that is meant.
    by: (f32, f32),
}

/// The lines of one picture and what is marked of them.
#[derive(Default)]
pub struct Pick {
    lines: Vec<Line>,
    /// From the word it began with to the one it reaches, whichever comes first.
    marked: Option<(Spot, Spot)>,
    /// The line that was copied by itself: it is seen until something else is done.
    tapped: Option<usize>,
    /// The line the keyboard is on.
    at: Option<usize>,
    hand: Option<Hand>,
    /// The last press was a finger's: its marks have knobs to take hold of.
    finger: bool,
}

/// The one of a pair that is meant: a finger's or the pointer's.
fn of(pair: (f32, f32), finger: bool) -> f32 {
    if finger {
        pair.0
    } else {
        pair.1
    }
}

impl Line {
    /// How far `p` is from the word, along the line and across it (0: on it).
    fn away(&self, word: &HiddenWord, p: (f32, f32)) -> (f32, f32) {
        let ((u, v), (long, high)) = (self.text.seen_from(p), self.text.size());
        let (a, b) = ((word.from - 0.5) * long, (word.to - 0.5) * long);
        ((a - u).max(u - b).max(0.0), (v.abs() - high / 2.0).max(0.0))
    }

    /// The line with only these words of it, where they lie.
    fn part(&self, words: &[HiddenWord]) -> TextLine {
        let text: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        let (from, to) = ends(words);
        let ((long, high), (cos, sin)) = (self.text.size(), self.text.way());
        let (x, y) = self.text.middle();
        let u = ((from + to) / 2.0 - 0.5) * long;
        let long = (to - from) * long;
        let w = long * cos.abs() + high * sin.abs();
        let h = long * sin.abs() + high * cos.abs();
        TextLine {
            text: text.join(" "),
            x: (x + u * cos - w / 2.0).round().max(0.0) as u32,
            y: (y + u * sin - h / 2.0).round().max(0.0) as u32,
            w: w.round().max(1.0) as u32,
            h: h.round().max(1.0) as u32,
            ..self.text.clone()
        }
    }

    /// First and last character of these words in the line's text.
    fn characters(&self, from: usize, to: usize) -> (usize, usize) {
        let mut at = 0;
        let mut places = Vec::new();
        for run in self.text.text.split(char::is_whitespace) {
            let long = run.chars().count();
            if long > 0 {
                places.push((at, at + long));
            }
            at += long + 1;
        }
        let of = |i: usize| places.get(i).copied().unwrap_or((at, at));
        (of(from).0, of(to).1)
    }
}

/// Where words begin and end on their line, all together.
fn ends(words: &[HiddenWord]) -> (f32, f32) {
    let ends = words.iter().map(|w| (w.from, w.to));
    ends.fold((1.0, 0.0), |(a, b), (from, to)| {
        (f32::min(a, from), f32::max(b, to))
    })
}

/// The upright box around four corners.
fn bounds(corners: Corners) -> Rect {
    let side = |v: fn(&(f32, f32)) -> f32| {
        let all = corners.iter().map(v);
        let low = all.clone().fold(f32::MAX, f32::min);
        (low, all.fold(f32::MIN, f32::max) - low)
    };
    let ((x, w), (y, h)) = (side(|c| c.0), side(|c| c.1));
    Rect::new(x, y, w, h)
}

impl Pick {
    /// The lines of another picture, in the order they are read; nothing of them is marked.
    pub fn set(&mut self, lines: &[TextLine]) {
        let read = rows(lines).into_iter().flatten().map(|i| Line {
            words: words(&lines[i]),
            text: TextLine {
                text: lines[i].text.trim().to_owned(),
                places: Vec::new(),
                ..lines[i].clone()
            },
        });
        *self = Pick {
            lines: read.filter(|l| !l.words.is_empty()).collect(),
            ..Pick::default()
        };
    }

    /// Puts the lines away.
    pub fn clear(&mut self) {
        self.set(&[]);
    }

    /// How many words are marked (0: nothing is).
    pub fn marked(&self) -> usize {
        self.each_marked().map(|(_, words)| words.len()).sum()
    }

    /// The lines with marked words, by their numbers, and these words.
    fn each_marked(&self) -> impl Iterator<Item = (usize, &[HiddenWord])> {
        let (from, to) = self.span().unwrap_or((Spot::NONE, Spot::NONE));
        let lines = self.lines.iter().enumerate();
        lines.filter_map(move |(i, line)| {
            let first = if i == from.line { from.word } else { 0 };
            let last = if i == to.line { to.word } else { usize::MAX };
            let inside = (from.line..=to.line).contains(&i);
            let end = last.saturating_add(1).min(line.words.len());
            inside.then(|| (i, line.words.get(first..end).unwrap_or_default()))
        })
    }

    /// The marks from the first word to the last.
    fn span(&self) -> Option<(Spot, Spot)> {
        self.marked.map(|(a, b)| (a.min(b), a.max(b)))
    }

    /// What is marked, or everything, in reading order.
    fn taken(&self) -> Vec<TextLine> {
        if self.marked.is_none() {
            return self.lines.iter().map(|l| l.text.clone()).collect();
        }
        let part = |(i, words): (usize, &[HiddenWord])| self.lines[i].part(words);
        self.each_marked().map(part).collect()
    }

    /// The marked text, or all of it: line by line.
    pub fn text(&self) -> String {
        plain(&self.taken())
    }

    /// The marked text, or all of it, as a table (rows and tab-separated cells).
    pub fn table(&self) -> String {
        table(&self.taken())
    }

    /// The text of line `i` (as [`Pick::said`] counts them); nothing is marked then, it is only
    /// seen which line it was.
    pub fn take_line(&mut self, i: usize) -> Option<Picked> {
        let line = self.lines.get(i)?;
        (self.marked, self.tapped) = (None, Some(i));
        Some(Picked::Copy(line.text.text.clone()))
    }

    /// Nothing is marked any more; `true`: something was.
    pub fn unmark(&mut self) -> bool {
        let tapped = self.tapped.take().is_some();
        self.marked.take().is_some() || tapped
    }

    fn mark(&mut self, from: Spot, to: Spot) -> bool {
        self.tapped = None;
        let before = self.marked.replace((from, to));
        before != self.marked
    }

    /// The word nearest to `p`; `reach`: only so far beside it.
    fn word_at(&self, p: (f32, f32), reach: f32) -> Option<Spot> {
        let (spot, far) = self.nearest(p, 1.0)?;
        (far <= reach).then_some(spot)
    }

    /// The word nearest to `p` and how far it is; `across`: how much a step across the line counts.
    fn nearest(&self, p: (f32, f32), across: f32) -> Option<(Spot, f32)> {
        let all = self.lines.iter().enumerate().flat_map(|(line, l)| {
            let words = l.words.iter().enumerate();
            words.map(move |(word, w)| {
                let (u, v) = l.away(w, p);
                (Spot { line, word }, u.hypot(v * across))
            })
        });
        all.min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The corners around each marked word, `more` larger on every side ([`corners_of`]).
    pub fn corners(&self, more: f32) -> Vec<Corners> {
        let words = |(i, words): (usize, &[HiddenWord])| -> Vec<Corners> {
            let line = &self.lines[i].text;
            words.iter().map(|w| corners_of(line, w, more)).collect()
        };
        self.each_marked().flat_map(words).collect()
    }

    /// The corners around marked words of one line, as it lies.
    fn around(&self, line: usize, words: &[HiddenWord]) -> Corners {
        let (from, to) = ends(words);
        let all = HiddenWord {
            text: String::new(),
            from,
            to,
        };
        corners_of(&self.lines[line].text, &all, 0.0)
    }

    /// Where the marks begin and end: below the start of the first word and the end of the last;
    /// `per`: [`Place::per`].
    fn knobs(&self, per: f32) -> Option<[(f32, f32); 2]> {
        let (from, to) = self.span()?;
        let at = |spot: Spot, start: bool| {
            let line = &self.lines[spot.line];
            let word = line.words.get(spot.word)?;
            let from_right = from_the_right(std::slice::from_ref(&line.text)); // physical
            let corners = corners_of(&line.text, word, 0.0);
            // (the corners go round from the upper left one of the level line)
            let below = corners[if start == from_right { 2 } else { 3 }]; // physical
            let (cos, sin) = line.text.way();
            Some((below.0 - sin * KNOB * per, below.1 + cos * KNOB * per))
        };
        Some([at(from, true)?, at(to, false)?])
    }

    /// The pointer (`finger`: a finger) went down. `true`: on the text, so that a drag marks.
    pub fn down(&mut self, at: Place, finger: bool, now: Instant) -> bool {
        self.finger = finger;
        let held = self.held(at);
        self.hand = Some(Hand {
            from: at,
            since: now,
            marks: held.map(|(from, _)| from),
            slides: false,
            by: held.map_or((0.0, 0.0), |(_, by)| by),
        });
        let reach = of(BESIDE, finger) * at.per;
        held.is_some() || self.word_at(at.on, reach).is_some()
    }

    /// The knob at `at`: the word at the other end of the marks, from which they go on, and how far
    /// the middle of its own word is.
    fn held(&self, at: Place) -> Option<(Spot, (f32, f32))> {
        let (first, last) = self.span()?;
        let far = |to: (f32, f32)| (to.0 - at.on.0, to.1 - at.on.1);
        // on a word it is the word that is meant, unless the knob lies right there
        let reach = match self.word_at(at.on, 0.0) {
            Some(_) => KNOB * at.per,
            None => of(END, self.finger) * at.per,
        };
        let near = |knob: &(f32, f32)| far(*knob).0.hypot(far(*knob).1) <= reach;
        let end = self.knobs(at.per)?.iter().rposition(near)?;
        let (own, other) = match end {
            0 => (first, last),
            _ => (last, first),
        };
        let word = self.lines[own.line].words.get(own.word)?;
        let corners = self.around(own.line, std::slice::from_ref(word));
        let middle = (
            (corners[0].0 + corners[2].0) / 2.0,
            (corners[0].1 + corners[2].1) / 2.0,
        );
        Some((other, far(middle)))
    }

    /// It moved while it is down: from the word where it began to the one it is at now everything
    /// is marked. `true`: that is something else than before.
    pub fn moved(&mut self, at: Place) -> bool {
        let Some(hand) = self.hand else {
            return false;
        };
        if hand.slides || hand.marks.is_none() && self.still(&hand, at) {
            return false;
        }
        let word = |p| self.nearest(p, ACROSS).map(|(spot, _)| spot);
        let from = hand.marks.or_else(|| word(hand.from.on));
        let to = word((at.on.0 + hand.by.0, at.on.1 + hand.by.1));
        let (Some(from), Some(to)) = (from, to) else {
            return false;
        };
        let marks = Some(from);
        self.hand = Some(Hand { marks, ..hand });
        self.at = None;
        self.mark(from, to)
    }

    /// It rests: after a while the word under it is marked. `true`: now.
    pub fn rest(&mut self, now: Instant) -> bool {
        let Some(hand) = self.hand.filter(|_| self.rests()) else {
            return false;
        };
        if now.saturating_duration_since(hand.since) < HOLD {
            return false;
        }
        let reach = of(BESIDE, self.finger) * hand.from.per;
        let Some(word) = self.word_at(hand.from.on, reach) else {
            return false;
        };
        let marks = Some(word);
        self.hand = Some(Hand { marks, ..hand });
        self.at = None;
        self.mark(word, word)
    }

    /// What is down is still about where it went down: letting go there is a tap.
    fn still(&self, hand: &Hand, at: Place) -> bool {
        let (dx, dy) = (at.pos.x - hand.from.pos.x, at.pos.y - hand.from.pos.y);
        dx.hypot(dy) <= of((size::TOUCH_SLOP, CLICK), self.finger)
    }

    /// What is down moves the picture when it is dragged; only a tap is the text's.
    pub fn slide(&mut self) {
        if let Some(hand) = &mut self.hand {
            hand.slides = true;
        }
    }

    /// Something is down that marks when it is dragged.
    pub fn holds(&self) -> bool {
        self.hand.is_some_and(|h| !h.slides)
    }

    /// Something is down and rests: the window looks again soon ([`Pick::rest`]).
    pub fn rests(&self) -> bool {
        self.hand.is_some_and(|h| h.marks.is_none() && !h.slides)
    }

    /// It went up: a tap copies the line there; beside the text it takes the marks away.
    pub fn up(&mut self, at: Place) -> Option<Picked> {
        self.moved(at);
        let hand = self.hand.take()?;
        if hand.marks.is_some() {
            return Some(Picked::Marks);
        }
        if !self.still(&hand, at) {
            return None;
        }
        self.at = None;
        let reach = of(BESIDE, self.finger) * at.per;
        match self.word_at(at.on, reach) {
            Some(spot) => self.take_line(spot.line),
            None => self.unmark().then_some(Picked::Marks),
        }
    }

    /// What is down is given up (a second finger came, the pointer left).
    pub fn give_up(&mut self) {
        self.hand = None;
    }

    /// A key over the picture; `None`: it says nothing about the text.
    pub fn key(&mut self, key: Key, modifiers: Modifiers) -> Option<Picked> {
        let last = self.lines.len().checked_sub(1)?;
        let Modifiers { shift, ctrl, .. } = modifiers;
        if modifiers.alt || modifiers.meta {
            return None;
        }
        match key {
            Key::Char('a' | 'A') if ctrl => {
                let end = Spot::last(last, &self.lines[last]);
                self.mark(Spot::first(0), end).then_some(Picked::Marks)
            }
            Key::Char('c' | 'C') if ctrl => self.copy(),
            _ if ctrl => None,
            Key::Enter | Key::Space => self.copy(),
            Key::Escape => {
                let was = self.at.take().is_some() || self.marked.is_some();
                self.unmark();
                was.then_some(Picked::Marks)
            }
            Key::ArrowDown | Key::ArrowUp | Key::Home | Key::End => {
                let marked = self.marked.map(|(_, to)| to.line);
                let here = self.at.or(marked).or(self.tapped);
                let to = match (key, here) {
                    (Key::ArrowDown, Some(at)) => (at + 1).min(last),
                    (Key::ArrowUp, Some(at)) => at.saturating_sub(1),
                    (Key::ArrowDown | Key::Home, _) => 0,
                    _ => last,
                };
                self.go(to, shift);
                Some(Picked::Marks)
            }
            _ if shift && ARROWS.contains(&key) => self.step(key).then_some(Picked::Marks),
            _ => None,
        }
    }

    /// The keyboard goes to line `to`; `shift`: what lies between is marked.
    fn go(&mut self, to: usize, shift: bool) {
        let before = self.at.replace(to);
        if !shift {
            self.unmark();
            return;
        }
        let from = match (self.marked, before) {
            (Some((from, _)), _) => from,
            (None, before) => Spot::first(before.unwrap_or(to)),
        };
        let end = Spot::last(to, &self.lines[to]);
        self.mark(from, if from.line > to { Spot::first(to) } else { end });
    }

    /// The marks reach one word further, to where the arrow `key` points; `true`: they do.
    fn step(&mut self, key: Key) -> bool {
        let start = Spot::first(self.at.unwrap_or(0));
        let (from, to) = match self.marked {
            Some(marks) => marks,
            None => return self.mark(start, start),
        };
        let line = &self.lines[to.line];
        // towards the end of the line: to the left where it is written from the right
        let from_right = from_the_right(std::slice::from_ref(&line.text)); // physical
        let on = (key == ARROWS[1]) != from_right; // physical
        let beside = |word| Some(Spot { word, ..to });
        let next = match (on, to.word) {
            (true, word) if word + 1 < line.words.len() => beside(word + 1),
            (true, _) => (to.line + 1 < self.lines.len()).then(|| Spot::first(to.line + 1)),
            (false, 0) => {
                let above = to.line.checked_sub(1);
                above.map(|i| Spot::last(i, &self.lines[i]))
            }
            (false, word) => beside(word - 1),
        };
        let Some(next) = next else {
            return false;
        };
        self.at = Some(next.line);
        self.mark(from, next)
    }

    /// What is marked, or the line the keyboard is on, or the one that was copied just now.
    fn copy(&mut self) -> Option<Picked> {
        match self.marked {
            Some(_) => Some(Picked::Copy(self.text())),
            None => self.take_line(self.at.or(self.tapped)?),
        }
    }

    /// The lines for a screen reader and the helper, each where it lies; `place`: from the pixels
    /// of the picture to the points of its node.
    pub fn said(&self, place: impl Fn((f32, f32)) -> (f32, f32)) -> PictureText {
        let mut said = PictureText {
            press: true,
            ..PictureText::default()
        };
        for line in self.lines.iter().take(PictureText::MAX_LINES) {
            said.push(&line.text.text, bounds(line.text.corners().map(&place)));
        }
        // the line the marks reach, with what is marked of it; else the one the keyboard is on
        let reached = self.marked.map(|(_, to)| to.line);
        let marks = self.each_marked().find(|(line, _)| Some(*line) == reached);
        said.caret = match (marks, self.span()) {
            (Some((line, words)), Some((from, _))) => {
                let first = if from.line == line { from.word } else { 0 };
                let last = (first + words.len()).saturating_sub(1);
                let (a, b) = self.lines[line].characters(first, last);
                Some((line, a, b))
            }
            _ => self.at.map(|line| (line, 0, 0)),
        };
        said
    }

    /// Draws the frames of the lines and what is marked into an area of pixels (blue, green, red,
    /// opaque); `place`: from the pixels of the picture to those of the area.
    pub fn paint(
        &self,
        data: &mut [u8],
        area: (u32, u32),
        look: Look,
        place: impl Fn((f32, f32)) -> (f32, f32),
    ) {
        let tapped = self.tapped.iter();
        let tapped = tapped.filter_map(|i| Some((*i, self.lines.get(*i)?.words.as_slice())));
        for (i, words) in self.each_marked().chain(tapped) {
            if words.is_empty() {
                continue;
            }
            let corners = self.around(i, words).map(&place);
            mark::tint(data, area, corners, look.accent, TINT);
        }
        for (i, line) in self.lines.iter().enumerate() {
            let thick = of(FRAME, self.at != Some(i)) * look.scale;
            let corners = line.text.corners().map(&place);
            mark::frame(data, area, corners, look.accent, thick);
        }
        let knobs = self.knobs(look.per).filter(|_| self.finger);
        for knob in knobs.iter().flatten() {
            mark::knob(data, area, place(*knob), KNOB * look.scale, look.accent);
        }
    }
}

impl Spot {
    /// Behind every line: nothing is marked.
    const NONE: Spot = Spot {
        line: usize::MAX,
        word: 0,
    };

    fn first(line: usize) -> Spot {
        Spot { line, word: 0 }
    }

    fn last(at: usize, line: &Line) -> Spot {
        Spot {
            line: at,
            word: line.words.len().saturating_sub(1),
        }
    }
}
