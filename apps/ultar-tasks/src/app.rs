//! The window's state and what the person does: choosing a tab, sorting, searching, choosing a
//! row, ending an app, starting or stopping a service. Building the tree is in `view`.
//!
//! Gold is not used: nothing here is the one main action; ending is red and always asked first.
//! A service is never changed without the system dialog: the task service asks an
//! administrator there, the window only says what came of it.

use crate::history::History;
use crate::model::{self, Hold, Row, StartupItem, Tab};
use crate::performance::Shown;
use crate::port::Tasks;
use crate::view::{Nodes, Target};
use ultar_bus::messages::tasks::{Outcome, Process, ServiceAction, ServicesReply, SnapshotReply};
use ultar_bus::messages::volumes::Space;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::ui::{Rebuild, Ui, UiError};

/// A question open in the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// End the app process `pid` (`name`) belongs to.
    End {
        /// The process.
        pid: u32,
        /// Its name, for the question.
        name: String,
    },
    /// Stop an app's background program.
    StopApp(String),
}

/// A line under the content saying what happened: the message key and the name.
pub type Notice = (&'static str, String);

/// What the window last heard from the services.
#[derive(Default)]
pub struct Heard {
    /// The last snapshot.
    pub snapshot: Option<SnapshotReply>,
    /// The last service list.
    pub services: Option<ServicesReply>,
    /// How full the drives are.
    pub spaces: Option<Vec<Space>>,
}

/// What the person chose in the window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chosen {
    /// The tab shown.
    pub tab: Tab,
    /// Process table sorted by column, ascending.
    pub sort: (usize, bool),
    /// The search text of the process table.
    pub filter: String,
    /// The process chosen in the table.
    pub pid: Option<u32>,
    /// The service (or app background program, `true`) chosen.
    pub service: Option<(String, bool)>,
}

/// The task manager window.
pub struct TasksApp {
    /// The widget tree (the binary swaps it into its window).
    pub ui: Ui,
    pub(crate) port: Box<dyn Tasks>,
    pub(crate) heard: Heard,
    /// What the values of the performance tab were in the last two minutes.
    pub(crate) history: History,
    /// The cards of the performance tab.
    pub(crate) shown: Shown,
    /// The process table's rows, in their order.
    pub(crate) rows: Vec<Row>,
    pub(crate) chosen: Chosen,
    pub(crate) asking: Option<Ask>,
    pub(crate) notice: Option<Notice>,
    /// A service change waits for its answer (the name).
    pub(crate) waiting: Option<String>,
    /// A new reading is due.
    late: Rebuild,
    pub(crate) nodes: Nodes,
}

/// The key of the line saying what came of an action.
pub fn notice_key(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Done => "tasks.notice.done",
        Outcome::Gone => "tasks.notice.gone",
        Outcome::IsService(_) => "tasks.notice.is_service",
        Outcome::IsSystem => "tasks.notice.is_system",
        Outcome::Protected => "tasks.notice.protected",
        Outcome::Cancelled => "tasks.notice.cancelled",
        Outcome::Failed => "tasks.notice.failed",
        Outcome::Busy => "tasks.notice.busy",
    }
}

impl TasksApp {
    /// A window on the task service `port`, showing the processes.
    pub fn new(ui: Ui, port: Box<dyn Tasks>) -> Result<TasksApp, UiError> {
        let mut app = TasksApp {
            ui,
            port,
            heard: Heard::default(),
            history: History::default(),
            shown: Shown::default(),
            rows: Vec::new(),
            chosen: Chosen {
                sort: (2, false),
                ..Chosen::default()
            },
            asking: None,
            notice: None,
            waiting: None,
            late: Rebuild::default(),
            nodes: Nodes::default(),
        };
        app.ask();
        app.rebuild()?;
        Ok(app)
    }

    /// The tab shown.
    pub fn tab(&self) -> Tab {
        self.chosen.tab
    }

    /// What the person chose.
    pub fn chosen(&self) -> &Chosen {
        &self.chosen
    }

    /// The question open.
    pub fn asking(&self) -> Option<&Ask> {
        self.asking.as_ref()
    }

    /// What the line under the content says.
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// The node of the button or widget for `target`.
    pub fn node(&self, target: &Target) -> Option<ultar_ui::ui::NodeId> {
        self.nodes.node(target)
    }

    /// The processes as the table shows them (sorted, searched).
    pub fn shown_processes(&self) -> Vec<Process> {
        self.rows.iter().map(|r| r.process.clone()).collect()
    }

    /// The rows of the process table.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// How far the rows of the process table may move now.
    fn hold(&self) -> Hold {
        let under = self.ui.hovered().and_then(|node| self.nodes.target(node));
        if matches!(under, Some(Target::Table | Target::List)) {
            Hold::Places
        } else if self.chosen.pid.is_some() {
            Hold::Order
        } else {
            Hold::Free
        }
    }

    /// Puts what was last read into the process table's rows.
    fn arrange(&mut self, hold: Hold) {
        let now = self.heard.snapshot.as_ref();
        let now = now.map_or(&[][..], |s| s.processes.as_slice());
        let before = std::mem::take(&mut self.rows);
        let (sort, filter) = (self.chosen.sort, &self.chosen.filter);
        self.rows = model::arrange(before, now, sort, filter, hold);
    }

    /// The services as the table shows them.
    pub fn shown_services(&self) -> Vec<ultar_bus::messages::tasks::Service> {
        self.heard
            .services
            .as_ref()
            .map(|s| s.services.clone())
            .unwrap_or_default()
    }

    /// The startup table's rows.
    pub fn shown_startup(&self) -> Vec<StartupItem> {
        self.heard
            .services
            .as_ref()
            .map(model::startup_items)
            .unwrap_or_default()
    }

    /// Asks the services how things stand: the load whatever is shown (its history has no gap
    /// then), the rest as the shown tab needs it.
    fn ask(&mut self) {
        self.heard.snapshot = self.port.snapshot();
        if let Some(now) = &self.heard.snapshot {
            self.history.take(now);
        }
        match self.chosen.tab {
            Tab::Processes => self.arrange(self.hold()),
            Tab::Performance => self.heard.spaces = self.port.usage(),
            Tab::Services | Tab::Startup => self.heard.services = self.port.services(),
        }
    }

    /// Asks again and shows it (the binary does this every few seconds). A table keeps its
    /// place, its selection and the focus: only its rows are replaced. The order of the
    /// processes holds while the pointer lies over them or one is chosen ([`Hold`]): what a
    /// click hits is what stood there when the person aimed.
    pub fn refresh(&mut self) -> Result<(), UiError> {
        self.ask();
        if !self.update_rows()? {
            self.rebuild()?;
        }
        Ok(())
    }

    /// One turn of the window's loop: what the person did, then a waiting answer, then (when
    /// `due`) a new reading. What was done comes first: it names a row by its place, and the
    /// new reading may put another process there. So a row or a button that is held keeps both
    /// waiting, and a finger's tap hits what it showed too (it has no hover, see [`Hold`]).
    pub fn turn(&mut self, actions: Vec<Action>, due: bool) -> Result<(), UiError> {
        self.actions(actions)?;
        self.late.want_if(due);
        if self.ui.is_busy() {
            return Ok(());
        }
        self.poll()?;
        if self.late.take(&self.ui) {
            self.refresh()?;
        }
        Ok(())
    }

    /// Handles the actions of one input event.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for action in actions {
            let Some(target) = self.nodes.target(action.node) else {
                continue;
            };
            match (target, action.kind) {
                (Target::Tabs, ActionKind::Selected(i)) => self.choose_tab(Tab::at(i))?,
                (Target::Search, ActionKind::TextChanged) => {
                    self.chosen.filter = self.ui.text(action.node)?.to_owned();
                    self.arrange(Hold::Free);
                    self.update_rows()?;
                }
                (Target::Table, ActionKind::Sorted(column, ascending)) => {
                    // (the person asks for the new order, also with the pointer on the header)
                    self.chosen.sort = (column, ascending);
                    self.arrange(Hold::Free);
                    self.update_rows()?;
                }
                (Target::Table, ActionKind::Selected(row)) => self.take_row(Some(row))?,
                (Target::Table, ActionKind::SelectionChanged) => {
                    let row = self.ui.selected_rows(action.node)?.first().copied();
                    self.take_row(row)?;
                }
                (target, ActionKind::Activated) => self.press(target)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn choose_tab(&mut self, tab: Tab) -> Result<(), UiError> {
        if tab == self.chosen.tab {
            return Ok(());
        }
        self.chosen.tab = tab;
        self.asking = None;
        self.notice = None;
        self.rows.clear();
        self.ask();
        self.rebuild()
    }

    /// Row `row` of the shown table was chosen.
    fn take_row(&mut self, row: Option<usize>) -> Result<(), UiError> {
        let before = self.chosen.clone();
        match self.chosen.tab {
            Tab::Processes => {
                let row = row.and_then(|r| self.rows.get(r)).filter(|r| !r.ended);
                self.chosen.pid = row.map(|r| r.process.pid);
            }
            Tab::Services => {
                let name = row.and_then(|r| self.shown_services().get(r).map(|s| s.name.clone()));
                self.chosen.service = name.map(|n| (n, false));
            }
            Tab::Startup => {
                let item = row.and_then(|r| self.shown_startup().get(r).cloned());
                self.chosen.service = item.map(|i| (i.name, i.app));
            }
            Tab::Performance => {}
        }
        if self.chosen != before {
            self.rebuild()?;
        }
        Ok(())
    }

    fn press(&mut self, target: Target) -> Result<(), UiError> {
        match target {
            Target::End => {
                let row = self.chosen_row().map(|r| &r.process);
                self.asking = row.map(|p| Ask::End {
                    pid: p.pid,
                    name: p.name.clone(),
                });
                self.notice = None;
            }
            Target::Cancel => self.asking = None,
            Target::Confirm => self.confirm(),
            Target::Service(action) => self.service(action),
            Target::Tabs | Target::Search | Target::Table | Target::List => {}
        }
        self.rebuild()
    }

    /// The row of the chosen process.
    pub(crate) fn chosen_row(&self) -> Option<&Row> {
        let pid = self.chosen.pid?;
        self.rows.iter().find(|r| r.process.pid == pid && !r.ended)
    }

    /// Whether the process of the question still runs: the person may have thought about it
    /// for long, and its pid may belong to another program by now.
    fn still_runs(&mut self, pid: u32, name: &str) -> bool {
        let now = self.port.snapshot();
        now.is_none_or(|s| s.processes.iter().any(|p| p.pid == pid && p.name == name))
    }

    /// The question was answered "End".
    fn confirm(&mut self) {
        match self.asking.take() {
            Some(Ask::End { pid, name }) => {
                let outcome = if self.still_runs(pid, &name) {
                    self.port.end(pid)
                } else {
                    Outcome::Gone
                };
                let name = match &outcome {
                    Outcome::IsService(service) => service.clone(),
                    _ => name,
                };
                self.notice = Some((notice_key(&outcome), name));
                self.chosen.pid = None;
                self.ask();
            }
            Some(Ask::StopApp(app)) => self.control(ServiceAction::Stop, app, true),
            None => {}
        }
    }

    /// A service button: an app's background program is stopped after the window's own
    /// question; a system service goes to the task service, which asks in the system dialog.
    fn service(&mut self, action: ServiceAction) {
        let Some((name, app)) = self.chosen.service.clone() else {
            return;
        };
        if app && action == ServiceAction::Stop {
            self.asking = Some(Ask::StopApp(name));
            self.notice = None;
            return;
        }
        self.control(action, name, app);
    }

    fn control(&mut self, action: ServiceAction, name: String, app: bool) {
        match self.port.control(action, &name, app) {
            Some(outcome) => {
                self.notice = Some((notice_key(&outcome), name));
                self.ask();
            }
            None => {
                self.notice = Some(("tasks.notice.waiting", name.clone()));
                self.waiting = Some(name);
            }
        }
    }

    /// Takes the answer to a service change once it came (the binary calls this on every
    /// turn of its loop); `true` when the window changed.
    pub fn poll(&mut self) -> Result<bool, UiError> {
        let Some(name) = self.waiting.clone() else {
            return Ok(false);
        };
        let Some(outcome) = self.port.answered() else {
            return Ok(false);
        };
        self.waiting = None;
        self.notice = Some((notice_key(&outcome), name));
        self.ask();
        self.rebuild().map(|()| true)
    }
}
