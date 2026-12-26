//! Layout of the tree: measure bottom-up, arrange top-down, all in logical coordinates.

use super::{Node, NodeId, PaintStep, Ui};
use crate::geom::Size;
use crate::layout::{distribute, Axis, CrossAlign, Flex, Length, LogicalRect, Slot};
use crate::widgets::{error_height, EmptyState, InfoBar, MeasureCx, Widget};

#[path = "stack.rs"]
mod stack;
#[path = "wrap.rs"]
mod wrap;

fn cross_offset(align: CrossAlign, free: f32) -> f32 {
    match align {
        CrossAlign::Start | CrossAlign::Stretch => 0.0,
        CrossAlign::Center => free / 2.0,
        CrossAlign::End => free,
    }
}

/// Size of a node for an available width.
fn measure(nodes: &mut [Node], cx: &mut MeasureCx<'_>, id: NodeId, avail: f32) -> Size {
    let i = id.index();
    let avail = match nodes[i].sizing.width {
        Length::Points(p) => p.min(avail),
        Length::Auto => avail,
    }
    .max(0.0);
    if let Some((cached_avail, size)) = nodes[i].measured {
        if cached_avail == avail {
            return size;
        }
    }
    let flex = nodes[i].widget.flex().copied();
    let edges = border_box(&nodes[i].widget);
    let mut size = match flex {
        Some(flex) => {
            let inner = measure_flex(nodes, cx, id, &flex, (avail - edges[0] - edges[1]).max(0.0));
            Size::new(inner.w + edges[0] + edges[1], inner.h + edges[2] + edges[3])
        }
        None => {
            let size = measure_leaf(nodes, cx, id, avail);
            with_error_line(&nodes[..], cx, id, avail, size)
        }
    };
    if matches!(nodes[i].widget, Widget::HeaderBar(_)) {
        size.h = crate::widgets::HeaderBar::height(size.h);
    }
    let grows = nodes[i].sizing.grow > 0;
    if let Widget::Scroll(scroll) = &mut nodes[i].widget {
        // The viewport takes what its sizing gives it: a fixed height, or (growing) the
        // parent's left-over space, starting from nothing. The content keeps its height.
        scroll.content = size.h;
        if grows {
            size.h = 0.0;
        }
    }
    if let Length::Points(p) = nodes[i].sizing.width {
        size.w = p;
    }
    if let Length::Points(p) = nodes[i].sizing.height {
        size.h = p;
    }
    nodes[i].measured = Some((avail, size));
    size
}

/// Whether the parent of `id` makes it as wide as the `avail` it is measured for: a column that
/// stretches its children, a row in which it grows, or a width of its own.
fn gets_all(nodes: &[Node], id: NodeId) -> bool {
    let node = &nodes[id.index()];
    if matches!(node.sizing.width, Length::Points(_)) {
        return true;
    }
    let flex = node.parent.and_then(|p| nodes[p.index()].widget.flex());
    flex.is_some_and(|f| match f.axis {
        Axis::Block => !f.stack && f.cross == CrossAlign::Stretch,
        Axis::Inline => !f.stack && !f.wrap && node.sizing.grow > 0,
    })
}

/// `size` of a field with the line below it that says what is wrong, as high as that line is at
/// the width the field gets (not at the width it would like to have).
fn with_error_line(
    nodes: &[Node],
    cx: &mut MeasureCx<'_>,
    id: NodeId,
    avail: f32,
    size: Size,
) -> Size {
    let node = &nodes[id.index()];
    let field = matches!(
        node.widget,
        Widget::TextField(_) | Widget::Select(_) | Widget::Slider(_) | Widget::Checkbox(_)
    );
    let Some(error) = node.error.as_ref().filter(|_| field) else {
        return size;
    };
    let width = if gets_all(nodes, id) { avail } else { size.w };
    Size::new(size.w, size.h + error_height(cx, error, width))
}

fn measure_leaf(nodes: &mut [Node], cx: &mut MeasureCx<'_>, id: NodeId, avail: f32) -> Size {
    let i = id.index();
    let hosted = nodes[i].children.first().copied();
    let control = match hosted.filter(|_| nodes[i].widget.hosts_one_child()) {
        Some(child) => measure(nodes, cx, child, avail),
        None => Size::default(),
    };
    let nav = nodes[i]
        .parent
        .is_some_and(|p| matches!(&nodes[p.index()].widget, Widget::List(l) if l.navigation));
    match &mut nodes[i].widget {
        Widget::Tabs(tabs) => return tabs.measure(cx, avail),
        Widget::RadioGroup(group) => return group.measure(cx, avail),
        _ => {}
    }
    let node = &nodes[i];
    let error = node.error.as_ref();
    match &node.widget {
        Widget::Flex(_)
        | Widget::Card(_)
        | Widget::List(_)
        | Widget::Scroll(_)
        | Widget::HeaderBar(_)
        | Widget::PixelArea(_)
        | Widget::Dialog(_) => Size::default(),
        Widget::Table(w) => w.measure(cx, avail),
        Widget::Tree(w) => w.measure(cx, avail),
        Widget::Text(w) => w.measure(cx, avail),
        Widget::Icon(w) => w.measure(),
        Widget::Button(w) => w.measure(cx, avail, (node.loading, error.is_some())),
        Widget::IconButton(w) => w.measure(cx),
        Widget::Brick(w) => w.measure(cx),
        Widget::DayGrid(w) => w.measure(cx, avail),
        Widget::Switch(w) => w.measure(cx),
        Widget::Select(w) => w.measure(cx, avail, error.is_some()),
        Widget::Slider(w) => w.measure(cx, avail),
        Widget::TextField(w) => w.measure(cx, avail),
        Widget::Row(w) => w.measure(cx, avail, control),
        Widget::Badge(w) => w.measure(cx, avail),
        Widget::Progress(w) => w.measure(cx, avail),
        Widget::Graph(w) => w.measure(cx, avail),
        Widget::Rings(w) => w.measure(avail),
        Widget::Checkbox(w) => w.measure(cx, avail, control),
        Widget::RadioGroup(_) => Size::default(),
        Widget::Tabs(_) => Size::default(),
        Widget::QrCode(w) => w.measure(),
        Widget::Arrangement(w) => w.measure(cx, avail),
        Widget::InfoBar(w) => w.measure(cx, avail, control),
        Widget::EmptyState(w) => w.measure(cx, avail, control),
        Widget::ListItem(w) => w.measure(cx, avail, control, (nav, error.is_some())),
    }
}

/// Where a widget that hosts one child puts it: (offset from its start, offset from its top).
/// `natural` is the height the widget needs; it may have been given more.
fn hosted_offset(widget: &Widget, size: Size, natural: f32, control: Size) -> Option<(f32, f32)> {
    match widget {
        Widget::Row(r) => Some(r.control_offset(size, control)),
        Widget::InfoBar(_) => Some(InfoBar::control_offset(size, control)),
        Widget::EmptyState(_) => Some(EmptyState::control_offset(size, natural, control)),
        Widget::ListItem(item) => Some(item.control_offset(size, control)),
        Widget::Checkbox(c) if c.wide => {
            Some(crate::widgets::Checkbox::control_offset(size, control))
        }
        _ => None,
    }
}

/// Natural main-axis extents and grow factors of the children of an inline flex.
fn inline_items(
    nodes: &mut [Node],
    cx: &mut MeasureCx<'_>,
    id: NodeId,
    flex: &Flex,
    inner: f32,
) -> Vec<(f32, u8)> {
    let count = nodes[id.index()].children.len();
    let mut items = Vec::with_capacity(count);
    let mut used = 0.0f32;
    for n in 0..count {
        let child = nodes[id.index()].children[n];
        let grow = nodes[child.index()].sizing.grow;
        if grow > 0 {
            items.push((0.0, grow));
        } else {
            let width = measure(nodes, cx, child, (inner - used).max(0.0)).w;
            used += width + flex.gap_points();
            items.push((width, 0));
        }
    }
    items
}

/// The edge a card draws inside its rectangle (CSS border-box, as the boards): its children
/// sit inside it. Logical [start, end, top, bottom] in points.
fn border_box(widget: &Widget) -> [f32; 4] {
    use crate::widgets::{BarEdge, CardTone};
    let Widget::Card(card) = widget else {
        return [0.0; 4];
    };
    let b = crate::tokens::size::BORDER;
    match card.tone {
        CardTone::Plain | CardTone::Dock => [b; 4],
        // the sheet's top and side borders lie outside its node (Card::paint)
        CardTone::TopSheet => [0.0, 0.0, 0.0, b],
        CardTone::Danger => [2.0 * b; 4],
        // a chip's edge appears only when chosen: it never moves the content
        CardTone::Chip(_) => [0.0; 4],
        CardTone::Bar(edge) | CardTone::Rule(edge) | CardTone::Region(_, edge) => match edge {
            BarEdge::Start => [b, 0.0, 0.0, 0.0],
            BarEdge::End => [0.0, b, 0.0, 0.0],
            BarEdge::Top => [0.0, 0.0, b, 0.0],
            BarEdge::Bottom => [0.0, 0.0, 0.0, b],
        },
    }
}

fn measure_flex(
    nodes: &mut [Node],
    cx: &mut MeasureCx<'_>,
    id: NodeId,
    flex: &Flex,
    avail: f32,
) -> Size {
    let inner = (avail - flex.padding.inline_sum()).max(0.0);
    let count = nodes[id.index()].children.len();
    let gaps = flex.gap_points() * count.saturating_sub(1) as f32;
    let (mut main, mut cross) = (0.0f32, 0.0f32);
    match flex.axis {
        _ if flex.stack => stack::measure_stack(nodes, cx, id, flex, avail),
        Axis::Inline if flex.wrap => wrap::measure_wrap(nodes, cx, id, flex, avail),
        Axis::Inline => {
            let items = inline_items(nodes, cx, id, flex, inner);
            let mut slots: Vec<Slot> = Vec::with_capacity(count);
            distribute(inner, flex.gap_points(), flex.main, &items, &mut slots);
            let grows = items.iter().any(|(_, grow)| *grow > 0);
            for (n, slot) in slots.iter().enumerate() {
                let child = nodes[id.index()].children[n];
                cross = cross.max(measure(nodes, cx, child, slot.extent).h);
                main += slot.extent;
            }
            let width = if grows {
                avail
            } else {
                main + gaps + flex.padding.inline_sum()
            };
            Size::new(width, cross + flex.padding.block_sum())
        }
        Axis::Block => {
            for n in 0..count {
                let child = nodes[id.index()].children[n];
                let size = measure(nodes, cx, child, inner);
                main += size.h;
                cross = cross.max(size.w);
            }
            let width = if flex.cross == CrossAlign::Stretch {
                avail
            } else {
                cross + flex.padding.inline_sum()
            };
            Size::new(width, main + gaps + flex.padding.block_sum())
        }
    }
}

fn arrange(nodes: &mut [Node], cx: &mut MeasureCx<'_>, id: NodeId, frame: LogicalRect) {
    nodes[id.index()].frame = frame;
    if let Some(flex) = nodes[id.index()].widget.flex().copied() {
        let mut content = frame;
        if let Widget::Scroll(scroll) = &mut nodes[id.index()].widget {
            // The children keep their natural height; the viewport shows a part of it.
            scroll.settle(frame.height);
            content.height = scroll.content.max(frame.height);
        }
        let e = border_box(&nodes[id.index()].widget);
        let content = LogicalRect {
            start: content.start + e[0],
            top: content.top + e[2],
            width: (content.width - e[0] - e[1]).max(0.0),
            height: (content.height - e[2] - e[3]).max(0.0),
        };
        arrange_flex(nodes, cx, id, &flex, content);
    } else if let Some(child) = nodes[id.index()].children.first().copied() {
        let control = measure(nodes, cx, child, frame.width);
        let size = Size::new(frame.width, frame.height);
        // (a height of its own is what the widget was given, not what it needs)
        let natural = match nodes[id.index()].sizing.height {
            Length::Points(_) => measure_leaf(nodes, cx, id, frame.width).h,
            _ => measure(nodes, cx, id, frame.width).h,
        };
        let widget = &nodes[id.index()].widget;
        if let Some((start, top)) = hosted_offset(widget, size, natural, control) {
            let child_frame =
                LogicalRect::new(frame.start + start, frame.top + top, control.w, control.h);
            arrange(nodes, cx, child, child_frame);
        }
    }
}

/// The content box of a flex container in logical coordinates.
struct Inner {
    start: f32,
    top: f32,
    width: f32,
    height: f32,
}

fn arrange_flex(
    nodes: &mut [Node],
    cx: &mut MeasureCx<'_>,
    id: NodeId,
    flex: &Flex,
    frame: LogicalRect,
) {
    let inner = Inner {
        start: frame.start + flex.padding.start_points(),
        top: frame.top + flex.padding.top_points(),
        width: (frame.width - flex.padding.inline_sum()).max(0.0),
        height: (frame.height - flex.padding.block_sum()).max(0.0),
    };
    match flex.axis {
        _ if flex.stack => stack::arrange_stack(nodes, cx, id, flex, &inner),
        Axis::Inline if flex.wrap => wrap::arrange_wrap(nodes, cx, id, flex, &inner),
        Axis::Inline => arrange_inline(nodes, cx, id, flex, &inner),
        Axis::Block => arrange_block(nodes, cx, id, flex, &inner),
    }
}

fn arrange_inline(
    nodes: &mut [Node],
    cx: &mut MeasureCx<'_>,
    id: NodeId,
    flex: &Flex,
    inner: &Inner,
) {
    let items = inline_items(nodes, cx, id, flex, inner.width);
    let mut slots: Vec<Slot> = Vec::with_capacity(items.len());
    distribute(
        inner.width,
        flex.gap_points(),
        flex.main,
        &items,
        &mut slots,
    );
    for (n, slot) in slots.iter().enumerate() {
        let child = nodes[id.index()].children[n];
        let natural = measure(nodes, cx, child, slot.extent).h;
        let stretch = flex.cross == CrossAlign::Stretch;
        let height = if stretch { inner.height } else { natural };
        let top = inner.top + cross_offset(flex.cross, inner.height - height);
        let frame = LogicalRect::new(inner.start + slot.offset, top, slot.extent, height);
        arrange(nodes, cx, child, frame);
    }
}

fn arrange_block(
    nodes: &mut [Node],
    cx: &mut MeasureCx<'_>,
    id: NodeId,
    flex: &Flex,
    inner: &Inner,
) {
    let count = nodes[id.index()].children.len();
    let mut sizes = Vec::with_capacity(count);
    let mut items: Vec<(f32, u8)> = Vec::with_capacity(count);
    for n in 0..count {
        let child = nodes[id.index()].children[n];
        let size = measure(nodes, cx, child, inner.width);
        items.push((size.h, nodes[child.index()].sizing.grow));
        sizes.push(size);
    }
    let gaps = flex.gap_points() * count.saturating_sub(1) as f32;
    give_way(nodes, id, inner.height - gaps, &mut items);
    let mut slots: Vec<Slot> = Vec::with_capacity(count);
    distribute(
        inner.height,
        flex.gap_points(),
        flex.main,
        &items,
        &mut slots,
    );
    for (n, slot) in slots.iter().enumerate() {
        let child = nodes[id.index()].children[n];
        let stretch = flex.cross == CrossAlign::Stretch;
        // A child that cannot be narrower (a tab bar keeping full targets) overflows.
        let width = if stretch {
            inner.width.max(sizes[n].w)
        } else {
            sizes[n].w.min(inner.width)
        };
        let start = inner.start + cross_offset(flex.cross, inner.width - width);
        let frame = LogicalRect::new(start, inner.top + slot.offset, width, slot.extent);
        arrange(nodes, cx, child, frame);
    }
}

/// A part that scrolls and is as high as its content gives way when all children together are
/// higher than the room (a dialog in a low window): it scrolls, and what follows it – the
/// buttons – stays in view.
fn give_way(nodes: &[Node], id: NodeId, room: f32, items: &mut [(f32, u8)]) {
    let over = items.iter().map(|(extent, _)| extent).sum::<f32>() - room;
    let children = &nodes[id.index()].children;
    let scrolls = |n: &usize| {
        let child = &nodes[children[*n].index()];
        let natural = child.sizing.height == Length::Auto && child.sizing.grow == 0;
        natural && matches!(child.widget, Widget::Scroll(_))
    };
    if let Some(n) = (0..items.len()).find(scrolls).filter(|_| over > 0.0) {
        items[n].0 = (items[n].0 - over).max(0.0);
    }
}

/// Appends the subtree of `id` to the logical order and the paint steps, and tells every
/// node which scroll container or dialog clips it.
fn collect(ui: &mut Ui, id: NodeId, clip: Option<NodeId>) {
    ui.nodes[id.index()].clip_parent = clip;
    ui.order.push(id);
    ui.layers.steps.push(PaintStep::Node(id));
    let clips = matches!(
        ui.nodes[id.index()].widget,
        Widget::Scroll(_) | Widget::Dialog(_)
    );
    let inner = if clips { Some(id) } else { clip };
    for n in 0..ui.nodes[id.index()].children.len() {
        let child = ui.nodes[id.index()].children[n];
        collect(ui, child, inner);
    }
    if matches!(ui.nodes[id.index()].widget, Widget::Scroll(_)) {
        ui.layers.steps.push(PaintStep::ScrollBar(id));
    }
}

impl Ui {
    /// Lays the tree out if anything changed since the last layout. Called by
    /// [`Ui::paint`] and [`Ui::handle`]; call it yourself before reading rectangles.
    pub fn layout(&mut self) {
        if !self.take_layout_request() {
            return;
        }
        if self.take_remeasure_request() {
            for node in &mut self.nodes {
                node.measured = None;
            }
        }
        let root = self.root();
        let size = self.size();
        let open = self.layers.open.clone();
        let mut cx = MeasureCx {
            res: self.res.get_mut(),
            env: &self.env,
            tr: &self.tr,
            mode: self.mode,
        };
        measure(&mut self.nodes, &mut cx, root, size.w);
        let surface = LogicalRect::new(0.0, 0.0, size.w, size.h);
        arrange(&mut self.nodes, &mut cx, root, surface);
        for dialog in &open {
            let Widget::Dialog(widget) = self.nodes[dialog.index()].widget.clone() else {
                continue;
            };
            let content = measure(&mut self.nodes, &mut cx, *dialog, widget.width(size));
            let anchor = widget
                .anchor
                .and_then(|a| self.nodes.get(a.index()))
                .map(|n| n.frame);
            let frame = widget.frame(content, size, anchor);
            arrange(&mut self.nodes, &mut cx, *dialog, frame);
        }
        self.rebuild_order();
        for index in 0..self.nodes.len() {
            if matches!(self.nodes[index].widget, Widget::Tabs(_)) {
                let id = self.id_at(index);
                let rect = self.rect(id);
                if let (Some(rect), Widget::Tabs(tabs)) = (rect, &mut self.nodes[index].widget) {
                    tabs.clamp_strip(rect);
                }
            }
        }
        // What floats hangs on rectangles and text sizes that may have changed.
        self.layers.tip = None;
        self.replace_menu();
        self.rehover();
        self.keep_typing_in_view();
    }

    /// Rebuilds the logical order and the paint steps: the main tree, then the open dialogs
    /// (the topmost last). Closed dialogs are in neither.
    fn rebuild_order(&mut self) {
        self.order.clear();
        self.layers.steps.clear();
        let root = self.root();
        collect(self, root, None);
        self.layers.modal_start = 0;
        self.layers.scrim_step = None;
        for dialog in self.layers.open.clone() {
            self.layers.modal_start = self.order.len();
            let scrim =
                matches!(&self.nodes[dialog.index()].widget, Widget::Dialog(d) if d.has_scrim());
            if scrim {
                self.layers.scrim_step = Some(self.layers.steps.len());
            }
            collect(self, dialog, None);
        }
    }

    /// The content size the tree would like at the current width (after layout: the root's
    /// measured size).
    pub fn content_size(&mut self) -> Size {
        self.layout();
        self.nodes[0]
            .measured
            .map_or(Size::default(), |(_, size)| size)
    }
}
