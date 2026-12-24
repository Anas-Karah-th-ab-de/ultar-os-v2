//! Building the tree: the tab bar, the shown tab, the open question and the line saying what
//! happened. Tables are one node each; a refresh replaces their rows only.

use crate::app::{Ask, TasksApp};
use crate::model::{self, Tab, PROCESS_COLUMNS, SERVICE_COLUMNS, STARTUP_COLUMNS};
use ultar_bus::messages::tasks::{ServiceAction, SnapshotReply};
use ultar_i18n::units::{drive_name, format_size};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, EmptyState, Label, Progress, Scroll, SearchField, Table, Tabs, Text,
};

/// What a node is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The tab bar.
    Tabs,
    /// The search field of the process table.
    Search,
    /// The table of the shown tab.
    Table,
    /// "End" under the process table.
    End,
    /// A service button.
    Service(ServiceAction),
    /// The question: no.
    Cancel,
    /// The question: end.
    Confirm,
}

/// The nodes the window acts on.
#[derive(Debug, Default)]
pub struct Nodes {
    marked: Vec<(NodeId, Target)>,
}

impl Nodes {
    /// What `node` is for.
    pub fn target(&self, node: NodeId) -> Option<Target> {
        self.marked
            .iter()
            .find(|(n, _)| *n == node)
            .map(|(_, t)| *t)
    }

    /// The node for `target`.
    pub fn node(&self, target: &Target) -> Option<NodeId> {
        self.marked
            .iter()
            .find(|(_, t)| t == target)
            .map(|(n, _)| *n)
    }

    fn mark(&mut self, node: NodeId, target: Target) -> NodeId {
        self.marked.push((node, target));
        node
    }
}

fn pad() -> Padding {
    Padding::symmetric(Space::S16, Space::S12)
}

impl TasksApp {
    /// Builds the tree anew (also after a size change); the focus stays on what it was on.
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        let focus = self.ui.focused().and_then(|n| self.nodes.target(n));
        self.build()?;
        if let Some(node) = focus.and_then(|t| self.nodes.node(&t)) {
            self.ui.focus(node)?;
        }
        Ok(())
    }

    fn build(&mut self) -> Result<(), UiError> {
        self.nodes = Nodes::default();
        self.ui.clear();
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        let root = self.ui.root();
        let tabs = Tabs::new(
            Label::key("tasks.tabs"),
            Tab::ALL.iter().map(|t| Label::key(t.key())).collect(),
        )
        .selected(self.chosen.tab.index());
        let node = self.ui.add(root, tabs)?;
        self.nodes.mark(node, Target::Tabs);
        let nothing = match self.chosen.tab {
            Tab::Processes | Tab::Performance => self.heard.snapshot.is_none(),
            Tab::Services | Tab::Startup => self.heard.services.is_none(),
        };
        if nothing {
            let empty = EmptyState::new(IconId::Chip, Label::key("tasks.empty.title"))
                .message(Label::key("tasks.empty.message"));
            self.ui.add_sized(root, empty, Sizing::grow(1))?;
            return Ok(());
        }
        match self.chosen.tab {
            Tab::Processes => self.processes()?,
            Tab::Performance => self.performance()?,
            Tab::Services => self.services()?,
            Tab::Startup => self.startup()?,
        }
        self.question()?;
        self.notice_line()
    }

    /// A table in a scroll container that takes the room left, sorted by `sort`, with its
    /// rows and `row` selected; returns the table (`fill_*` then gives the rows their keys).
    fn table(
        &mut self,
        name: &str,
        columns: &[&str],
        sort: Option<(usize, bool)>,
        (rows, row): (Vec<Vec<Label>>, Option<usize>),
    ) -> Result<NodeId, UiError> {
        let root = self.ui.root();
        let scroll = self.ui.add_sized(root, Scroll::new(), Sizing::grow(1))?;
        let mut table = Table::new(
            Label::key(name),
            columns.iter().map(|c| Label::key(*c)).collect(),
        )
        .rows(rows);
        table.sort = sort;
        table.selected = row;
        let node = self.ui.add(scroll, table)?;
        Ok(self.nodes.mark(node, Target::Table))
    }

    /// A row of buttons under the table; returns the row.
    fn buttons(&mut self, list: &[(&str, Target, ButtonVariant, bool)]) -> Result<(), UiError> {
        let root = self.ui.root();
        let row = self
            .ui
            .add(root, Flex::row().wrap().gap(Space::S8).padding(pad()))?;
        for (key, target, variant, enabled) in list {
            let node = self
                .ui
                .add(row, Button::new(Label::key(*key)).variant(*variant))?;
            self.ui.set_disabled(node, !enabled)?;
            self.nodes.mark(node, *target);
        }
        Ok(())
    }

    fn muted(&mut self, label: Label) -> Result<(), UiError> {
        let root = self.ui.root();
        let line = self.ui.add(root, Flex::row().padding(pad()))?;
        let text = Text::new(label).color(ColorRole::TextMuted);
        self.ui.add(line, text).map(|_| ())
    }

    fn processes(&mut self) -> Result<(), UiError> {
        let root = self.ui.root();
        let line = self.ui.add(root, Flex::row().padding(pad()))?;
        let field = SearchField::new(Label::key("tasks.search"))
            .placeholder(Label::key("tasks.search"))
            .text(&self.chosen.filter);
        let node = self.ui.add_sized(line, field, Sizing::grow(1))?;
        self.nodes.mark(node, Target::Search);
        let shown = self.shown_processes();
        let row = self
            .chosen
            .pid
            .and_then(|pid| shown.iter().position(|p| p.pid == pid));
        let refs: Vec<&_> = shown.iter().collect();
        let (rows, _) = model::process_rows(&refs, self.ui.translator());
        let sort = Some(self.chosen.sort);
        let table = self.table("tasks.processes", &PROCESS_COLUMNS, sort, (rows, row))?;
        self.fill_processes(table)?;
        let chosen = self.chosen.pid.is_some();
        self.buttons(&[("tasks.end", Target::End, ButtonVariant::Danger, chosen)])
    }

    /// Puts the rows in (keyed by pid: the selection follows its process). A process that is
    /// gone takes its selection with it.
    fn fill_processes(&mut self, table: NodeId) -> Result<(), UiError> {
        let shown = self.shown_processes();
        let refs: Vec<&_> = shown.iter().collect();
        let (rows, keys) = model::process_rows(&refs, self.ui.translator());
        self.ui.set_table_rows_keyed(table, rows, keys)?;
        let row = self.ui.selected_rows(table)?.first().copied();
        self.chosen.pid = row.and_then(|r| shown.get(r)).map(|p| p.pid);
        Ok(())
    }

    fn services(&mut self) -> Result<(), UiError> {
        let row = self.chosen.service.as_ref().and_then(|(name, app)| {
            (!app)
                .then(|| self.shown_services().iter().position(|s| &s.name == name))
                .flatten()
        });
        let (rows, _) = model::service_rows(&self.shown_services(), self.ui.translator());
        let table = self.table("tasks.services", &SERVICE_COLUMNS, None, (rows, row))?;
        self.fill_services(table)?;
        let chosen = self
            .chosen
            .service
            .as_ref()
            .and_then(|(name, _)| self.shown_services().into_iter().find(|s| &s.name == name));
        let free = self.waiting.is_none();
        match chosen {
            Some(s) if s.protected => self.muted(Label::key("tasks.protected"))?,
            Some(s) => {
                let live = matches!(s.state.as_str(), "running" | "starting" | "waiting");
                self.buttons(&[
                    (
                        "tasks.start",
                        Target::Service(ServiceAction::Start),
                        ButtonVariant::Plain,
                        free && !live,
                    ),
                    (
                        "tasks.restart",
                        Target::Service(ServiceAction::Restart),
                        ButtonVariant::Plain,
                        free && live,
                    ),
                    (
                        "tasks.stop",
                        Target::Service(ServiceAction::Stop),
                        ButtonVariant::Danger,
                        free && live,
                    ),
                ])?
            }
            None => {}
        }
        self.muted(Label::key("tasks.services.note"))
    }

    fn fill_services(&mut self, table: NodeId) -> Result<(), UiError> {
        let shown = self.shown_services();
        let (rows, keys) = model::service_rows(&shown, self.ui.translator());
        if self
            .ui
            .set_table_rows_keyed(table, rows.clone(), keys)
            .is_err()
        {
            self.ui.set_table_rows(table, rows)?;
        }
        Ok(())
    }

    fn startup(&mut self) -> Result<(), UiError> {
        let row = self.chosen.service.as_ref().and_then(|(name, app)| {
            let items = self.shown_startup();
            items.iter().position(|i| &i.name == name && i.app == *app)
        });
        let (rows, _) = model::startup_rows(&self.shown_startup());
        let table = self.table("tasks.startup", &STARTUP_COLUMNS, None, (rows, row))?;
        self.fill_startup(table)?;
        let free = self.waiting.is_none();
        if let Some((_, true)) = &self.chosen.service {
            let item = self.chosen_startup();
            let live = item.is_some_and(|i| matches!(i.state.as_str(), "running" | "starting"));
            self.buttons(&[
                (
                    "tasks.start",
                    Target::Service(ServiceAction::Start),
                    ButtonVariant::Plain,
                    free && !live,
                ),
                (
                    "tasks.stop",
                    Target::Service(ServiceAction::Stop),
                    ButtonVariant::Danger,
                    free && live,
                ),
            ])?;
        }
        self.muted(Label::key("tasks.startup.note"))
    }

    fn chosen_startup(&self) -> Option<model::StartupItem> {
        let (name, app) = self.chosen.service.as_ref()?;
        self.shown_startup()
            .into_iter()
            .find(|i| &i.name == name && i.app == *app)
    }

    fn fill_startup(&mut self, table: NodeId) -> Result<(), UiError> {
        let shown = self.shown_startup();
        let (rows, keys) = model::startup_rows(&shown);
        if self
            .ui
            .set_table_rows_keyed(table, rows.clone(), keys)
            .is_err()
        {
            self.ui.set_table_rows(table, rows)?;
        }
        Ok(())
    }

    /// Replaces the rows of the shown table; `false` when there is none to update (the tab
    /// is built anew instead).
    pub(crate) fn update_rows(&mut self) -> Result<bool, UiError> {
        let Some(table) = self.nodes.node(&Target::Table) else {
            return Ok(false);
        };
        match self.chosen.tab {
            Tab::Processes => self.fill_processes(table)?,
            Tab::Services => self.fill_services(table)?,
            Tab::Startup => self.fill_startup(table)?,
            Tab::Performance => return Ok(false),
        }
        Ok(true)
    }

    /// A block of the performance tab: its title, a bar (when there is a share) and a line.
    fn block(&mut self, title: &str, share: Option<f32>, line: Label) -> Result<(), UiError> {
        let root = self.ui.root();
        let card = self
            .ui
            .add(root, Flex::column().gap(Space::S8).padding(pad()))?;
        self.ui.add(card, Text::new(Label::key(title)))?;
        if let Some(share) = share {
            self.ui
                .add(card, Progress::new(Label::key(title)).value(share))?;
        }
        let text = Text::new(line).color(ColorRole::TextMuted);
        self.ui.add(card, text).map(|_| ())
    }

    fn performance(&mut self) -> Result<(), UiError> {
        let Some(s) = self.heard.snapshot.clone() else {
            return Ok(());
        };
        let tr = self.ui.translator();
        let count = ultar_i18n::numbers::format_uint(u64::from(s.processors), tr.lang());
        let cpu = match s.cpu_permille {
            Some(p) => {
                let value = model::percent(p, tr);
                Label::key_with(
                    "tasks.perf.cpu_detail",
                    &[("value", &value), ("count", &count)],
                )
            }
            None => Label::key("tasks.perf.unmeasured"),
        };
        let share = |p: Option<u32>| p.map(|p| p.min(1000) as f32 / 1000.0);
        self.block("tasks.perf.cpu", share(s.cpu_permille), cpu)?;
        self.memory(&s)?;
        let gpu = match s.gpu_permille {
            Some(p) => Label::data(&model::percent(p, self.ui.translator())),
            None => Label::key("tasks.perf.unmeasured"),
        };
        self.block("tasks.perf.gpu", share(s.gpu_permille), gpu)?;
        self.network(&s)?;
        self.storage()?;
        self.muted(model::uptime(s.uptime_ms))
    }

    fn memory(&mut self, s: &SnapshotReply) -> Result<(), UiError> {
        let used = s.memory_total.saturating_sub(s.memory_available);
        let tr = self.ui.translator();
        let (u, t) = (format_size(used, tr), format_size(s.memory_total, tr));
        let line = Label::key_with("tasks.perf.memory_detail", &[("used", &u), ("total", &t)]);
        let share = (s.memory_total > 0).then(|| used as f32 / s.memory_total as f32);
        self.block("tasks.perf.memory", share, line)
    }

    fn network(&mut self, s: &SnapshotReply) -> Result<(), UiError> {
        let root = self.ui.root();
        let card = self
            .ui
            .add(root, Flex::column().gap(Space::S8).padding(pad()))?;
        self.ui
            .add(card, Text::new(Label::key("tasks.perf.network")))?;
        if s.interfaces.is_empty() {
            let text = Text::new(Label::key("tasks.perf.no_network")).color(ColorRole::TextMuted);
            self.ui.add(card, text)?;
        }
        for i in &s.interfaces {
            let tr = self.ui.translator();
            let (down, up) = (model::rate(i.rx_per_s, tr), model::rate(i.tx_per_s, tr));
            let args = [("name", i.name.as_str()), ("down", &down), ("up", &up)];
            let text = Text::new(Label::key_with("tasks.perf.interface", &args));
            self.ui.add(card, text.color(ColorRole::TextMuted))?;
        }
        Ok(())
    }

    fn storage(&mut self) -> Result<(), UiError> {
        let spaces = self.heard.spaces.clone().unwrap_or_default();
        for space in spaces.iter().filter(|s| s.total_bytes > 0) {
            let tr = self.ui.translator();
            let used = space.total_bytes.saturating_sub(space.free_bytes);
            let name = if space.id == ultar_bus::messages::volumes::INTERNAL {
                tr.t("tasks.perf.storage_own").into_owned()
            } else {
                drive_name(space.kind.word(), &space.name, space.total_bytes, tr)
            };
            let (free, total) = (
                format_size(space.free_bytes, tr),
                format_size(space.total_bytes, tr),
            );
            let args = [("name", name.as_str()), ("free", &free), ("total", &total)];
            let line = Label::key_with("tasks.perf.storage_detail", &args);
            let share = used as f32 / space.total_bytes as f32;
            self.block("tasks.perf.storage", Some(share), line)?;
        }
        Ok(())
    }

    /// The question before something is ended: what is lost, "Cancel" first, ending in red.
    fn question(&mut self) -> Result<(), UiError> {
        let Some(ask) = self.asking.clone() else {
            return Ok(());
        };
        let root = self.ui.root();
        let area = self
            .ui
            .add(root, Flex::column().gap(Space::S8).padding(pad()))?;
        let (title, message) = match &ask {
            Ask::End { name, .. } => (
                Label::key_with("tasks.confirm.end", &[("name", name)]),
                Some("tasks.confirm.end_message"),
            ),
            Ask::StopApp(name) => (
                Label::key_with("tasks.confirm.stop_app", &[("name", name)]),
                None,
            ),
        };
        self.ui.add(area, Text::new(title))?;
        if let Some(key) = message {
            self.ui
                .add(area, Text::new(Label::key(key)).color(ColorRole::TextMuted))?;
        }
        let row = self.ui.add(area, Flex::row().wrap().gap(Space::S8))?;
        for (key, target, variant) in [
            ("tasks.confirm.cancel", Target::Cancel, ButtonVariant::Plain),
            ("tasks.confirm.yes", Target::Confirm, ButtonVariant::Danger),
        ] {
            let node = self
                .ui
                .add(row, Button::new(Label::key(key)).variant(variant))?;
            self.nodes.mark(node, target);
        }
        Ok(())
    }

    fn notice_line(&mut self) -> Result<(), UiError> {
        let Some((key, name)) = self.notice.clone() else {
            return Ok(());
        };
        let root = self.ui.root();
        let line = self.ui.add(
            root,
            Flex::row().padding(Padding::symmetric(Space::S16, Space::S8)),
        )?;
        self.ui
            .add(line, Text::new(Label::key_with(key, &[("name", &name)])))
            .map(|_| ())
    }
}
