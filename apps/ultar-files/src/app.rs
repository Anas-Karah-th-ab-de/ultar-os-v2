//! The loop glue: one window (or the desktop surface) with its state, its file system view,
//! its ports and its background work. The binary feeds it actions and keys; tests do the
//! same without a compositor.

use crate::action::{Effect, Target};
use crate::fs::copy::Cancel;
use crate::fs::{trash, AreaId, Fs, FsError, Loc};
use crate::jobs::{self, JobMsg, ThumbMsg};
use crate::model::{Dialog, Drive, Item, Running, State};
use crate::service::{ForeignPort, LauncherPort, Mounted, PickPort, VolumesPort};
use crate::update;
use crate::view::{self, Built};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use ultar_ui::event::{Action, ActionKind, Event, Key};
use ultar_ui::ui::{Ui, UiError};
use ultar_ui::widgets::{Label, Preview, Toast, Tone};

/// Which surface the app shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A Files window.
    Window,
    /// The desktop icons.
    Desk,
}

/// Id of the app's toast.
const TOAST: u32 = 1;

/// The services of the app.
pub struct Ports {
    /// The app launcher.
    pub launcher: Box<dyn LauncherPort>,
    /// The drive service.
    pub volumes: Box<dyn VolumesPort>,
    /// The service for apps from other systems.
    pub foreign: Box<dyn ForeignPort>,
    /// Where a picker says what was chosen.
    pub pick: Box<dyn PickPort>,
    /// The device mesh ("Send to device").
    pub mesh: Box<dyn crate::service::MeshPort>,
}

/// One Files surface.
pub struct App {
    /// The widget tree (the binary swaps it into its window).
    pub ui: Ui,
    /// The state.
    pub state: State,
    pub(crate) fs: Arc<Fs>,
    pub(crate) root: Option<std::path::PathBuf>,
    pub(crate) ports: Ports,
    pub(crate) mode: Mode,
    pub(crate) built: Built,
    pub(crate) clock: fn() -> i64,
    pub(crate) job: Option<Receiver<JobMsg>>,
    pub(crate) thumbs: Option<Receiver<ThumbMsg>>,
    /// Make thumbnails on the calling thread (tests).
    pub inline_work: bool,
    /// How often the tree was built (diagnosis, tests: an idle turn builds nothing).
    pub(crate) builds: u64,
    /// The folder and view the tree shows, with the scroll offset of its items.
    pub(crate) shown: Option<(Loc, crate::model::ViewMode)>,
    /// A picker gave its answer: the window closes.
    pub(crate) done: bool,
}

/// Seconds since 1970 from the system clock.
pub fn system_clock() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl App {
    /// An app over `fs` (`root`: where the areas are, to see new drives) showing `uri` (or
    /// the first place).
    pub fn new(
        ui: Ui,
        fs: Fs,
        root: Option<std::path::PathBuf>,
        ports: Ports,
        mode: Mode,
        uri: Option<&str>,
    ) -> Result<App, UiError> {
        let areas = fs.areas();
        let places: Vec<AreaId> = areas
            .iter()
            .filter(|a| !matches!(a, AreaId::Trash | AreaId::Drive(_) | AreaId::Desktop))
            .cloned()
            .collect();
        let has_trash = areas.contains(&AreaId::Trash);
        let first = match mode {
            Mode::Desk => Loc::root(AreaId::Desktop),
            Mode::Window => places
                .first()
                .cloned()
                .map_or(Loc::root(AreaId::Home), Loc::root),
        };
        let mut app = App {
            ui,
            state: State::new(places, has_trash, first),
            fs: Arc::new(fs),
            root,
            ports,
            mode,
            built: Built::default(),
            clock: system_clock,
            job: None,
            thumbs: None,
            inline_work: false,
            builds: 0,
            shown: None,
            done: false,
        };
        app.poll_drives();
        let action = uri.and_then(|u| app.take_uri(u));
        app.reload();
        if let Some(action) = action {
            let effects = app.uri_action(action);
            app.apply(effects);
        }
        app.rebuild()?;
        Ok(app)
    }

    /// Shows dates in the person's order (`region.format.date`, from the app launcher's
    /// environment); the tree is built again only when the order differs.
    pub fn set_date_order(&mut self, order: ultar_i18n::datefmt::DateOrder) -> Result<(), UiError> {
        if self.state.outside.date_order == order {
            return Ok(());
        }
        self.state.outside.date_order = order;
        self.rebuild()
    }

    /// Reads the URI the window was started with: the place to show, a picker request
    /// (`?pick=…&ticket=…`: a window becomes the picker, without trash) or an action of the
    /// desktop's menus (returned; never together with a request).
    fn take_uri(&mut self, uri: &str) -> Option<crate::uri::UriAction> {
        let (uri, pick) = ultar_bus::messages::filepick::split_request(uri);
        if let (Mode::Window, Some((purpose, ticket))) = (self.mode, pick) {
            self.state.has_trash = false;
            self.state.outside.pick = Some(crate::pick::Pick {
                purpose,
                ticket: ticket.to_owned(),
                name: String::new(),
            });
        }
        let (uri, action) = crate::uri::split_action(uri);
        if let Some(mut loc) = crate::uri::parse(uri, &self.state.drives) {
            // "Save as": the last part of the request is the suggested name, not a folder
            if let Some(pick) = self.state.outside.pick.as_mut() {
                if pick.purpose == ultar_bus::messages::filepick::Purpose::Save {
                    pick.name = loc.parts.pop().unwrap_or_default();
                }
            }
            self.state.folder = loc;
        }
        action.filter(|_| pick.is_none())
    }

    /// Uses `clock` instead of the system clock (tests).
    pub fn with_clock(mut self, clock: fn() -> i64) -> App {
        self.clock = clock;
        self
    }

    /// A picker that gave its answer (the binary closes the window).
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// The window is closed: a picker that has not answered says "cancelled".
    pub fn closed(&mut self) {
        if self.state.outside.pick.is_some() && !self.done {
            self.apply(vec![Effect::Picked(None)]);
        }
    }

    /// The paired devices the selected file can be sent to right now ("Send to device").
    pub fn send_targets(&mut self) -> Vec<crate::service::Device> {
        self.ports.mesh.devices()
    }

    /// "Send to device": offers the one selected file to the paired device `device`.
    /// No menu shows this yet (there is no approved board for the entry).
    pub fn send_to_device(&mut self, device: &str) {
        let effects = update::send_to_device(&self.state, device);
        self.apply(effects);
    }

    /// The file system view.
    pub fn fs(&self) -> &Fs {
        &self.fs
    }

    /// What the nodes of the current tree mean.
    pub fn built(&self) -> &Built {
        &self.built
    }

    /// How often the tree was built so far.
    pub fn builds(&self) -> u64 {
        self.builds
    }

    /// Lists the folder again (search and thumbnails included).
    pub fn reload(&mut self) {
        let s = &mut self.state;
        let listed = if s.in_trash() {
            list_trash(&self.fs)
        } else {
            self.fs
                .list(&s.folder)
                .map(|v| v.into_iter().map(item).collect())
        };
        match listed {
            Ok(items) => {
                let old = std::mem::replace(&mut s.items, items);
                for i in &mut s.items {
                    i.thumb = old
                        .iter()
                        .find(|o| o.entry == i.entry)
                        .and_then(|o| o.thumb.clone());
                }
                s.error = None;
            }
            Err(e) => {
                s.items.clear();
                s.error = Some(e);
            }
        }
        let names: Vec<String> = s.items.iter().map(|i| i.entry.name.clone()).collect();
        s.selected.retain(|n| names.contains(n));
        s.search.hits = (!s.search.query.trim().is_empty()).then(|| {
            s.items
                .iter()
                .filter(|i| {
                    crate::fs::search::matches(&self.fs, &s.folder, &i.entry, &s.search.query)
                })
                .map(|i| i.entry.name.clone())
                .collect()
        });
        self.start_thumbnails();
    }

    fn start_thumbnails(&mut self) {
        let s = &self.state;
        let wanted: Vec<String> = s
            .items
            .iter()
            .filter(|i| {
                i.thumb.is_none()
                    && i.entry.kind == crate::fs::Kind::File
                    && crate::fs::thumb::is_picture_name(&i.entry.name)
            })
            .map(|i| i.entry.name.clone())
            .collect();
        if wanted.is_empty() || s.in_trash() {
            return;
        }
        let rx = jobs::thumbnails(self.fs.clone(), s.folder.clone(), wanted);
        if self.inline_work {
            while let Ok(msg) = rx.recv() {
                self.take_thumb(msg);
            }
        } else {
            self.thumbs = Some(rx);
        }
    }

    pub(crate) fn take_thumb(&mut self, (folder, name, p): ThumbMsg) -> bool {
        if folder != self.state.folder {
            return false;
        }
        let Some(item) = self.state.items.iter_mut().find(|i| i.entry.name == name) else {
            return false;
        };
        item.thumb = Preview::new(p.width, p.height, p.rgba);
        true
    }

    /// Builds the tree again from the state (focus and toast restored).
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        let focus = self
            .ui
            .focused()
            .and_then(|n| self.built.targets.get(&n).cloned());
        // The same folder in the same view keeps where its items were scrolled to.
        let here = (self.state.folder.clone(), self.state.look.view);
        let offset = match (&self.shown, self.built.scroll) {
            (Some(shown), Some(scroll)) if *shown == here => self.ui.scroll_offset(scroll).ok(),
            _ => None,
        };
        let sheet = self.built.sheet.and_then(|n| self.ui.scroll_offset(n).ok());
        self.builds += 1;
        self.built = match self.mode {
            Mode::Window => {
                let compact = self.ui.size().w <= ultar_ui::tokens::layout::COMPACT_MAX;
                view::build(&mut self.ui, &self.state, compact, &self.fs)?
            }
            Mode::Desk => view::desk::build(&mut self.ui, &self.state, &self.fs)?,
        };
        self.shown = Some(here);
        // the install sheet keeps the focus on the choice just changed (keyboard)
        let choice = matches!(
            focus,
            Some(Target::ForeignInternet | Target::ForeignLan | Target::ForeignFolder(_))
        );
        if let Some(n) = focus.and_then(|t| self.built.node(&t)) {
            if self.state.dialog.is_none() || choice {
                let _ = self.ui.focus(n);
            }
        }
        if let (Some(n), Some(offset)) = (self.built.sheet, sheet) {
            let _ = self.ui.set_scroll_offset(n, offset);
        }
        // after the focus (focusing the tall table would show its top)
        if let (Some(scroll), Some(offset)) = (self.built.scroll, offset) {
            let _ = self.ui.set_scroll_offset(scroll, offset);
        }
        if let Some(n) = &self.state.notice {
            let label = Label::key_with(n.key, &[("name", &n.name)]);
            let label = match label {
                Label::Key { key, mut args } => {
                    args.push((
                        "count".to_owned(),
                        ultar_ui::widgets::LabelArg::Int(n.count),
                    ));
                    Label::Key { key, args }
                }
                other => other,
            };
            let mut toast = Toast::new(TOAST, Tone::Neutral, label);
            if n.undo {
                toast = toast.action(Label::key("files.cmd.undo"));
            }
            self.ui.show_toast(toast)?;
        }
        Ok(())
    }

    /// Handles the actions of one input event (`key_input`: it was a key press).
    pub fn actions(&mut self, actions: Vec<Action>, key_input: bool) -> Result<(), UiError> {
        let mut effects = Vec::new();
        let mut rebuild = false;
        let before = fingerprint(&self.state);
        for a in actions {
            let target = self.built.targets.get(&a.node).cloned();
            match (&target, &a.kind) {
                (_, ActionKind::ToastAction(_)) => effects.extend(update::command(
                    &mut self.state,
                    crate::action::Command::Undo,
                )),
                (_, ActionKind::ToastClosed(_)) => self.state.notice = None,
                (_, ActionKind::SelectionChanged | ActionKind::Selected(_))
                    if Some(a.node) == self.built.items =>
                {
                    self.read_selection()
                }
                (Some(Target::PickName), ActionKind::TextChanged) => self.pick_name(a.node),
                (Some(Target::Search), ActionKind::TextChanged) => {
                    effects.extend(self.searched(a.node));
                }
                (Some(Target::RenameField), ActionKind::Submitted)
                | (Some(Target::DialogOk), ActionKind::Activated)
                    if self.asks_text() =>
                {
                    effects.extend(self.confirm_rename());
                    rebuild = true;
                }
                (Some(Target::PlacesMenu), kind) => {
                    effects.extend(self.places_action(a.node, kind)?)
                }
                (Some(Target::Items), ActionKind::RowActivated(row)) => {
                    if let Some(name) = self.built.rows.get(*row).cloned() {
                        effects.extend(update::open_item(&mut self.state, &name));
                    }
                }
                (
                    Some(Target::Item(_)),
                    ActionKind::DragEnded {
                        target: Some(to), ..
                    },
                ) => effects.extend(self.dropped(*to)),
                (Some(t), kind) => {
                    let e = match self.mode {
                        Mode::Window => update::action(&mut self.state, t, kind, key_input),
                        Mode::Desk => view::desk::action(&mut self.state, t, kind, key_input),
                    };
                    effects.extend(e);
                }
                (None, ActionKind::MenuChosen(_)) => {
                    let e = update::action(&mut self.state, &Target::Items, &a.kind, key_input);
                    effects.extend(e);
                    rebuild = true;
                }
                _ => {}
            }
        }
        rebuild |= fingerprint(&self.state) != before;
        self.finish(effects, rebuild)
    }

    fn finish(&mut self, effects: Vec<Effect>, rebuild: bool) -> Result<(), UiError> {
        let changed = !effects.is_empty() || rebuild;
        let focus_items = effects.contains(&Effect::FocusItems);
        let focus_search = effects.contains(&Effect::FocusSearch);
        self.apply(effects);
        if changed {
            self.rebuild()?;
        }
        let target = if focus_search {
            self.built.search
        } else if focus_items {
            self.built.items
        } else {
            None
        };
        if let Some(n) = target {
            let _ = self.ui.focus(n);
        }
        self.sync_pick();
        Ok(())
    }

    /// A picker's "Choose" is usable exactly while there is something to hand over (the
    /// selection changes without a new tree).
    fn sync_pick(&mut self) {
        if let Some(ok) = self.built.pick_ok {
            let nothing = crate::pick::target(&self.state).is_none();
            let _ = self.ui.set_disabled(ok, nothing);
        }
    }

    /// Key presses the widgets did not use (shortcuts). Without keys nothing happens: the
    /// binary calls this every turn of its loop.
    pub fn keys(&mut self, events: Vec<Event>) -> Result<(), UiError> {
        if events.is_empty() {
            return Ok(());
        }
        let mut effects = Vec::new();
        for e in events {
            if let Event::Key { key, modifiers } = e {
                self.read_selection();
                let had_dialog = self.state.dialog.is_some();
                effects.extend(update::key(&mut self.state, key, modifiers));
                if key == Key::Escape
                    || had_dialog != self.state.dialog.is_some()
                    || self.state.notice.is_some()
                {
                    effects.push(Effect::FocusItems);
                }
            }
        }
        // the selection may have changed (select all, Escape): the tiles or rows show it
        let changed = !effects.is_empty() || !self.tree_shows_selection();
        self.finish(effects, changed)
    }

    /// The names the tree shows as selected: the marked tiles (grid) or the marked rows of
    /// the table (list), in the order shown.
    fn selected_in_tree(&self) -> Vec<String> {
        if !self.built.item_nodes.is_empty() {
            return self
                .built
                .item_nodes
                .iter()
                .filter(|(n, _)| self.ui.is_item_selected(*n).unwrap_or(false))
                .map(|(_, name)| name.clone())
                .collect();
        }
        match self.built.items {
            Some(t) => self
                .ui
                .selected_rows(t)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|r| self.built.rows.get(r).cloned())
                .collect(),
            None => Vec::new(),
        }
    }

    /// `true` when the tree shows exactly the selection of the state (as sets; names the
    /// tree does not show, such as those hidden by a search, do not count). A difference
    /// that a rebuild cannot remove would otherwise rebuild the tree on every key.
    fn tree_shows_selection(&self) -> bool {
        let shown: std::collections::BTreeSet<&String> = self
            .built
            .item_nodes
            .iter()
            .map(|(_, n)| n)
            .chain(self.built.rows.iter())
            .collect();
        let want: std::collections::BTreeSet<String> = self
            .state
            .selected
            .iter()
            .filter(|n| shown.contains(n))
            .cloned()
            .collect();
        let tree: std::collections::BTreeSet<String> =
            self.selected_in_tree().into_iter().collect();
        want == tree
    }

    pub(crate) fn read_selection(&mut self) {
        let names = self.selected_in_tree();
        update::select(&mut self.state, names);
    }

    /// "Save as": the name typed into the picker's field (kept, nothing is rebuilt).
    fn pick_name(&mut self, field: ultar_ui::ui::NodeId) {
        let text = self.ui.text(field).unwrap_or_default().to_owned();
        if let Some(pick) = self.state.outside.pick.as_mut() {
            pick.name = text;
        }
    }

    fn searched(&mut self, field: ultar_ui::ui::NodeId) -> Vec<Effect> {
        let text = self.ui.text(field).unwrap_or_default().to_owned();
        update::search(&mut self.state, &text)
    }

    /// A dialog with the one text field is open (a new name, or an archive's password).
    fn asks_text(&self) -> bool {
        let dialog = &self.state.dialog;
        matches!(dialog, Some(Dialog::Rename(_) | Dialog::Password(_)))
    }

    fn confirm_rename(&mut self) -> Vec<Effect> {
        let Some(field) = self.built.rename else {
            return Vec::new();
        };
        let text = self.ui.text(field).unwrap_or_default().to_owned();
        let effects = update::rename(&mut self.state, &text);
        if effects.is_empty() && self.state.dialog.is_some() {
            let _ = self
                .ui
                .set_error(field, Some(Label::key("files.error.bad_name")));
        }
        effects
    }
}

/// What the tree shows besides the selection (a change means: build it again).
fn fingerprint(s: &State) -> String {
    format!(
        "{:?}{:?}{:?}{:?}{:?}{:?}{}{}{}",
        s.folder,
        s.dialog,
        s.look.view,
        s.look.sort,
        s.notice,
        s.error,
        s.job.is_some(),
        s.edit.clipboard.is_some(),
        s.search.query
    )
}

fn item(entry: crate::fs::Entry) -> Item {
    Item {
        entry,
        trashed: None,
        thumb: None,
    }
}

fn list_trash(fs: &Fs) -> Result<Vec<Item>, FsError> {
    Ok(trash::list(fs)?
        .into_iter()
        .map(|t| Item {
            entry: crate::fs::Entry {
                name: t.id.clone(),
                kind: t.kind,
                size: t.size,
                modified: t.deleted,
                mode: 0,
            },
            trashed: Some(t),
            thumb: None,
        })
        .collect())
}

pub(crate) fn drive_of(m: &Mounted) -> Option<Drive> {
    let last = m.uri.trim_end_matches('/').rsplit('/').next()?;
    crate::fs::check_name(last).ok()?;
    Some(Drive {
        id: m.id.clone(),
        name: m.name.clone(),
        uri: m.uri.trim_end_matches('/').to_owned(),
        area: AreaId::Drive(last.to_owned()),
        internal: m.internal,
    })
}

/// Marks the running job (used by [`App::apply`]).
pub(crate) fn running(kind: crate::model::JobKind, cancel: Cancel) -> Running {
    Running {
        kind,
        progress: Default::default(),
        cancel,
    }
}
