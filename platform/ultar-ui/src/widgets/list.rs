//! List and list item: rows the user picks from (navigation, files, results).
//!
//! Every item is a node (with its own trailing control, tooltip and context menu), so a
//! list is meant for up to a few hundred rows; `MAX_NODES` bounds a tree. Long data –
//! a folder of thousands of files, a log, search results – belongs in a [`super::Table`]:
//! its rows are data, one node for the whole table, only the visible rows are painted, and
//! `Ui::set_table_rows` replaces them in place.

use super::style::{self, Visual};
use super::{Label, MeasureCx, PaintCx};
use crate::geom::{Rect, Size};
use crate::icon::{IconId, QuarterTurns};
use crate::layout::Flex;
use crate::paint::PaintEnv;
use crate::paint::{Painter, TextSpec};
use crate::text::{Overflow, TextAlign, Weight};
use crate::tokens::{size, state, typography, ColorRole, Radius, Space, TypeSize};

/// A list: a column of [`ListItem`]s. When `selectable`, activating an item selects it
/// (and only it) and the list emits `Selected(index)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    /// Layout of the items (a column).
    pub flex: Flex,
    /// Accessible name (catalog key).
    pub name: Option<Label>,
    /// `true` when exactly one item at a time is the selected one.
    pub selectable: bool,
    /// `true` for the navigation list of a sidebar: compact items (one line, the target
    /// height, rounded), announced as navigation.
    pub navigation: bool,
    /// `true` when several items can be selected (Ctrl toggles, Shift extends).
    pub multi: bool,
    /// Where a Shift range starts (index among the items).
    pub(crate) anchor: Option<usize>,
}

impl List {
    /// A list whose items only emit `Activated`.
    pub fn new() -> List {
        List {
            flex: Flex::column(),
            name: None,
            selectable: false,
            navigation: false,
            multi: false,
            anchor: None,
        }
    }

    /// A sidebar: a selectable navigation list with compact items and a gap between them.
    pub fn navigation() -> List {
        List {
            flex: Flex::column().gap(Space::S4),
            selectable: true,
            navigation: true,
            ..List::new()
        }
    }

    /// The same list with single selection.
    pub fn selectable(mut self) -> List {
        self.selectable = true;
        self
    }

    /// The same list with multi-selection: a click selects one item, Ctrl with a click or
    /// Space toggles an item, Shift with a click or an arrow selects a range.
    pub fn multi(mut self) -> List {
        self.selectable = true;
        self.multi = true;
        self
    }

    /// The same list with an accessible name.
    pub fn name(mut self, name: Label) -> List {
        self.name = Some(name);
        self
    }
}

impl Default for List {
    fn default() -> List {
        List::new()
    }
}

/// A list item: optional leading icon, label, optional sublabel and at most one child, the
/// trailing control (a switch, a badge, an icon button).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    /// The label (also the accessible name).
    pub label: Label,
    /// Second line under the label.
    pub sublabel: Option<Label>,
    /// Icon before the label.
    pub icon: Option<IconId>,
    /// `true` for the selected item of its list.
    pub selected: bool,
    /// Draw a separator line under the item.
    pub separator: bool,
    /// Show a forward arrow at the end: activating the item opens a page of its own.
    pub chevron: bool,
    /// Draw the item as a tile of a grid (a file or a desktop icon): the icon in a box above
    /// the label ([`ListItem::tile`]).
    pub tile: bool,
    /// A picture shown in the tile's box instead of the icon.
    pub thumbnail: Option<super::Preview>,
    /// The icon is an app's sign: drawn as its app symbol (group colour, white sign) of a
    /// pointer target's size ([`ListItem::app`]).
    pub app: bool,
    /// The second line goes on below instead of ending in "…" ([`ListItem::whole`]).
    pub whole: bool,
    /// Words in a column of their own before the label ([`ListItem::lead`]).
    pub lead: Option<Label>,
}

const PAD_INLINE: Space = Space::S16;
const PAD_BLOCK: Space = Space::S8;
const GAP: Space = Space::S12;
const MIN_HEIGHT: f32 = Space::S48.points();
/// Inline padding of a navigation item (boards: 0 / 12).
const NAV_PAD: Space = Space::S12;
/// Width of the column of [`ListItem::lead`] (board Calendar: 104), and its words: they break
/// where they are wider.
const LEAD: f32 = 26.0 * Space::S4.points();
const LEAD_TEXT: TextSpec = TextSpec::new(typography::BODY).overflow(Overflow::Wrap);
/// The second line: one line, cut with an ellipsis.
const SUBLABEL: TextSpec = TextSpec::new(TypeSize::S13).overflow(Overflow::Ellipsis);
const MARK: Space = Space::S4;
const ITEM_LABEL: TextSpec = TextSpec::new(typography::BODY).overflow(Overflow::Ellipsis);

impl ListItem {
    /// An item with a label.
    pub fn new(label: Label) -> ListItem {
        ListItem {
            label,
            sublabel: None,
            icon: None,
            selected: false,
            separator: false,
            chevron: false,
            tile: false,
            thumbnail: None,
            app: false,
            whole: false,
            lead: None,
        }
    }

    /// The same item with `lead` in a column before the label, the same width in every item of
    /// its list: when something takes place (board Calendar). A screen reader reads the label;
    /// words that must be heard belong into its name.
    pub fn lead(mut self, lead: Label) -> ListItem {
        self.lead = Some(lead);
        self
    }

    /// The same item with all of its second line: where that is longer than the place beside the
    /// icon and the control, it goes on below and the item grows. Its text is shaped to know the
    /// height: for short lists, not for thousands of items.
    pub fn whole(mut self) -> ListItem {
        self.whole = true;
        self
    }

    /// The same item with an app's symbol before the label (store, app lists; plan §3.2).
    pub fn app(mut self, sign: IconId) -> ListItem {
        self.icon = Some(sign);
        self.app = true;
        self
    }

    /// The same item with a forward arrow at the end (it opens a page of its own; boards:
    /// `forward`, 16, mirrored in right-to-left layouts).
    pub fn chevron(mut self) -> ListItem {
        self.chevron = true;
        self
    }

    /// The same item with a second line.
    pub fn sublabel(mut self, sublabel: Label) -> ListItem {
        self.sublabel = Some(sublabel);
        self
    }

    /// The same item with a leading icon.
    pub fn icon(mut self, icon: IconId) -> ListItem {
        self.icon = Some(icon);
        self
    }

    /// The same item marked as the selected one.
    pub fn selected(mut self) -> ListItem {
        self.selected = true;
        self
    }

    /// The same item with a separator line under it.
    pub fn separator(mut self) -> ListItem {
        self.separator = true;
        self
    }

    fn label_spec(&self) -> TextSpec {
        ITEM_LABEL.weight(if self.selected {
            Weight::Semibold
        } else {
            Weight::Medium
        })
    }

    fn second_spec(&self) -> TextSpec {
        if self.whole {
            SUBLABEL.overflow(Overflow::Wrap)
        } else {
            SUBLABEL
        }
    }

    /// Height of the second line of an item `avail` wide with a control `control` wide: one line,
    /// or with [`ListItem::whole`] as many as it takes.
    fn second_height(&self, cx: &mut MeasureCx<'_>, avail: f32, control: f32) -> f32 {
        let one = line_box(cx.env, TypeSize::S13);
        let Some(second) = self.sublabel.as_ref().filter(|_| self.whole) else {
            return one;
        };
        let beside = |part: f32| if part > 0.0 { part + GAP.points() } else { 0.0 };
        let icon = match (self.icon, self.app) {
            (None, _) => 0.0,
            (Some(_), true) => size::TARGET_POINTER_MIN,
            (Some(_), false) => size::ICON,
        };
        let end = if self.chevron { size::ICON_SMALL } else { 0.0 };
        let lead = if self.lead.is_some() { LEAD } else { 0.0 };
        let taken = 2.0 * PAD_INLINE.points() + beside(icon) + beside(lead);
        let taken = taken + beside(end) + beside(control);
        let room = (avail - taken).max(1.0);
        cx.text_size(second, self.second_spec(), Some(room))
            .h
            .max(one)
    }

    /// Size of an item. No text is shaped: label and sublabel are one line each (cut with
    /// an ellipsis), so the height follows from the type tokens alone and a list of
    /// thousands of items is laid out without shaping a single label (but [`ListItem::whole`]).
    pub(crate) fn measure(
        &self,
        cx: &mut MeasureCx<'_>,
        avail: f32,
        control: Size,
        (nav, has_error): (bool, bool),
    ) -> Size {
        if self.tile {
            return self.measure_tile(cx);
        }
        let target = cx.mode.min_target();
        let two_lines = self.sublabel.is_some() || has_error;
        if nav {
            // One line: a target high (sidebar). Two lines: a full row (boards: 56).
            let row = if two_lines { size::ROW_MIN } else { 0.0 };
            return Size::new(avail, target.max(control.h).max(row));
        }
        let mut text = line_box(cx.env, typography::BODY);
        if two_lines {
            text += self.second_height(cx, avail, control.w);
        }
        if let Some(lead) = &self.lead {
            text = text.max(cx.text_size(lead, LEAD_TEXT, Some(LEAD)).h);
        }
        let symbol = if self.app {
            size::TARGET_POINTER_MIN
        } else {
            0.0
        };
        let content = text.max(control.h).max(symbol) + 2.0 * PAD_BLOCK.points();
        Size::new(avail, content.max(MIN_HEIGHT).max(target))
    }

    /// The width this item of a navigation list needs to show its label in full beside a control
    /// `control` points wide (0: none).
    pub(crate) fn natural_width(&self, cx: &mut MeasureCx<'_>, control: f32) -> f32 {
        let beside = |part: f32| if part > 0.0 { part + GAP.points() } else { 0.0 };
        let icon = match (self.icon, self.app) {
            (None, _) => 0.0,
            (Some(_), true) => size::TARGET_POINTER_MIN,
            (Some(_), false) => size::ICON_SMALL,
        };
        let end = if self.chevron { size::ICON_SMALL } else { 0.0 };
        let label = cx.text_size(&self.label, ITEM_LABEL.weight(Weight::Semibold), None);
        2.0 * NAV_PAD.points() + beside(icon) + label.w + beside(end) + beside(control)
    }

    /// Logical placement of the trailing control inside an item of `size`: at its end, before
    /// the forward arrow of an item that has one.
    pub(crate) fn control_offset(&self, size: Size, control: Size) -> (f32, f32) {
        let arrow = if self.chevron {
            size::ICON_SMALL + GAP.points()
        } else {
            0.0
        };
        (
            size.w - PAD_INLINE.points() - arrow - control.w,
            (size.h - control.h) / 2.0,
        )
    }

    /// Label and second line; an error message takes the place of the sublabel.
    fn paint_texts(
        &self,
        p: &mut Painter<'_>,
        cx: &PaintCx<'_>,
        inner: Rect,
        error: Option<&Label>,
    ) {
        let scale = p.env().scale;
        let text = self.label.resolve(cx.tr);
        let label = p.layout(&text, self.label_spec(), Some(inner.w));
        let label_h = label.height / scale;
        let second = error.or(self.sublabel.as_ref());
        let sub = second.map(|s| {
            let text = s.resolve(cx.tr);
            p.layout(&text, self.second_spec(), Some(inner.w))
        });
        let sub_h = sub.as_ref().map_or(0.0, |l| l.height / scale);
        let top = inner.y + (inner.h - label_h - sub_h) / 2.0;
        let color = p.color(ColorRole::Text);
        let area = Rect::new(inner.x, top, inner.w, label_h);
        p.text(&label, area, TextAlign::Start, color);
        if let Some(sub) = sub {
            let muted = p.color(if error.is_some() {
                ColorRole::Danger
            } else {
                ColorRole::TextMuted
            });
            let area = Rect::new(inner.x, top + label_h, inner.w, sub_h);
            p.text(&sub, area, TextAlign::Start, muted);
        }
    }

    /// The state background and the selection mark.
    fn paint_background(&self, p: &mut Painter<'_>, rect: Rect, v: &Visual, nav: bool) {
        if v.pressed || v.hovered || self.selected {
            // Rounded and inside the border: the first and last item never cover the
            // rounded corner of the card around the list.
            // Boards (`navitem`): the open page of a sidebar is drawn in `hover`.
            // (hovered or pressed it goes one step further, to `line`).
            let role = if nav && self.selected {
                if v.pressed || v.hovered {
                    ColorRole::Line
                } else {
                    ColorRole::Hover
                }
            } else {
                style::neutral_background(v)
            };
            let bg = p.color(role);
            let area = if nav {
                rect
            } else {
                rect.inflate(-p.hairline())
            };
            p.fill(area, Some(Radius::Control), bg);
        }
        if self.selected {
            // Selection is a bar at the start edge and a heavier label, not colour alone
            // (boards: `accent_text`, 4 × 16, centred). "Ultar Klar" (plan §3.4): a sidebar
            // marks its open page the same way – the fill plus the gold bar at the start edge.
            let accent = p.color(ColorRole::AccentText);
            let mut edge = rect;
            let bar = style::take_start(&mut edge, MARK.points(), p.env().direction);
            let bar = style::centered(bar, Size::new(MARK.points(), size::ICON_SMALL));
            p.fill(bar, Some(Radius::Round), accent);
        }
    }

    pub(crate) fn paint(
        &self,
        p: &mut Painter<'_>,
        cx: &PaintCx<'_>,
        rect: Rect,
        v: &Visual,
        (control, nav, error): (f32, bool, Option<&Label>),
    ) {
        if self.tile {
            return self.paint_tile(p, cx, rect, v);
        }
        let previous = p.set_opacity(v.opacity());
        let direction = p.env().direction;
        self.paint_background(p, rect, v, nav);
        let pad = if nav { NAV_PAD } else { PAD_INLINE };
        let mut inner = style::inset_inline(rect, pad);
        self.paint_end_mark(p, cx, &mut inner, v, error.is_some());
        let control = if v.loading && !self.chevron {
            control.max(size::ICON_SMALL)
        } else {
            control
        };
        if control > 0.0 {
            style::take_end(&mut inner, control + GAP.points(), direction);
        }
        self.paint_start(p, cx, &mut inner, nav);
        self.paint_texts(p, cx, inner, error);
        if v.focused {
            if nav {
                // Boards: the ring 2 points outside the item (the gap between items).
                style::focus_ring(p, rect, Radius::Card);
            } else {
                // Inside the item: rows touch each other and a scroller may clip the list.
                let ring = p.color(state::FOCUS_RING);
                p.stroke(rect, Some(Radius::Control), size::FOCUS_RING, ring);
            }
        }
        p.set_opacity(previous);
    }

    /// What stands before the label: the icon or the app's symbol, then the words of
    /// [`ListItem::lead`]; `inner` loses their places.
    fn paint_start(&self, p: &mut Painter<'_>, cx: &PaintCx<'_>, inner: &mut Rect, nav: bool) {
        let direction = p.env().direction;
        if let (Some(icon), true) = (self.icon, self.app) {
            let edge = size::TARGET_POINTER_MIN;
            let slot = style::take_start(inner, edge, direction);
            style::take_start(inner, GAP.points(), direction);
            let square = style::centered(slot, Size::new(edge, edge));
            super::app_symbol::paint(p, square, icon);
        } else if let Some(icon) = self.icon {
            // A sidebar or page list shows the small icon (boards: 16), other lists 24.
            let edge = if nav { size::ICON_SMALL } else { size::ICON };
            let slot = style::take_start(inner, edge, direction);
            style::take_start(inner, GAP.points(), direction);
            let role = if self.selected {
                ColorRole::AccentText
            } else {
                ColorRole::TextMuted
            };
            let color = p.color(role);
            p.icon(icon, slot, edge, QuarterTurns::None, color);
        }
        if let Some(lead) = &self.lead {
            let slot = style::take_start(inner, LEAD, direction);
            style::take_start(inner, GAP.points(), direction);
            let words = p.layout(&lead.resolve(cx.tr), LEAD_TEXT, Some(slot.w));
            let high = words.height / p.env().scale;
            let muted = p.color(ColorRole::TextMuted);
            let area = style::centered(slot, Size::new(slot.w, high));
            p.text(&words, area, TextAlign::Start, muted);
        }
    }

    /// The forward arrow of an item that opens a page, or the progress ring of a loading
    /// item, at the end of `inner` (which loses that slot).
    fn paint_end_mark(
        &self,
        p: &mut Painter<'_>,
        cx: &PaintCx<'_>,
        inner: &mut Rect,
        v: &Visual,
        failed: bool,
    ) {
        let direction = p.env().direction;
        if self.chevron {
            let slot = style::take_end(inner, size::ICON_SMALL, direction);
            style::take_end(inner, GAP.points(), direction);
            let color = p.color(ColorRole::Text);
            if failed {
                // Boards: the error icon in `danger` takes the arrow's place.
                let danger = p.color(ColorRole::Danger);
                p.icon(
                    IconId::Error,
                    slot,
                    size::ICON_SMALL,
                    QuarterTurns::None,
                    danger,
                );
            } else if v.loading {
                let ring = style::centered(slot, Size::new(size::ICON_SMALL, size::ICON_SMALL));
                p.spinner(ring, cx.spin, color);
            } else {
                let turns = QuarterTurns::None;
                p.icon(IconId::Forward, slot, size::ICON_SMALL, turns, color);
            }
        } else if v.loading {
            // The ring takes the place of the trailing control (room kept by the caller).
            let mut end = *inner;
            let slot = style::take_end(&mut end, size::ICON_SMALL, direction);
            let ring = style::centered(slot, Size::new(size::ICON_SMALL, size::ICON_SMALL));
            let muted = p.color(ColorRole::TextMuted);
            p.spinner(ring, cx.spin, muted);
        }
    }

    /// The separator under the item: part of the list, not of the item, so it keeps full
    /// strength under a disabled item.
    pub(crate) fn paint_separator(&self, p: &mut Painter<'_>, rect: Rect, nav: bool) {
        if self.separator && !nav {
            let (line, hairline) = (p.color(ColorRole::Line), p.hairline());
            let y = rect.bottom() - hairline;
            p.fill(Rect::new(rect.x, y, rect.w, hairline), None, line);
        }
    }
}

/// Height of one line of `size` text in logical points, from the type tokens alone (the
/// language decides the line height).
pub(crate) fn line_box(env: &PaintEnv, size: TypeSize) -> f32 {
    let height = if env.lang.is_arabic_script() {
        typography::LINE_HEIGHT_ARABIC
    } else {
        typography::LINE_HEIGHT_LATIN
    };
    (env.type_points(size) * env.scale * height)
        .round()
        .max(1.0)
        / env.scale
}
