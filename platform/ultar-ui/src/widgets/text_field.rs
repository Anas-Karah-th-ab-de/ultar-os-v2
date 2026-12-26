//! Single-line text input with placeholder, caret and error text.

use super::style::{self, Visual};
use super::{Label, MeasureCx, PaintCx};
use crate::geom::{Point, Rect, Size};
use crate::paint::{layout_directed, PaintEnv, Painter, Resources, TextSpec};
use crate::text::TextAlign;
use crate::tokens::{size, state, typography, ColorRole, InputMode, Radius, Space};
use ultar_i18n::Direction;

/// Default limit of a field's content in bytes.
pub const DEFAULT_MAX_LEN: usize = 4096;

pub(crate) const PAD: Space = Space::S12;
/// The character a hidden password is drawn with.
const MASK: char = '\u{2022}';
/// Height of the label line above a labelled field (boards: a 12-point line of 1.5–1.6 line
/// height, 18–19.2, and its 4-point gap; 24 keeps both languages within a point).
const LABEL_BAND: f32 = Space::S16.points() + Space::S8.points();
const NATURAL_W: f32 = 4.0 * Space::S48.points();
pub(super) const FIELD_TEXT: TextSpec = TextSpec::new(typography::BODY);

/// The paragraph direction of a field's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextDirection {
    /// The direction of the user interface (names, free text).
    #[default]
    Auto,
    /// Always left-to-right: phone numbers, addresses, URLs, e-mail, code. Without it a
    /// phone number typed in an Arabic interface shows its groups in reverse order.
    Ltr,
    /// Always right-to-left.
    Rtl,
}

impl TextDirection {
    /// The paragraph direction in a user interface of direction `ui`.
    pub fn resolve(self, ui: Direction) -> Direction {
        match self {
            TextDirection::Auto => ui,
            TextDirection::Ltr => Direction::Ltr,
            TextDirection::Rtl => Direction::Rtl,
        }
    }
}

/// A text field.
#[derive(Clone, PartialEq, Eq)]
pub struct TextField {
    /// Accessible name (catalog key).
    pub name: Label,
    /// Hint shown while the field is empty.
    pub placeholder: Option<Label>,
    /// Paragraph direction of the content.
    pub direction: TextDirection,
    /// `true` for a search field: search icon at the start, clear button at the end.
    pub(crate) search: bool,
    /// `true` for a password field: the content is shown as dots.
    pub(crate) password: bool,
    /// `true` while the password is shown (its button held or toggled by keyboard).
    pub(crate) revealed: bool,
    /// `true` while the keyboard is on the end button of a password field (a Tab stop of
    /// its own, inside the field's focus).
    pub(crate) eye_focused: bool,
    /// `true` when the name is shown above the field.
    pub(crate) show_label: bool,
    /// `true` when the show-password control is a separate button beside the field
    /// (boards: installer passphrase); the field then has no button of its own.
    pub(crate) reveal_outside: bool,
    /// `true` while the password is shown by that separate button (a toggle).
    pub(crate) shown: bool,
    /// `true` when the field's own show button stands beside its box ([`TextField::eye_beside`]).
    pub(crate) beside: bool,
    /// Action button inside the field at its end edge (icon, accessible name); a click on it
    /// reports `Activated` for the field (boards: the backspace of the phone number field).
    pub(crate) end_action: Option<(crate::icon::IconId, Label)>,
    /// The field box fills the height its node is given (see [`TextField::fill_height`]).
    pub(crate) fill: bool,
    text: String,
    caret: usize,
    max_len: usize,
    /// The other end of the selection (byte offset); `None`: nothing selected.
    anchor: Option<usize>,
    /// Earlier contents and carets for Ctrl+Z (at most [`UNDO_STEPS`]; empty for passwords).
    history: Vec<(String, usize)>,
}

/// Steps Ctrl+Z goes back.
pub const UNDO_STEPS: usize = 32;

/// The content of a password field never reaches `Debug` output (logs, panics).
impl std::fmt::Debug for TextField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text: &dyn std::fmt::Debug = if self.password {
            &"<hidden>"
        } else {
            &self.text
        };
        f.debug_struct("TextField")
            .field("name", &self.name)
            .field("placeholder", &self.placeholder)
            .field("direction", &self.direction)
            .field("search", &self.search)
            .field("password", &self.password)
            .field("revealed", &self.revealed)
            .field("show_label", &self.show_label)
            .field("text", text)
            .field("caret", &self.caret)
            .field("max_len", &self.max_len)
            .finish()
    }
}

/// Characters a single-line field accepts: no control characters, no line or paragraph
/// separators (they would start a second line), no BiDi controls.
fn allowed(ch: char) -> bool {
    !ch.is_control() && !matches!(ch, '\u{2028}' | '\u{2029}') && !crate::text::is_bidi_control(ch)
}

impl TextField {
    /// An empty field.
    pub fn new(name: Label) -> TextField {
        TextField {
            name,
            placeholder: None,
            direction: TextDirection::Auto,
            search: false,
            password: false,
            revealed: false,
            eye_focused: false,
            show_label: false,
            reveal_outside: false,
            shown: false,
            beside: false,
            end_action: None,
            fill: false,
            text: String::new(),
            caret: 0,
            max_len: DEFAULT_MAX_LEN,
            anchor: None,
            history: Vec::new(),
        }
    }

    /// The same field with an action button inside it at the end edge: a 32-point target
    /// showing `icon`, named `name`; a click on it reports [`crate::event::ActionKind::Activated`]
    /// for the field (Enter still reports `Submitted`). Not for search or password fields.
    pub fn end_action(mut self, icon: crate::icon::IconId, name: Label) -> TextField {
        self.end_action = Some((icon, name));
        self
    }

    /// The same field whose box fills the height its node is given (boards: the 48-point
    /// phone number field); without it the box is one target high.
    pub fn fill_height(mut self) -> TextField {
        self.fill = true;
        self
    }

    /// The same field with a placeholder.
    pub fn placeholder(mut self, placeholder: Label) -> TextField {
        self.placeholder = Some(placeholder);
        self
    }

    /// A password field: dots instead of the characters, a button at the end that shows the
    /// password while it is held, content always left-to-right, no value for screen readers.
    ///
    /// The password's bytes are kept in one buffer reserved up front and overwritten with
    /// zeros when they are replaced, deleted or the field goes, so that no copy of a typed
    /// password stays behind in freed memory (lock screen, DESKTOP-SPEC §5.3).
    pub fn password(name: Label) -> TextField {
        let mut field = TextField::new(name);
        field.password = true;
        field.direction = TextDirection::Ltr;
        field.text = String::with_capacity(field.max_len);
        field
    }

    /// `true` for a password field.
    pub fn is_password(&self) -> bool {
        self.password
    }

    /// `true` while the password is shown (held, or toggled from outside).
    pub fn is_revealed(&self) -> bool {
        self.revealed || self.shown
    }

    /// The text as drawn: the content, or one dot per character of a hidden password.
    pub(crate) fn display(&self) -> std::borrow::Cow<'_, str> {
        if self.masked() {
            std::borrow::Cow::Owned(MASK.to_string().repeat(self.text.chars().count()))
        } else {
            std::borrow::Cow::Borrowed(&self.text)
        }
    }

    /// A byte offset of the content as an offset of the drawn text.
    fn to_display(&self, byte: usize) -> usize {
        if self.masked() {
            self.text[..byte.min(self.text.len())].chars().count() * MASK.len_utf8()
        } else {
            byte
        }
    }

    /// A byte offset of the drawn text as an offset of the content.
    fn byte_from_display(&self, byte: usize) -> usize {
        if self.masked() {
            let chars = byte / MASK.len_utf8();
            self.text
                .char_indices()
                .nth(chars)
                .map_or(self.text.len(), |(i, _)| i)
        } else {
            byte
        }
    }

    /// The same field with a fixed paragraph direction for its content.
    pub fn direction(mut self, direction: TextDirection) -> TextField {
        self.direction = direction;
        self
    }

    /// The same field with a content limit in bytes.
    pub fn max_len(mut self, max_len: usize) -> TextField {
        self.max_len = max_len;
        let text = std::mem::take(&mut self.text);
        if self.password {
            self.text = String::with_capacity(max_len);
        }
        self.set_text(&text);
        self
    }

    /// The same field with initial content.
    pub fn text(mut self, text: &str) -> TextField {
        self.set_text(text);
        self
    }

    /// The content.
    pub fn content(&self) -> &str {
        &self.text
    }

    /// The caret position as a byte offset (always on a character boundary).
    pub fn caret(&self) -> usize {
        self.caret
    }

    /// Replaces the content (control characters dropped, cut at the limit); caret at the end.
    pub fn set_text(&mut self, text: &str) {
        self.anchor = None;
        self.forget_history();
        self.zero_all();
        self.text.clear();
        for ch in text.chars().filter(|c| allowed(*c)) {
            if self.text.len() + ch.len_utf8() > self.max_len {
                break;
            }
            self.text.push(ch);
        }
        self.caret = self.text.len();
    }

    /// Inserts a character at the caret. Returns `false` when it was refused (control
    /// character or limit reached).
    pub fn insert(&mut self, ch: char) -> bool {
        let selected = self.selection().map_or(0, |(a, b)| b - a);
        if !allowed(ch) || self.text.len() - selected + ch.len_utf8() > self.max_len {
            return false;
        }
        self.remember();
        self.delete_selection_now();
        self.text.insert(self.caret, ch);
        self.caret += ch.len_utf8();
        true
    }

    fn previous_boundary(&self) -> Option<usize> {
        self.text[..self.caret]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
    }

    fn next_boundary(&self) -> Option<usize> {
        self.text[self.caret..]
            .chars()
            .next()
            .map(|c| self.caret + c.len_utf8())
    }

    /// Deletes the character before the caret; `false` at the beginning.
    pub fn backspace(&mut self) -> bool {
        if self.selection().is_some() {
            self.remember();
            return self.delete_selection_now();
        }
        if self.previous_boundary().is_some() {
            self.remember();
        }
        match self.previous_boundary() {
            Some(start) => {
                let removed = self.caret - start;
                self.text.replace_range(start..self.caret, "");
                self.scrub_tail(removed);
                self.caret = start;
                true
            }
            None => false,
        }
    }

    /// Deletes the character after the caret; `false` at the end.
    pub fn delete(&mut self) -> bool {
        if self.selection().is_some() {
            self.remember();
            return self.delete_selection_now();
        }
        if self.next_boundary().is_some() {
            self.remember();
        }
        match self.next_boundary() {
            Some(end) => {
                let removed = end - self.caret;
                self.text.replace_range(self.caret..end, "");
                self.scrub_tail(removed);
                true
            }
            None => false,
        }
    }

    /// Moves the caret one character forward (towards the end of the text) or backward;
    /// `false` when it cannot move.
    pub fn move_caret(&mut self, forward: bool) -> bool {
        self.anchor = None;
        let target = if forward {
            self.next_boundary()
        } else {
            self.previous_boundary()
        };
        match target {
            Some(position) => {
                self.caret = position;
                true
            }
            None => false,
        }
    }

    /// Moves the caret one character towards the physical right (`right`) or left, as the
    /// text is displayed in a paragraph of base direction `base_rtl`: over a left-to-right
    /// character "right" is forward, over a right-to-left character it is backward. At a
    /// place where neither neighbour lies on the wanted side (the end of a run against the
    /// base direction) the caret moves logically, as seen from the base direction.
    pub fn move_caret_visual(&mut self, right: bool, base_rtl: bool) -> bool {
        let base = if base_rtl {
            unicode_bidi::Level::rtl()
        } else {
            unicode_bidi::Level::ltr()
        };
        let bidi = unicode_bidi::BidiInfo::new(&self.text, Some(base));
        let rtl_at = |byte: usize| bidi.levels.get(byte).map(|level| level.is_rtl());
        let next_rtl = if self.caret < self.text.len() {
            rtl_at(self.caret)
        } else {
            None
        };
        let previous_rtl = self.previous_boundary().and_then(rtl_at);
        // Crossing the next character moves right when it is left-to-right; crossing the
        // previous one moves right when it is right-to-left.
        let forward = match (next_rtl, previous_rtl) {
            (Some(next), _) if next != right => true,
            (_, Some(previous)) if previous == right => false,
            _ => right != base_rtl,
        };
        self.move_caret(forward)
    }

    /// Puts the caret at `byte` (moved back to a character boundary, clamped to the content).
    pub fn set_caret(&mut self, byte: usize) {
        self.anchor = None;
        let mut at = byte.min(self.text.len());
        while !self.text.is_char_boundary(at) {
            at -= 1;
        }
        self.caret = at;
    }

    /// The selected range as byte offsets `(start, end)`, `None` when nothing is selected.
    pub fn selection(&self) -> Option<(usize, usize)> {
        let anchor = self.anchor?.min(self.text.len());
        (anchor != self.caret).then(|| (anchor.min(self.caret), anchor.max(self.caret)))
    }

    /// Ctrl+A: selects the whole content (caret at the end).
    pub fn select_all(&mut self) -> bool {
        if self.text.is_empty() {
            return false;
        }
        self.anchor = Some(0);
        self.caret = self.text.len();
        true
    }

    /// The selected text for Ctrl+C / Ctrl+X; never for a password field (nothing leaves it).
    pub fn selected_text(&self) -> Option<&str> {
        if self.password {
            return None;
        }
        self.selection().map(|(a, b)| &self.text[a..b])
    }

    /// Ctrl+X: the selected text, removed from the field (`None` for passwords or no selection).
    pub fn cut(&mut self) -> Option<String> {
        let text = self.selected_text()?.to_owned();
        self.remember();
        self.delete_selection_now();
        Some(text)
    }

    /// Ctrl+V: inserts `text` at the caret in place of the selection (control characters and
    /// line breaks dropped, cut at the length limit). `false` when nothing was inserted.
    pub fn paste(&mut self, text: &str) -> bool {
        let clean: Vec<char> = text.chars().filter(|c| allowed(*c)).collect();
        if clean.is_empty() {
            return false;
        }
        self.remember();
        self.delete_selection_now();
        let mut inserted = false;
        for ch in clean {
            if self.text.len() + ch.len_utf8() > self.max_len {
                break;
            }
            self.text.insert(self.caret, ch);
            self.caret += ch.len_utf8();
            inserted = true;
        }
        inserted
    }

    /// Ctrl+Z: back to the content before the last change; `false` when there is none.
    pub fn undo(&mut self) -> bool {
        let Some((text, caret)) = self.history.pop() else {
            return false;
        };
        self.zero_all();
        self.text = text;
        self.caret = caret.min(self.text.len());
        self.anchor = None;
        true
    }

    /// Keeps the content for Ctrl+Z (never for a password: no copy of a secret is kept).
    fn remember(&mut self) {
        if self.password {
            return;
        }
        if self.history.len() >= UNDO_STEPS {
            self.history.remove(0);
        }
        self.history.push((self.text.clone(), self.caret));
    }

    fn forget_history(&mut self) {
        self.history.clear();
    }

    /// Removes the selected range (no history step); `false` when nothing was selected.
    fn delete_selection_now(&mut self) -> bool {
        let Some((a, b)) = self.selection() else {
            self.anchor = None;
            return false;
        };
        self.text.replace_range(a..b, "");
        self.scrub_tail(b - a);
        self.caret = a;
        self.anchor = None;
        true
    }

    /// The field part of the node: below its visible label (if shown), above the error.
    pub(crate) fn field(&self, rect: Rect, mode: InputMode) -> Rect {
        let top = if self.show_label { LABEL_BAND } else { 0.0 };
        let room = (rect.h - top).max(0.0);
        let h = if self.fill {
            room
        } else {
            mode.min_target().min(room)
        };
        Rect::new(rect.x, rect.y + top, rect.w, h)
    }

    /// The same field with its name shown above it (boards: label 12 / 500).
    pub fn labelled(mut self) -> TextField {
        self.show_label = true;
        self
    }

    /// Left end of the text line so that the caret stays inside `inner`.
    fn line_left(width: f32, caret_x: f32, inner: Rect, direction: Direction) -> f32 {
        if direction.is_rtl() {
            let left = inner.right() - width;
            left + (inner.x - (left + caret_x)).max(0.0)
        } else {
            inner.x - (caret_x - inner.w).max(0.0)
        }
    }

    /// The caret position (byte offset) for a pointer at `pos`.
    pub(crate) fn caret_at(
        &self,
        res: &mut Resources,
        env: &PaintEnv,
        rect: Rect,
        (mode, busy): (InputMode, bool),
        pos: Point,
    ) -> usize {
        let inner = self.text_area_busy(self.field(rect, mode), env.direction, busy);
        let base = self.direction.resolve(env.direction);
        let shown = self.display();
        let layout = layout_directed(res, env, &shown, FIELD_TEXT, None, base);
        let (width, caret_x) = (
            layout.width / env.scale,
            layout.caret_x(self.to_display(self.caret)) / env.scale,
        );
        let left = TextField::line_left(width, caret_x, inner, base);
        self.byte_from_display(layout.index_at_x((pos.x - left) * env.scale))
    }

    pub(crate) fn measure(
        &self,
        cx: &mut MeasureCx<'_>,
        avail: f32,
        error: Option<&Label>,
    ) -> Size {
        let width = NATURAL_W.min(avail);
        let label = if self.show_label { LABEL_BAND } else { 0.0 };
        Size::new(
            width,
            label + cx.mode.min_target() + style::error_height(cx, error, width),
        )
    }

    /// Paints the field; `has_focus` shows the caret (also for pointer focus).
    pub(crate) fn paint(
        &self,
        p: &mut Painter<'_>,
        cx: &PaintCx<'_>,
        rect: Rect,
        v: &Visual,
        has_focus: bool,
        error: Option<&Label>,
    ) {
        let previous = p.set_opacity(v.opacity());
        let field = self.field(rect, cx.mode);
        let frame = self.frame(field, p.env().direction);
        let bg = if v.hovered && !has_focus {
            ColorRole::Hover
        } else {
            ColorRole::Raised
        };
        let bg = p.color(bg);
        p.fill(frame, Some(Radius::Control), bg);
        // Boards: an error and the field being typed into (pressed, or focused by the
        // pointer) have a 2-point edge in `danger` / `text`; keyboard focus keeps the
        // `control_border` edge and adds the blue focus ring (gold is never a focus colour).
        let typing = v.pressed || (has_focus && !v.focused);
        let (border, width) = match (v.error, typing) {
            (true, _) => (ColorRole::Danger, 2.0 * p.hairline()),
            (false, true) => (ColorRole::Text, 2.0 * p.hairline()),
            (false, false) => (ColorRole::ControlBorder, p.hairline()),
        };
        let border = p.color(border);
        p.stroke(frame, Some(Radius::Control), width, border);
        self.paint_search_parts(p, field);
        if v.loading {
            // Boards: a progress ring in `text_muted` at the start of the field.
            let ring = self.busy_slot(field, p.env().direction);
            let muted = p.color(ColorRole::TextMuted);
            p.spinner(ring, cx.spin, muted);
        }
        if self.show_label {
            let band = Rect::new(rect.x, rect.y, rect.w, LABEL_BAND - Space::S4.points());
            // Boards: the label above a field in `text`, 12/500.
            let color = p.color(ColorRole::Text);
            let spec = style::SMALL_TEXT.weight(crate::text::Weight::Medium);
            style::draw_label(p, cx, &self.name, spec, band, TextAlign::Start, color);
        }
        let inner = self.text_area_busy(field, p.env().direction, v.loading);
        self.paint_content(p, cx, inner, has_focus);
        style::paint_error(p, cx, error, rect, field.bottom() - rect.y);
        if v.focused {
            match self.end_button_rect(field, p.env().direction) {
                Some(eye) if self.eye_focused => style::focus_ring(p, eye, Radius::Control),
                _ => style::focus_ring(p, frame, Radius::Card),
            }
        }
        p.set_opacity(previous);
    }

    fn paint_content(&self, p: &mut Painter<'_>, cx: &PaintCx<'_>, inner: Rect, has_focus: bool) {
        let base = self.direction.resolve(p.env().direction);
        let scale = p.env().scale;
        let shown = self.display();
        let layout = p.layout_directed(&shown, FIELD_TEXT, None, base);
        let caret = self.to_display(self.caret);
        let (width, caret_x) = (layout.width / scale, layout.caret_x(caret) / scale);
        let left = TextField::line_left(width, caret_x, inner, base);
        let saved = p.clip(inner);
        if self.text.is_empty() {
            if let Some(placeholder) = &self.placeholder {
                let muted = p.color(ColorRole::TextMuted);
                style::draw_label(
                    p,
                    cx,
                    placeholder,
                    style::CONTROL_TEXT,
                    inner,
                    TextAlign::Start,
                    muted,
                );
            }
        } else {
            if let Some((a, b)) = self.selection() {
                // The selected run, behind the text (accent at a third, as the boards' selection).
                let (xa, xb) = (
                    layout.caret_x(self.to_display(a)) / scale,
                    layout.caret_x(self.to_display(b)) / scale,
                );
                let reach = layout.height / scale / 2.0;
                let middle = inner.y + inner.h / 2.0;
                let band = Rect::new(
                    left + xa.min(xb),
                    middle - reach,
                    (xa - xb).abs(),
                    reach * 2.0,
                );
                let before = p.set_opacity(state::SELECTION_OPACITY);
                let accent = p.color(ColorRole::Accent);
                p.fill(band, None, accent);
                p.set_opacity(before);
            }
            let color = p.color(ColorRole::Text);
            p.text(
                &layout,
                Rect::new(left, inner.y, width, inner.h),
                TextAlign::Start,
                color,
            );
        }
        p.restore_clip(saved);
        if has_focus {
            let x = left + caret_x;
            let reach = layout.height / scale / 2.0;
            let middle = inner.y + inner.h / 2.0;
            let color = p.color(ColorRole::Text);
            p.line(
                Point::new(x, middle - reach),
                Point::new(x, middle + reach),
                size::STROKE,
                color,
            );
        }
    }
}

mod secret;
#[cfg(test)]
mod tests;
