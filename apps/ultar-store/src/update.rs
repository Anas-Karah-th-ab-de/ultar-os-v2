//! Clicks and answers → state + commands (APP-RULES §2 `update.rs`): pure
//! logic, testable without a screen. The view calls [`Store::act`] for every
//! user action; the shell feeds [`StoreEvent`] answers back. Nothing here
//! touches I/O.

use crate::action::{Command, StoreAction, StoreEvent};
use crate::error::{BackendError, StoreError};
use crate::state::{
    default_free_entries, starts_selected, Area, FreeEntry, FreeSpace, InstalledApp, OpKind,
    OpState, Operation, Store, Surface,
};

impl Store {
    /// Handles one user action; returns the commands the shell must run.
    pub fn act(&mut self, action: StoreAction) -> Vec<Command> {
        match action {
            StoreAction::Area(area) => self.act_area(area),
            StoreAction::Category(cat) => {
                self.query.clear();
                self.category = Some(cat);
                self.area = Area::Categories;
                self.open_app = None;
                Vec::new()
            }
            StoreAction::Search(q) => self.act_search(q),
            StoreAction::SearchClear => {
                self.query.clear();
                self.area = Area::Discover;
                Vec::new()
            }
            StoreAction::More => Vec::new(),
            StoreAction::Open(app) => self.open_app_page(app),
            StoreAction::Back => {
                // Returns to the list the page was opened from; the list is
                // still there with the same query (CLICKS `store.back`).
                self.area = self.back_to.take().unwrap_or(Area::Discover);
                self.open_app = None;
                Vec::new()
            }
            action if self.busy() && starts_operation(&action) => {
                // one after the other (the buttons say so while one runs); a confirmed
                // removal (or way back) is dropped with its question
                self.page.remove = None;
                self.page.rollback = None;
                Vec::new()
            }
            action @ (StoreAction::Rollback(_)
            | StoreAction::RollbackConfirmed(_)
            | StoreAction::RollbackCancelled) => self.act_rollback(action),
            action => self.act_operations(action),
        }
    }

    /// `store.area`: the areas of the nav, the tabs and the more menu.
    fn act_area(&mut self, area: Area) -> Vec<Command> {
        self.query.clear();
        self.category = None;
        self.area = area;
        self.open_app = None;
        self.back_to = None;
        match area {
            Area::Installed | Area::Updates => vec![Command::ReloadInstalled],
            Area::OfflineSources => vec![Command::DiscoverSources],
            _ => Vec::new(),
        }
    }

    /// `store.search`: live search; an empty query shows Discover again.
    fn act_search(&mut self, query: String) -> Vec<Command> {
        self.query = query;
        if self.query.is_empty() {
            if self.area == Area::Search {
                self.area = Area::Discover;
            }
        } else {
            self.area = Area::Search;
        }
        Vec::new()
    }

    /// `store.open`: the app page, remembering where it came from.
    fn open_app_page(&mut self, app: String) -> Vec<Command> {
        if self.area != Area::AppPage {
            self.back_to = Some(if self.area == Area::Search && !self.query.is_empty() {
                Area::Search
            } else {
                self.area
            });
            self.open_app = Some(app.clone());
            self.area = Area::AppPage;
            // an installed app shows its versions: the launcher keeps them
            if self.is_installed(&app) {
                return vec![Command::History(app)];
            }
        }
        Vec::new()
    }

    /// `store.rollback*`: the question first, then the launcher (which asks an administrator
    /// itself). Only the version the launcher named can be gone back to.
    fn act_rollback(&mut self, action: StoreAction) -> Vec<Command> {
        match action {
            StoreAction::Rollback(app) => {
                if self.page.rollback_version(&app).is_some() {
                    self.page.rollback = Some(app);
                }
                Vec::new()
            }
            StoreAction::RollbackConfirmed(app) => {
                let asked = self.page.rollback.take();
                if asked.as_deref() != Some(app.as_str())
                    || self.page.rollback_version(&app).is_none()
                {
                    return Vec::new();
                }
                self.operation = Some(Operation::started(OpKind::Rollback, &app));
                vec![Command::Rollback(app)]
            }
            _ => {
                self.page.rollback = None;
                Vec::new()
            }
        }
    }

    /// Install/update/remove and the surfaces around them.
    fn act_operations(&mut self, action: StoreAction) -> Vec<Command> {
        match action {
            StoreAction::Launch(app) => vec![Command::Launch(app)],
            StoreAction::Install(app) => {
                let kind = if self.is_installed(&app) {
                    OpKind::Update
                } else {
                    OpKind::Install
                };
                self.begin_op(kind, &app)
            }
            StoreAction::UpdateAll => {
                self.update_queue = self
                    .apps()
                    .iter()
                    // only what this source can deliver: an entry without a package would
                    // stop the chain
                    .filter(|a| self.update_available(&a.id) && self.package_path(&a.id).is_some())
                    // a runtime component is a large download an administrator confirms:
                    // never part of a chain, only the person's own click
                    .filter(|a| !self.is_component(&a.id))
                    .map(|a| a.id.clone())
                    .collect();
                self.next_in_queue()
            }
            StoreAction::Remove(app) if ultar_brand::base_apps::is_base_app(&app) => {
                // a base app of the system: never removed (no button is shown for it)
                Vec::new()
            }
            StoreAction::Remove(app) => {
                // Dangerous action: the confirmation dialog comes first
                // (keep the data or delete it), nothing is removed yet.
                self.page.remove = Some(app.clone());
                vec![Command::AskRemove(app)]
            }
            StoreAction::RemoveConfirmed { app, keep_data } => {
                self.page.remove = None;
                self.operation = Some(Operation::started(OpKind::Remove, &app));
                vec![Command::Uninstall { app, keep_data }]
            }
            StoreAction::RemoveCancelled => {
                self.page.remove = None;
                Vec::new()
            }
            StoreAction::Cancel => match self.operation.take() {
                Some(op) => {
                    self.free = FreeSpace::default();
                    self.update_queue.clear();
                    vec![Command::CancelOp { kind: op.kind }]
                }
                None => Vec::new(),
            },
            action => self.act_surfaces(action),
        }
    }

    /// The surface actions: retry, log, offline sources and freeing space.
    fn act_surfaces(&mut self, action: StoreAction) -> Vec<Command> {
        match action {
            StoreAction::Retry => self.load_again(),
            StoreAction::Log => match &self.last_error {
                Some(e) => vec![Command::SaveLog {
                    report: self.report_text(e),
                }],
                None => Vec::new(),
            },
            StoreAction::OpenStorage => vec![Command::OpenStorage],
            StoreAction::Offline => {
                self.area = Area::OfflineSources;
                self.open_app = None;
                vec![Command::DiscoverSources]
            }
            StoreAction::UseSource(dir) => vec![Command::UseSource(dir)],
            StoreAction::FreeItem(id) => {
                if let Some(f) = self.free.entries.iter_mut().find(|f| f.id == id) {
                    f.selected = !f.selected;
                }
                Vec::new()
            }
            StoreAction::FreeGo => {
                let ids: Vec<String> = self
                    .free
                    .entries
                    .iter()
                    .filter(|f| f.selected)
                    .map(|f| f.id.clone())
                    .collect();
                let resume = self.operation.as_ref().and_then(|o| o.no_space_for.clone());
                vec![Command::Free { ids, resume }]
            }
            StoreAction::FreeCancel => {
                // Cancels the installation; nothing is freed (CLICKS).
                let kind = self
                    .operation
                    .as_ref()
                    .map(|o| o.kind)
                    .unwrap_or(OpKind::Install);
                self.operation = None;
                self.free = FreeSpace::default();
                vec![Command::CancelOp { kind }]
            }
            StoreAction::InstallFile(path) => {
                self.operation = Some(Operation::started(OpKind::Install, &path));
                vec![Command::Install {
                    app: path.clone(),
                    path,
                    catalog_permissions: None,
                    needs: None,
                }]
            }
            // Handled one level up; unreachable here.
            _ => Vec::new(),
        }
    }

    /// `store.retry`: the server may take its time to answer, so the press is seen at once –
    /// unless an installation runs, whose progress would be hidden.
    fn load_again(&mut self) -> Vec<Command> {
        if !self.busy() {
            self.surface = Surface::Loading;
        }
        vec![Command::ReloadCatalog]
    }

    /// Starts an install/update if the catalogue carries the package file and
    /// every requirement is installed.
    fn begin_op(&mut self, kind: OpKind, app: &str) -> Vec<Command> {
        let Some(entry) = self.entry(app) else {
            return Vec::new();
        };
        let missing = entry.requires.iter().any(|r| !self.is_installed(r));
        if missing {
            // The requirement is named on the app page; installing it is the
            // user's click there. Nothing starts yet.
            return Vec::new();
        }
        if let Some(cmds) = self.begin_component(kind, app) {
            return cmds;
        }
        match self.package_path(app) {
            Some(path) => {
                self.operation = Some(Operation::started(kind, app));
                vec![Command::Install {
                    app: app.to_string(),
                    path,
                    catalog_permissions: self.catalog_permissions(app),
                    needs: self.needs(app),
                }]
            }
            None => vec![Command::PackageMissing(app.to_string())],
        }
    }

    /// Continues the "update all" chain; empty when it is done.
    fn next_in_queue(&mut self) -> Vec<Command> {
        match self.update_queue.first() {
            Some(app) => {
                let app = app.clone();
                self.begin_op(OpKind::Update, &app)
            }
            None => Vec::new(),
        }
    }

    /// Automatic app updates (`updates.auto_apps`): when allowed and nothing is in flight,
    /// start the update-all chain. Off — or a running operation — only offers updates on the
    /// Updates page; the caller gates `allowed` on the window and the metered connection.
    pub fn auto_update(&mut self, allowed: bool) -> Vec<Command> {
        if !allowed
            || !self.has_catalog()
            || self.operation.is_some()
            || !self.update_queue.is_empty()
        {
            return Vec::new();
        }
        self.act(StoreAction::UpdateAll)
    }

    /// The package file the catalogue offers for this app (offline first).
    pub fn package_path(&self, app: &str) -> Option<String> {
        let file = self.entry(app)?.pin.package.clone()?;
        let dir = self.catalog.dir.as_deref()?;
        Some(format!("{dir}/{file}"))
    }

    /// The permission ids the signed catalogue entry of `app` shows; the launcher's answer
    /// to the installation is compared with them (OFFEN-PLAN 2.12).
    pub fn catalog_permissions(&self, app: &str) -> Option<Vec<String>> {
        self.entry(app)
            .map(|e| e.permissions.iter().map(|p| p.id.clone()).collect())
    }

    /// Feeds one answer from the shell back into the state.
    pub fn event(&mut self, ev: StoreEvent) -> Vec<Command> {
        match ev {
            StoreEvent::CatalogLoaded(loaded) => self.catalog_loaded(loaded),
            StoreEvent::Reached(reached) => {
                self.catalog.unreached = !reached;
                Vec::new()
            }
            StoreEvent::Held(held) => {
                self.page.held = held;
                Vec::new()
            }
            StoreEvent::Installed(list) => self.installed_arrived(list),
            StoreEvent::Runtime(area) => {
                self.set_runtime(area);
                Vec::new()
            }
            StoreEvent::Phase { app, phase } => self.goes_on(&app, None, Some(phase)),
            StoreEvent::Progress { app, percent } => self.goes_on(&app, percent, None),
            StoreEvent::OperationDone { app, result } => self.operation_done(app, result),
            StoreEvent::FreeItems(items, required, available) => {
                self.apply_free_items(items, required, available)
            }
            StoreEvent::Freed { freed, resumed } => {
                let _ = freed;
                match resumed {
                    Some(app) => {
                        self.free = FreeSpace::default();
                        self.begin_op(OpKind::Install, &app)
                    }
                    None => Vec::new(),
                }
            }
            StoreEvent::Sources(found) => {
                self.catalog.sources = found;
                Vec::new()
            }
            StoreEvent::Removed(app) => {
                self.installed.retain(|a| a.id != app);
                if let Some(op) = self.operation.as_mut() {
                    op.states.insert(app, OpState::Done);
                }
                Vec::new()
            }
            StoreEvent::LogSaved { path } => {
                self.log_saved = Some(path);
                Vec::new()
            }
            StoreEvent::History(history) => self.history_arrived(history),
        }
    }

    /// The installed apps. A page opened from outside (`store://app/<id>`, "Details in Store")
    /// was there before this first answer: only now is it known that its app has versions.
    fn installed_arrived(&mut self, list: Vec<InstalledApp>) -> Vec<Command> {
        self.installed = list;
        let open = self.open_app.clone().filter(|app| self.is_installed(app));
        match open {
            Some(app) if self.page.history_of(&app).is_none() => vec![Command::History(app)],
            _ => Vec::new(),
        }
    }

    /// The versions of an app: kept only for the page still open (an answer for another app is
    /// old).
    fn history_arrived(&mut self, history: crate::versions::AppHistory) -> Vec<Command> {
        if self.open_app.as_deref() == Some(history.app.as_str()) {
            self.page.history = Some(history);
        }
        Vec::new()
    }

    /// The launcher has not said yet what can be freed, and that takes longer than a moment: the
    /// board's lines stand in for its answer. `true`: the page changed.
    pub fn free_items_late(&mut self) -> bool {
        let late = self.free.awaited && self.free.entries.is_empty();
        if late {
            self.free.entries = default_free_entries();
        }
        late
    }

    /// Replaces the free list with the launcher's numbers, keeping the user's
    /// selection per item id (a new item starts as the board draws it).
    fn apply_free_items(
        &mut self,
        items: Vec<FreeEntry>,
        required: Option<u64>,
        available: Option<u64>,
    ) -> Vec<Command> {
        let previous = std::mem::take(&mut self.free.entries);
        self.free.entries = items
            .into_iter()
            .map(|f| {
                let selected = previous
                    .iter()
                    .find(|s| s.id == f.id)
                    .map_or_else(|| starts_selected(&f.id), |s| s.selected);
                FreeEntry {
                    id: f.id,
                    size: f.size,
                    selected,
                }
            })
            .collect();
        self.free.required = required;
        self.free.available = available;
        self.free.awaited = false;
        Vec::new()
    }

    /// The catalogue load answer: Ready, Offline or Error (never a fake list).
    fn catalog_loaded(
        &mut self,
        loaded: Result<crate::source::LoadedCatalog, StoreError>,
    ) -> Vec<Command> {
        match loaded {
            Ok(cat) => {
                self.catalog.verified = cat.verified;
                self.catalog.dir = cat.dir;
                let mut data = cat.catalog;
                crate::component::merge_offered(&mut data);
                self.catalog.data = Some(data);
                self.refresh_runtime();
                self.surface = Surface::Ready;
                self.last_error = None;
                vec![Command::ReloadInstalled]
            }
            Err(err) => {
                self.last_error = Some(err.clone());
                if err.is_offline() {
                    self.surface = Surface::Offline;
                } else {
                    self.surface = Surface::Error {
                        key: err.message_key().to_string(),
                    };
                }
                // Offline and error surfaces still show what is installed.
                vec![Command::ReloadInstalled]
            }
        }
    }

    /// The operation on an app got further: how much of it is done, or a new phase of it.
    fn goes_on(
        &mut self,
        app: &str,
        percent: Option<f32>,
        phase: Option<crate::component::OpPhase>,
    ) -> Vec<Command> {
        if let Some(op) = self.operation.as_mut() {
            if let Some(state) = op.states.get_mut(app) {
                *state = OpState::Running(percent);
                if phase.is_some() {
                    op.phase = phase;
                }
            }
        }
        Vec::new()
    }

    /// The outcome of an operation: success, no-space (free list), or reason.
    fn operation_done(&mut self, app: String, result: Result<(), StoreError>) -> Vec<Command> {
        match result {
            Ok(()) => {
                if let Some(op) = self.operation.as_mut() {
                    op.states.insert(app.clone(), OpState::Done);
                }
                self.free = FreeSpace::default();
                self.operation = None;
                // Update-all continues with the next app; otherwise refresh.
                self.update_queue.retain(|a| *a != app);
                if !self.update_queue.is_empty() {
                    return self.next_in_queue();
                }
                let mut cmds = vec![Command::ReloadInstalled];
                // the open page shows the versions as they are now
                if let Some(open) = self.open_app.clone().filter(|o| *o == app) {
                    cmds.push(Command::History(open));
                }
                cmds
            }
            Err(StoreError::Backend(BackendError::NoSpace {
                required,
                available,
            })) => {
                if let Some(op) = self.operation.as_mut() {
                    op.no_space_for = Some(app.clone());
                    op.states.insert(app.clone(), OpState::Failed);
                }
                self.free.required = required;
                self.free.available = available;
                self.free.awaited = true;
                let needs = self.needs(&app);
                vec![Command::FreeItems {
                    for_app: Some(app),
                    needs,
                }]
            }
            Err(err) => {
                if let Some(op) = self.operation.as_mut() {
                    op.states.insert(app, OpState::Failed);
                }
                // a package refused for its permissions was removed again: the list of
                // installed apps changed (an update is gone, too)
                let reload = matches!(
                    err,
                    StoreError::Backend(BackendError::PermissionsExceedCatalog { .. })
                );
                self.last_error = Some(err);
                if reload {
                    vec![Command::ReloadInstalled]
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// The text `store.log` saves: the error with its key and the current surface.
    fn report_text(&self, e: &StoreError) -> String {
        format!(
            "ultar-store error report\nsurface: {:?}\narea: {:?}\nerror: {}\n",
            self.surface, self.area, e
        )
    }
}

/// Actions that start an installation, update or removal of their own.
pub(crate) fn starts_operation(action: &StoreAction) -> bool {
    matches!(
        action,
        StoreAction::Install(_)
            | StoreAction::UpdateAll
            | StoreAction::InstallFile(_)
            | StoreAction::Remove(_)
            | StoreAction::RemoveConfirmed { .. }
            | StoreAction::Rollback(_)
            | StoreAction::RollbackConfirmed(_)
    )
}

/// The hits for the current query (views and tests).
pub use crate::search::visible_results;
