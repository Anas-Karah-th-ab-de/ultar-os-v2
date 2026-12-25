//! # ultar-textview – many lines of text in a picture
//!
//! The editor and the terminal show their text in an [`ultar_ui::widgets::PixelArea`]: this
//! crate draws the visible lines of a [`Source`] into a [`Canvas`] and answers where a point
//! lies in the text. Each line takes the direction of its first strong letter (an Arabic line
//! runs right to left and starts at the right edge, a Latin line at the left), so Arabic and
//! code mix in one file. Lines are not wrapped; a line wider than the view is clipped.
//!
//! Positions are `(line, byte)` with the byte offset inside the line ([`Pos`]).

#![forbid(unsafe_code)]

use std::rc::Rc;
use ultar_i18n::bidi::direction_of;
use ultar_i18n::Direction;
use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::geom::Rect;
use ultar_ui::icon::IconCache;
use ultar_ui::paint::{PaintEnv, Painter, Resources, TextSpec};
use ultar_ui::text::{FontRole, TextAlign, TextEngine, TextLayout};
use ultar_ui::tokens::{typography, ColorRole};
use ultar_ui::widgets::{PictureLine, PictureText};
use ultar_ui::Color;

/// Space between the text and the edges of the view, in points.
const PAD: f32 = 8.0;
/// Width of the caret, in points.
const CARET_W: f32 = 1.5;
/// Lines of the text for one turn of the wheel.
const WHEEL: f32 = 3.0;

/// A place in the text: line number and byte offset inside that line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    /// Line, from 0.
    pub line: usize,
    /// Byte offset inside the line (on a character boundary).
    pub byte: usize,
}

impl Pos {
    /// The place `byte` on `line`.
    pub const fn new(line: usize, byte: usize) -> Pos {
        Pos { line, byte }
    }
}

/// The lines a view shows.
pub trait Source {
    /// Number of lines (at least one for an empty text).
    fn lines(&self) -> usize;
    /// Line `i` without its line end.
    fn line(&self, i: usize) -> &str;
    /// The pieces of line `i` drawn in another colour than the text, as byte ranges in the
    /// line, in order and not overlapping (none: the whole line in the text colour).
    fn colors(&self, _i: usize) -> Vec<(usize, usize, ColorRole)> {
        Vec::new()
    }
}

impl Source for [String] {
    fn lines(&self) -> usize {
        self.len()
    }
    fn line(&self, i: usize) -> &str {
        self.get(i).map_or("", String::as_str)
    }
}

impl Source for Vec<String> {
    fn lines(&self) -> usize {
        self.len()
    }
    fn line(&self, i: usize) -> &str {
        self.get(i).map_or("", String::as_str)
    }
}

/// What is marked in the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Marks {
    /// The caret, when the view shows one.
    pub caret: Option<Pos>,
    /// The selected range (either order).
    pub selection: Option<(Pos, Pos)>,
}

/// Why a view could not be made or drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewError(pub String);

impl std::fmt::Display for ViewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "text view: {}", self.0)
    }
}

impl std::error::Error for ViewError {}

/// A text view: fonts, the first visible line and how lines are drawn.
pub struct TextView {
    resources: Resources,
    env: PaintEnv,
    spec: TextSpec,
    /// First visible line.
    pub first: usize,
    /// Line numbers at the start edge (editor).
    pub numbers: bool,
    /// The part of a line the wheel turned beside the whole ones.
    turned: f32,
}

impl TextView {
    /// A view in `env` (language, theme, scale); `mono` draws in the fixed-width font.
    pub fn new(env: PaintEnv, mono: bool) -> Result<TextView, ViewError> {
        let text = TextEngine::new().map_err(|e| ViewError(format!("{e:?}")))?;
        let icons = IconCache::new().map_err(|e| ViewError(format!("{e:?}")))?;
        let role = if mono { FontRole::Mono } else { FontRole::Text };
        Ok(TextView {
            resources: Resources { text, icons },
            env,
            spec: TextSpec::new(typography::BODY).role(role),
            first: 0,
            numbers: false,
            turned: 0.0,
        })
    }

    /// Another language, theme or scale.
    pub fn set_env(&mut self, env: PaintEnv) {
        self.env = env;
    }

    /// The paint environment.
    pub fn env(&self) -> PaintEnv {
        self.env
    }

    fn layout(&mut self, text: &str, dir: Direction) -> Rc<TextLayout> {
        let shown = shown_text(text);
        ultar_ui::paint::layout_directed(
            &mut self.resources,
            &self.env,
            &shown,
            self.spec,
            None,
            dir,
        )
    }

    /// Height of one line in device pixels.
    pub fn line_height(&mut self) -> f32 {
        // Latin capitals and descenders with Arabic letters: the tallest line of either script
        let probe = self.layout("Ag \u{639}\u{631}\u{628}\u{64A}", Direction::Ltr);
        probe.height.max(1.0).ceil()
    }

    /// Whole lines that fit into `height` device pixels.
    pub fn rows(&mut self, height: u32) -> usize {
        let pad = 2.0 * PAD * self.env.scale;
        ((height as f32 - pad).max(0.0) / self.line_height())
            .floor()
            .max(1.0) as usize
    }

    /// `line` is visible in a view of `rows` lines.
    pub fn shows(&self, line: usize, rows: usize) -> bool {
        (self.first..self.first + rows.max(1)).contains(&line)
    }

    /// Scrolls so that `line` is visible in a view of `rows` lines.
    pub fn reveal(&mut self, line: usize, rows: usize) {
        if line < self.first {
            self.first = line;
        } else if line >= self.first + rows.max(1) {
            self.first = line + 1 - rows.max(1);
        }
    }

    /// Scrolls by `lines` (negative: up), within the text.
    pub fn scroll(&mut self, lines: isize, total: usize, rows: usize) {
        let last = total.saturating_sub(rows.max(1));
        let next = self.first as isize + lines;
        self.first = (next.max(0) as usize).min(last);
    }

    /// The lines of the text for `turns` of the wheel: three each. A touchpad and a finger turn
    /// it by parts of one; what is over or lacks a whole line counts with the next turn.
    pub fn wheel(&mut self, turns: f32) -> isize {
        let all = self.turned + turns * WHEEL;
        let whole = all.round();
        self.turned = if all.is_finite() { all - whole } else { 0.0 };
        whole as isize
    }

    /// How far one turn of the wheel moves the text, in points.
    pub fn wheel_turn(&mut self) -> f32 {
        WHEEL * self.line_height() / self.env.scale
    }

    fn gutter(&mut self, total: usize) -> f32 {
        if !self.numbers {
            return 0.0;
        }
        let digits = total.max(1).to_string().len().max(3);
        let probe = self.layout(&"8".repeat(digits), Direction::Ltr);
        probe.width + 2.0 * PAD * self.env.scale
    }

    /// The text column: left and right edge in pixels for a view `width` wide.
    fn column(&mut self, width: u32, total: usize) -> (f32, f32) {
        let pad = PAD * self.env.scale;
        let gutter = self.gutter(total);
        let w = width as f32;
        if self.env.direction == Direction::Rtl {
            (pad, w - gutter - pad)
        } else {
            (gutter + pad, w - pad)
        }
    }

    /// Where the text of `line` starts (left edge of its layout) in a column.
    fn line_origin(layout: &TextLayout, column: (f32, f32)) -> f32 {
        if layout.rtl {
            column.1 - layout.width
        } else {
            column.0
        }
    }

    /// Draws the visible lines of `source` into a new canvas of `width` × `height` pixels.
    pub fn render(
        &mut self,
        width: u32,
        height: u32,
        source: &dyn Source,
        marks: &Marks,
    ) -> Result<Canvas, ViewError> {
        let mut canvas = Canvas::new(width.max(1), height.max(1), PixelFormat::Bgrx8)
            .map_err(|e| ViewError(format!("{e:?}")))?;
        let total = source.lines();
        let g = Geometry {
            column: self.column(width, total),
            gutter: self.gutter(total),
            width: width as f32,
            height: height as f32,
            line_h: self.line_height(),
            scale: self.env.scale,
            rtl: self.env.direction == Direction::Rtl,
        };
        let last = (self.first + self.rows(height) + 1).min(total);
        let mut rows = Vec::with_capacity(last.saturating_sub(self.first));
        for i in self.first..last {
            let text = source.line(i);
            let dir = direction_of(text, self.env.direction);
            let number = self
                .numbers
                .then(|| self.layout(&(i + 1).to_string(), Direction::Ltr));
            rows.push(Row {
                line: i,
                layout: self.layout(text, dir),
                colors: source.colors(i),
                number,
            });
        }
        {
            let mut p = Painter::new(&mut canvas, &mut self.resources, self.env);
            g.ground(&mut p);
            for (n, row) in rows.iter().enumerate() {
                g.row(&mut p, n, row, marks);
            }
        }
        canvas.take_damage();
        Ok(canvas)
    }

    /// What the visible lines say, for the screen reader and the helper
    /// (`ultar_ui::ui::Ui::set_picture_text`): each with its place, a blank one only where the
    /// caret stands.
    pub fn said(
        &mut self,
        (width, height): (u32, u32),
        source: &dyn Source,
        marks: &Marks,
    ) -> PictureText {
        let total = source.lines();
        let last = (self.first + self.rows(height)).min(total);
        let (line_h, scale) = (self.line_height(), self.env.scale);
        let (from, to) = self.column(width, total);
        let mut said = PictureText::default();
        for i in self.first..last {
            let line = source.line(i);
            let caret = marks.caret.filter(|c| c.line == i);
            if line.trim().is_empty() && caret.is_none() {
                continue;
            }
            let top = PAD * scale + (i - self.first) as f32 * line_h;
            let wide = (to - from).max(0.0);
            let place = Rect::new(from / scale, top / scale, wide / scale, line_h / scale);
            said.lines.push(PictureLine {
                text: line.to_owned(),
                note: String::new(),
                rect: place,
            });
            if let Some(caret) = caret {
                let selected = selected_bytes(marks, i, line.len());
                let (a, b) = selected.unwrap_or((caret.byte, caret.byte));
                let characters = |byte: usize| line.get(..byte).map_or(0, |t| t.chars().count());
                said.caret = Some((said.lines.len() - 1, characters(a), characters(b)));
            }
        }
        said
    }

    /// The place nearest to the point `(x, y)` (device pixels inside the view).
    pub fn hit(&mut self, width: u32, x: f32, y: f32, source: &dyn Source) -> Pos {
        let total = source.lines().max(1);
        let line_h = self.line_height();
        let row = ((y - PAD * self.env.scale) / line_h).floor().max(0.0) as usize;
        let line = (self.first + row).min(total - 1);
        let text = source.line(line);
        let dir = direction_of(text, self.env.direction);
        let layout = self.layout(text, dir);
        let column = self.column(width, total);
        let origin = Self::line_origin(&layout, column);
        let byte = layout.index_at_x(x - origin).min(text.len());
        Pos::new(line, byte)
    }

    /// `true` when `line` of `source` runs right to left.
    pub fn is_rtl(&self, source: &dyn Source, line: usize) -> bool {
        direction_of(source.line(line), self.env.direction) == Direction::Rtl
    }

    /// The colour of the view's ground (for the part a picture does not cover).
    pub fn ground(&self) -> Color {
        self.env.palette().get(ColorRole::Surface)
    }
}

/// The selected bytes of line `i`, which has `len` bytes.
fn selected_bytes(marks: &Marks, i: usize, len: usize) -> Option<(usize, usize)> {
    let (a, b) = marks.selection?;
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    let from = if a.line < i { 0 } else { a.byte };
    let to = if b.line > i { len } else { b.byte };
    (a.line <= i && i <= b.line).then_some((from.min(len), to.min(len)))
}

/// One visible line, shaped.
struct Row {
    line: usize,
    layout: Rc<TextLayout>,
    colors: Vec<(usize, usize, ColorRole)>,
    number: Option<Rc<TextLayout>>,
}

/// Where things go in one frame (pixels).
struct Geometry {
    column: (f32, f32),
    gutter: f32,
    width: f32,
    height: f32,
    line_h: f32,
    scale: f32,
    rtl: bool,
}

impl Geometry {
    fn pt(&self, px: f32) -> f32 {
        px / self.scale
    }

    /// The ground and the band of the line numbers.
    fn ground(&self, p: &mut Painter<'_>) {
        let ground = p.color(ColorRole::Surface);
        p.clear(ground);
        if self.gutter > 0.0 {
            let gx = if self.rtl {
                self.width - self.gutter
            } else {
                0.0
            };
            let band = p.color(ColorRole::Raised);
            let rect = Rect::new(self.pt(gx), 0.0, self.pt(self.gutter), self.pt(self.height));
            p.fill(rect, None, band);
        }
    }

    /// Selection, text, line number and caret of the `n`-th visible row.
    fn row(&self, p: &mut Painter<'_>, n: usize, row: &Row, marks: &Marks) {
        let top = PAD * self.scale + n as f32 * self.line_h;
        let layout = &row.layout;
        let origin = TextView::line_origin(layout, self.column);
        let selection = marks
            .selection
            .map(|(a, b)| if a <= b { (a, b) } else { (b, a) });
        if let Some((a, b)) = selection {
            if let Some((x0, x1)) = selected_span(layout, row.line, a, b, self.column) {
                let select = p.color(ColorRole::Accent).with_alpha(0.30);
                let rect = Rect::new(
                    self.pt(x0),
                    self.pt(top),
                    self.pt(x1 - x0),
                    self.pt(self.line_h),
                );
                p.fill(rect, None, select);
            }
        }
        let text = p.color(ColorRole::Text);
        let rect = Rect::new(
            self.pt(origin),
            self.pt(top),
            self.pt(layout.width + 2.0),
            self.pt(self.line_h),
        );
        if row.colors.is_empty() {
            p.text(layout, rect, TextAlign::Start, text);
        } else {
            for (role, part) in parts(layout, &row.colors) {
                let color = role.map_or(text, |r| p.color(r));
                p.text(&part, rect, TextAlign::Start, color);
            }
        }
        if let Some(number) = &row.number {
            let nx = if self.rtl {
                self.width - self.gutter + PAD * self.scale
            } else {
                self.gutter - PAD * self.scale - number.width
            };
            let muted = p.color(ColorRole::TextMuted);
            let rect = Rect::new(
                self.pt(nx),
                self.pt(top),
                self.pt(number.width + 2.0),
                self.pt(self.line_h),
            );
            p.text(number, rect, TextAlign::Start, muted);
        }
        if let Some(caret) = marks.caret.filter(|c| c.line == row.line) {
            let x = origin + layout.caret_x(caret.byte.min(layout.text.len()));
            let accent = p.color(ColorRole::Accent);
            p.fill(
                Rect::new(self.pt(x), self.pt(top), CARET_W, self.pt(self.line_h)),
                None,
                accent,
            );
        }
    }
}

/// `layout` taken apart by colour: each part keeps the places of its glyphs, so letters join
/// across a change of colour as they were shaped (`None`: the text colour).
fn parts(
    layout: &TextLayout,
    colors: &[(usize, usize, ColorRole)],
) -> Vec<(Option<ColorRole>, TextLayout)> {
    let mut parts: Vec<(Option<ColorRole>, TextLayout)> = Vec::new();
    for g in &layout.glyphs {
        let at = g.cluster as usize;
        let after = colors.partition_point(|c| c.0 <= at);
        let piece = after.checked_sub(1).and_then(|i| colors.get(i));
        let role = piece.filter(|c| at < c.1).map(|c| c.2);
        let place = parts.iter().position(|p| p.0 == role).unwrap_or_else(|| {
            let mut empty = layout.clone();
            empty.glyphs.clear();
            parts.push((role, empty));
            parts.len() - 1
        });
        parts[place].1.glyphs.push(*g);
    }
    for (_, part) in &mut parts {
        // a line of the editor is one paragraph: one line that owns every glyph
        let all = part.glyphs.len();
        if let Some(line) = part.lines.first_mut() {
            line.glyphs = 0..all;
        }
    }
    parts
}

/// The text as drawn: a tab or another control character shows as one space (same byte
/// length, so offsets stay valid).
fn shown_text(text: &str) -> String {
    // a control character is one byte, the dot two: keep the byte length with a space
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// The selected part of line `i` as pixel edges (whole width for inner lines).
fn selected_span(
    layout: &TextLayout,
    i: usize,
    a: Pos,
    b: Pos,
    column: (f32, f32),
) -> Option<(f32, f32)> {
    if i < a.line || i > b.line {
        return None;
    }
    let origin = TextView::line_origin(layout, column);
    let len = layout.text.len();
    let start = if i == a.line { a.byte.min(len) } else { 0 };
    let end = if i == b.line { b.byte.min(len) } else { len };
    let (mut x0, mut x1) = (origin + layout.caret_x(start), origin + layout.caret_x(end));
    if x0 > x1 {
        std::mem::swap(&mut x0, &mut x1);
    }
    if i != b.line {
        // the line end is selected too: a little more, so an empty line shows it
        x1 += 6.0;
    }
    (x1 > x0).then_some((x0, x1))
}

#[cfg(test)]
mod tests;
