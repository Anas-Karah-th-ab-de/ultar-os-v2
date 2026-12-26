//! The performance tab: a card for the processors, the memory, the graphics unit, each network
//! interface, each disk and each storage place – what it does now and what it did in the last two
//! minutes. The cards are worked out as data first ([`cards`]); a new reading changes the values
//! of the cards that stand, the tab is built anew only when a card comes or goes.

use crate::app::{Heard, TasksApp};
use crate::history::{scale, History, Line, ROOM};
use crate::model;
use ultar_bus::messages::tasks::{Disk, Interface, SnapshotReply};
use ultar_bus::messages::volumes::{Space as Place, INTERNAL};
use ultar_bus::messages::volumes_names::disks_called;
use ultar_i18n::units::{drive_name, format_size};
use ultar_i18n::Translator;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Card, Graph, Label, Progress, Scroll, Text};

/// Windows at least this wide show the cards in two columns.
const TWO_COLUMNS: f32 = 720.0;
/// Width of one processor's load.
const CORE_WIDTH: f32 = 92.0;

/// One card, as data.
#[derive(Debug, Clone, PartialEq)]
pub struct Meter {
    /// What it is about.
    pub title: Label,
    /// Its value now.
    pub value: Label,
    /// More about it.
    pub detail: Label,
    /// The last two minutes.
    pub graph: Option<Graph>,
    /// How full it is.
    pub full: Option<f32>,
    /// The load of each processor, tenths of a percent.
    pub cores: Vec<u32>,
}

/// The nodes of a card that get new values.
#[derive(Debug, Clone)]
struct Nodes {
    value: NodeId,
    detail: NodeId,
    graph: Option<NodeId>,
    full: Option<NodeId>,
    cores: Vec<(NodeId, NodeId)>,
}

/// The cards as they stand in the window.
#[derive(Debug, Default)]
pub struct Shown {
    cards: Vec<(Label, Nodes)>,
    uptime: Option<NodeId>,
}

fn share(permille: u32) -> f32 {
    permille.min(1000) as f32 / 1000.0
}

/// A card of one share: its graph from nothing to all.
fn share_card(title: &str, now: Option<u32>, line: Line, h: &History, tr: &Translator) -> Meter {
    let title = Label::key(title);
    let graph = now.map(|now| {
        let most = u32::try_from(h.most(std::slice::from_ref(&line))).unwrap_or(1000);
        let (now, most) = (model::percent(now, tr), model::percent(most, tr));
        let said = Label::key_with("tasks.perf.now", &[("value", &now), ("most", &most)]);
        Graph::new(title.clone(), ROOM).readings(h.readings(&line, 1000), said)
    });
    Meter {
        value: match now {
            Some(now) => Label::data(&model::percent(now, tr)),
            None => Label::key("tasks.perf.unmeasured"),
        },
        detail: Label::data(""),
        title,
        graph,
        full: None,
        cores: Vec::new(),
    }
}

/// A card of two streams: one above the ground line, one below, on one scale.
fn stream_card(
    title: Label,
    (key, value): (&str, Label),
    (up, down): ((Line, u64), (Line, u64)),
    h: &History,
    tr: &Translator,
) -> Meter {
    let lines = [up.0, down.0];
    let end = scale(h.most(&lines));
    let (first, second) = (model::rate(up.1, tr), model::rate(down.1, tr));
    let detail = Label::key_with(key, &[("first", &first), ("second", &second)]);
    let graph = Graph::new(title.clone(), ROOM)
        .readings(h.readings(&lines[0], end), detail.clone())
        .lower(h.readings(&lines[1], end))
        .top(Label::data(&model::rate(end, tr)));
    Meter {
        title,
        value,
        detail,
        graph: Some(graph),
        full: None,
        cores: Vec::new(),
    }
}

fn processors(s: &SnapshotReply, h: &History, tr: &Translator) -> Meter {
    let mut card = share_card("tasks.perf.cpu", s.cpu_permille, Line::Processor, h, tr);
    let count = ultar_i18n::numbers::format_uint(u64::from(s.processors), tr.lang());
    card.detail = Label::key_with("tasks.perf.processors", &[("count", &count)]);
    card.cores.clone_from(&s.cores);
    card
}

fn memory(s: &SnapshotReply, h: &History, tr: &Translator) -> Meter {
    let used = s.memory_total.saturating_sub(s.memory_available);
    let now = used.saturating_mul(1000).checked_div(s.memory_total);
    let now = now.and_then(|p| u32::try_from(p).ok());
    let mut card = share_card("tasks.perf.memory", now, Line::Memory, h, tr);
    let (used, total) = (format_size(used, tr), format_size(s.memory_total, tr));
    card.detail = Label::key_with(
        "tasks.perf.memory_detail",
        &[("used", &used), ("total", &total)],
    );
    card
}

fn graphics(s: &SnapshotReply, h: &History, tr: &Translator) -> Meter {
    let mut card = share_card("tasks.perf.gpu", s.gpu_permille, Line::Graphics, h, tr);
    if let Some(bytes) = s.gpu_memory_bytes {
        let size = format_size(bytes, tr);
        card.detail = Label::key_with("tasks.perf.gpu_memory", &[("size", &size)]);
    }
    card
}

fn network(i: &Interface, h: &History, tr: &Translator) -> Meter {
    let name = i.name.clone();
    stream_card(
        Label::key_with("tasks.perf.network_of", &[("name", &name)]),
        ("tasks.perf.received_sent", Label::data("")),
        (
            (Line::Received(name.clone()), i.rx_per_s),
            (Line::Sent(name), i.tx_per_s),
        ),
        h,
        tr,
    )
}

/// The card of the disk that is called `called`: the snapshot has only the kernel's name of it.
fn disk(d: &Disk, called: &str, h: &History, tr: &Translator) -> Meter {
    let name = d.name.clone();
    let busy = model::percent(d.busy_permille, tr);
    stream_card(
        Label::data(called),
        (
            "tasks.perf.read_written",
            Label::key_with("tasks.perf.busy", &[("value", &busy)]),
        ),
        (
            (Line::Read(name.clone()), d.read_per_s),
            (Line::Written(name), d.written_per_s),
        ),
        h,
        tr,
    )
}

fn storage(place: &Place, tr: &Translator) -> Meter {
    let used = place.total_bytes.saturating_sub(place.free_bytes);
    let name = if place.id == INTERNAL {
        tr.t("tasks.perf.storage_own").into_owned()
    } else {
        drive_name(place.kind.word(), &place.name, place.total_bytes, tr)
    };
    let (free, total) = (
        format_size(place.free_bytes, tr),
        format_size(place.total_bytes, tr),
    );
    let args = [("free", free.as_str()), ("total", &total)];
    Meter {
        title: Label::key_with("tasks.perf.storage_of", &[("name", &name)]),
        value: Label::data(""),
        detail: Label::key_with("tasks.perf.storage_detail", &args),
        graph: None,
        full: Some(used as f32 / place.total_bytes.max(1) as f32),
        cores: Vec::new(),
    }
}

/// The cards for what was heard, in their order.
pub fn cards(heard: &Heard, h: &History, tr: &Translator) -> Vec<Meter> {
    let Some(s) = &heard.snapshot else {
        return Vec::new();
    };
    let mut out = vec![processors(s, h, tr), memory(s, h, tr), graphics(s, h, tr)];
    out.extend(s.interfaces.iter().map(|i| network(i, h, tr)));
    let names: Vec<&str> = s.disks.iter().map(|d| d.name.as_str()).collect();
    let called = disks_called(&names, tr);
    let disks = s.disks.iter().zip(&called);
    out.extend(disks.map(|(d, called)| disk(d, called, h, tr)));
    let places = heard.spaces.iter().flatten();
    out.extend(places.filter(|p| p.total_bytes > 0).map(|p| storage(p, tr)));
    out
}

fn core_label(index: usize, load: u32, tr: &Translator) -> Label {
    let number = ultar_i18n::numbers::format_uint(index as u64 + 1, tr.lang());
    let value = model::percent(load, tr);
    Label::key_with("tasks.perf.core", &[("number", &number), ("value", &value)])
}

impl TasksApp {
    fn cards(&self) -> Vec<Meter> {
        cards(&self.heard, &self.history, self.ui.translator())
    }

    /// Builds the tab.
    pub(crate) fn performance(&mut self) -> Result<(), UiError> {
        let root = self.ui.root();
        let scroll = self.ui.add_sized(root, Scroll::new(), Sizing::grow(1))?;
        let pad = Space::S12;
        let column = Flex::column().gap(pad).padding(Padding::all(pad));
        let column = self.ui.add(scroll, column)?;
        let room = self.ui.size().w - 2.0 * pad.points();
        let columns = if room >= TWO_COLUMNS { 2 } else { 1 };
        let width = (room - pad.points() * (columns - 1) as f32) / columns as f32;
        let mut shown = Shown::default();
        for pair in self.cards().chunks(columns) {
            // (two cards side by side are equally high)
            let row = Flex::row().gap(pad).cross(CrossAlign::Stretch);
            let row = self.ui.add(column, row)?;
            for card in pair {
                let nodes = self.card(row, card, width)?;
                shown.cards.push((card.title.clone(), nodes));
            }
        }
        let uptime = self.heard.snapshot.as_ref().map_or(0, |s| s.uptime_ms);
        let line = Text::new(model::uptime(uptime)).color(ColorRole::TextMuted);
        shown.uptime = Some(self.ui.add(column, line)?);
        self.shown = shown;
        Ok(())
    }

    fn card(&mut self, row: NodeId, card: &Meter, width: f32) -> Result<Nodes, UiError> {
        let node = self
            .ui
            .add_sized(row, Card::padded(), Sizing::width(width))?;
        let head = self.ui.add(node, Flex::row().gap(Space::S8))?;
        let title = Text::new(card.title.clone());
        self.ui.add_sized(head, title, Sizing::grow(1))?;
        let value = self.ui.add(head, Text::new(card.value.clone()))?;
        let graph = match &card.graph {
            Some(graph) => Some(self.ui.add(node, graph.clone())?),
            None => None,
        };
        let full = match card.full {
            Some(full) => {
                let bar = Progress::new(card.title.clone()).value(full);
                Some(self.ui.add(node, bar)?)
            }
            None => None,
        };
        let detail = Text::new(card.detail.clone()).color(ColorRole::TextMuted);
        let detail = self.ui.add(node, detail)?;
        let cores = self.core_loads(node, &card.cores)?;
        Ok(Nodes {
            value,
            detail,
            graph,
            full,
            cores,
        })
    }

    /// The load of each processor: its number and value over a small bar.
    fn core_loads(
        &mut self,
        card: NodeId,
        loads: &[u32],
    ) -> Result<Vec<(NodeId, NodeId)>, UiError> {
        if loads.is_empty() {
            return Ok(Vec::new());
        }
        let gap = Space::S8;
        let row = self.ui.add(card, Flex::row().wrap().gap(gap))?;
        let mut nodes = Vec::with_capacity(loads.len());
        for (i, load) in loads.iter().enumerate() {
            let cell = Flex::column().gap(Space::S4);
            let cell = self.ui.add_sized(row, cell, Sizing::width(CORE_WIDTH))?;
            let label = core_label(i, *load, self.ui.translator());
            let text = Text::new(label.clone()).color(ColorRole::TextMuted);
            let text = self.ui.add(cell, text)?;
            let bar = Progress::new(label).value(share(*load));
            nodes.push((text, self.ui.add(cell, bar)?));
        }
        Ok(nodes)
    }

    /// Puts the new values into the cards that stand; `false` when they are others now (the
    /// tab is built anew then).
    pub(crate) fn update_performance(&mut self) -> Result<bool, UiError> {
        let cards = self.cards();
        let same = |(card, (title, nodes)): (&Meter, &(Label, Nodes))| {
            card.title == *title
                && card.graph.is_some() == nodes.graph.is_some()
                && card.full.is_some() == nodes.full.is_some()
                && card.cores.len() == nodes.cores.len()
        };
        let stand = &self.shown.cards;
        if cards.is_empty() || cards.len() != stand.len() || !cards.iter().zip(stand).all(same) {
            return Ok(false);
        }
        let nodes: Vec<Nodes> = stand.iter().map(|(_, nodes)| nodes.clone()).collect();
        for (card, nodes) in cards.into_iter().zip(nodes) {
            self.renew(card, &nodes)?;
        }
        if let (Some(node), Some(s)) = (self.shown.uptime, &self.heard.snapshot) {
            let uptime = model::uptime(s.uptime_ms);
            self.ui.set_label(node, uptime)?;
        }
        Ok(true)
    }

    fn renew(&mut self, card: Meter, nodes: &Nodes) -> Result<(), UiError> {
        self.ui.set_label(nodes.value, card.value)?;
        self.ui.set_label(nodes.detail, card.detail)?;
        if let (Some(node), Some(graph)) = (nodes.graph, card.graph) {
            self.ui.set_history(node, graph)?;
        }
        if let Some(node) = nodes.full {
            self.ui.set_progress(node, card.full)?;
        }
        for (i, ((text, bar), load)) in nodes.cores.iter().zip(&card.cores).enumerate() {
            let label = core_label(i, *load, self.ui.translator());
            self.ui.set_label(*text, label.clone())?;
            self.ui.set_accessible_name(*bar, Some(label))?;
            self.ui.set_progress(*bar, Some(share(*load)))?;
        }
        Ok(())
    }
}
