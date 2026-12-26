//! Blacking out parts of the picture (part of [`crate::app::ImagesApp`], OFFEN-PLAN 5.7): words of
//! the text that was read are tapped, areas are drawn, and then their pixels are gone. The picture
//! is another one then, as after a cut: "Undo" brings back what it was as long as the window is
//! open, and it is saved as a new file, which holds nothing of what lay under the black.

use crate::app::{ImagesApp, Shown};
use crate::app_text::TextCommand;
use crate::change;
use crate::view;
use ultar_textscan::words::{corners_of, words};
use ultar_ui::ui::UiError;
use ultar_ui::Point;

/// Corners around a place of the picture, in its own pixels.
pub(crate) type Corners = [(f32, f32); 4];

/// Most marks at a time.
const MAX: usize = 500;
/// A press that moved less than this (logical points) is a click.
const CLICK: f32 = 4.0;
/// A marked word is so much larger on every side, as a part of the line's height: the letters reach
/// out of the box the service gives now and then.
const MORE: f32 = 0.12;
/// How much of what lies under a mark is still seen while it is only marked.
const SHADE: u32 = 180;

/// What is marked to be blacked out.
#[derive(Default)]
pub(crate) struct Black {
    marks: Vec<Corners>,
    /// The box being drawn: where in the window it was begun, and what it covers.
    drawn: Option<(Point, Option<Corners>)>,
}

impl ImagesApp {
    /// How many places are marked to be blacked out (`None`: nothing is being marked).
    pub fn black_marks(&self) -> Option<usize> {
        self.text.black.as_ref().map(|b| b.marks.len())
    }

    /// "Black out" in the text bar: from now on taps and boxes mark. Words that are marked to be
    /// copied are taken over.
    pub(crate) fn start_black(&mut self) -> Result<(), UiError> {
        let mut marks = self.text.pick.corners(MORE);
        marks.truncate(MAX);
        self.text.pick.unmark();
        self.text.black = Some(Black { marks, drawn: None });
        self.rebuild()
    }

    /// Puts the marks away.
    pub(crate) fn discard_black(&mut self) -> Result<(), UiError> {
        self.text.black = None;
        self.rebuild()
    }

    /// "Black out" needs a mark.
    pub(crate) fn black_buttons(&mut self) -> Result<(), UiError> {
        let none = self.text.black.as_ref().is_some_and(|b| b.marks.is_empty());
        match self.text_button(TextCommand::BlackOut) {
            Some(node) => self.ui.set_disabled(node, none),
            None => Ok(()),
        }
    }

    /// The pointer or a finger went down on the picture; `false`: nothing is being marked.
    pub(crate) fn black_down(&mut self, pos: Point) -> bool {
        let Some(black) = &mut self.text.black else {
            return false;
        };
        black.drawn = Some((pos, None));
        true
    }

    /// It moved: the box reaches there. `false`: none is being drawn.
    pub(crate) fn black_pull(&mut self, pos: Point) -> Result<bool, UiError> {
        let Some((from, _)) = self.text.black.as_ref().and_then(|b| b.drawn) else {
            return Ok(false);
        };
        let covers = self.box_between(from, pos);
        if let Some(black) = &mut self.text.black {
            black.drawn = Some((from, covers));
        }
        self.redraw().map(|()| true)
    }

    /// The box is given up (a second finger came to zoom).
    pub(crate) fn black_drop(&mut self) {
        if let Some(black) = &mut self.text.black {
            black.drawn = None;
        }
    }

    /// It went up: the box is marked, or – it did not move – the word there. `false`: nothing is
    /// being marked.
    pub(crate) fn black_up(&mut self, pos: Point) -> Result<bool, UiError> {
        let Some(drawn) = self.text.black.as_mut().map(|b| b.drawn.take()) else {
            return Ok(false);
        };
        let Some((from, _)) = drawn else {
            return Ok(true);
        };
        let still = (pos.x - from.x).abs() <= CLICK && (pos.y - from.y).abs() <= CLICK;
        let mark = if still {
            self.word_at(pos)
        } else {
            self.box_between(from, pos)
        };
        let tapped = self.picture_at(pos).filter(|_| still);
        let Some(black) = &mut self.text.black else {
            return Ok(true);
        };
        let there = tapped.and_then(|p| black.marks.iter().position(|m| change::within(m, p)));
        match (there, mark) {
            // a second tap takes a mark away
            (Some(i), _) => {
                black.marks.remove(i);
            }
            (None, Some(mark)) if black.marks.len() < MAX => black.marks.push(mark),
            _ => {}
        }
        self.black_buttons()?;
        self.redraw().map(|()| true)
    }

    /// The word of the text under `pos`.
    fn word_at(&mut self, pos: Point) -> Option<Corners> {
        let (x, y) = self.picture_at(pos)?;
        let line = self.text.scan.lines().iter().find(|l| l.holds(x, y))?;
        let mut all = words(line).into_iter().map(|w| corners_of(line, &w, MORE));
        all.find(|corners| change::within(corners, (x, y)))
    }

    /// The box between two points of the window, on the picture.
    fn box_between(&mut self, a: Point, b: Point) -> Option<Corners> {
        let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
        let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        let mut on = corners.map(|_| (0.0, 0.0));
        for (to, (x, y)) in on.iter_mut().zip(corners) {
            *to = self.picture_at(Point::new(x, y))?;
        }
        Some(on)
    }

    /// Blacks out what is marked: from now on it is in none of the picture's pixels.
    pub(crate) fn black_out(&mut self) -> Result<(), UiError> {
        let marks = self.text.black.take().map(|b| b.marks).unwrap_or_default();
        let Shown::Picture(picture) = &self.shown else {
            return Ok(());
        };
        if marks.is_empty() {
            return self.rebuild();
        }
        let black = change::black(picture, &marks);
        self.text.reset();
        self.take_changed(black, self.view, "images.black.done")
    }

    /// Shades what is marked and the box being drawn on the rendered picture.
    pub(crate) fn show_black(&self, data: &mut [u8], size: (u32, u32), area: (u32, u32)) {
        let Some(black) = &self.text.black else {
            return;
        };
        let drawn = black.drawn.and_then(|(_, covers)| covers);
        for mark in black.marks.iter().chain(&drawn) {
            let corners = mark.map(|p| self.view.place(size, area, p));
            view::shade(data, area, corners, SHADE);
        }
    }
}
