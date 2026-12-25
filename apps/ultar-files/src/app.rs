//! The loop glue: one window (or the desktop surface) with its state, its file system view,
//! its ports and its background work. The binary feeds it actions and keys; tests do the
//! same without a compositor.

use crate::action::{Effect, Target};
use crate::fs::copy::Cancel;
use crate::fs::{trash, AreaId, Fs, FsError, Loc};
use crate::jobs::{self, JobMsg, ThumbMsg};
use crate::model::{Dialog, Item, Offer, Running, State};
use crate::service::{ForeignPort, LauncherPort, PickPort, VolumesPort};
use crate::update;
use crate::view::{self, Built};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use ultar_ui::event::{Action, ActionKind, Event, Key};
use ultar_ui::ui::{Ui, UiError};
use ultar_ui::widgets::{Label, Preview, Toast, Tone};

mod carry;
mod drives;
mod outer;
mod pages;
mod selection;
mod sides;
mod text;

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
    /// The file broker and a paired device as a place (separated areas, shares; `crate::outer`).
    pub places: Box<dyn crate::service::PlacesPort>,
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
    /// Copies out of separated areas, drags between windows, the look at the folder.
    pub(crate) between: carry::Between,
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
            between: carry::Between::default(),
        };
        app.poll_drives();
        app.state.outside.devices = app.ports.mesh.devices();
        // a picker shows the person's own places only
        if app.state.outside.pick.is_none() && mode == Mode::Window {
            app.state.outside.outer.areas = app.ports.places.areas();
            // "Share with ▸" ticks who has an item already
            app.read_shares();
        }
        app.state.sides.over.start = crate::start::Start::load(&app.fs);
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
        let (uri, within) = ultar_bus::messages::filepick::split_places(uri);
        let (uri, asker) = ultar_bus::messages::filepick::split_asker(uri);
        let (uri, pick) = ultar_bus::messages::filepick::split_request(uri);
        if let (Mode::Window, Some((purpose, ticket))) = (self.mode, pick) {
            self.state.places.trash = false;
            self.state.outside.pick = Some(crate::pick::Pick {
                purpose,
                ticket: ticket.to_owned(),
                asker: asker.map(str::to_owned),
                name: String::new(),
                local: None,
                within: within.map(|w| w.into_iter().map(str::to_owned).collect()),
            });
            self.only_offered();
        }
        let (uri, action) = crate::uri::split_action(uri);
        if let Some(mut loc) = crate::uri::parse(uri, &self.state.drives) {
            // "Save as": the last part of the request is the suggested name, not a folder
            if let Some(pick) = self.state.outside.pick.as_mut() {
                if pick.purpose == ultar_bus::messages::filepick::Purpose::Save {
                    pick.name = loc.parts.pop().unwrap_or_default();
                    self.state.outside.naming = true;
                }
            }
            if (self.state.outside.pick.as_ref()).is_none_or(|p| p.offers(&loc.area)) {
                self.state.folder = loc;
            }
        }
        if pick.is_some() {
            self.start_beside_a_file();
            return None;
        }
        // the address of a file shows its folder with the file selected
        let file = self.is_file(&self.state.folder);
        action.or(file.then_some(crate::uri::UriAction::Show))
    }

    /// A choice that takes only some places shows only those, and starts in one of them.
    fn only_offered(&mut self) {
        let Some(pick) = &self.state.outside.pick else {
            return;
        };
        self.state.places.areas.retain(|a| pick.offers(a));
        self.state.drives.retain(|d| pick.offers(&d.area));
        if !pick.offers(&self.state.folder.area) {
            let first = (self.state.places.areas.first().cloned())
                .or_else(|| self.state.drives.first().map(|d| d.area.clone()));
            if let Some(area) = first {
                self.state.folder = Loc::root(area);
            }
        }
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

    /// "Send to device": offers the one selected file to the paired device `device` (the
    /// entries of the submenu "Send to device" in the context menu of the items).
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
        self.looked_at();
        let mut unseen = Vec::new();
        let hidden = self.state.sides.over.hidden;
        let listed = if self.state.folder.area.is_outer() {
            self.list_outer().map(|v| v.into_iter().map(item).collect())
        } else if self.state.in_trash() {
            list_trash(&self.fs)
        } else {
            let all = self.fs.list(&self.state.folder);
            all.map(|v| pages::shown_items(v, hidden, &mut unseen))
        };
        let s = &mut self.state;
        s.sides.over.unseen = unseen;
        match listed {
            Ok(items) => {
                // pictures made before stay with their unchanged item: looked up by name (one
                // pass, not one search of the old list per item – a folder of 50,000 items
                // would otherwise take seconds)
                let mut old: std::collections::HashMap<String, Item> =
                    std::mem::replace(&mut s.items, items)
                        .into_iter()
                        .map(|o| (o.entry.name.clone(), o))
                        .collect();
                for i in &mut s.items {
                    if let Some(o) = old.remove(&i.entry.name) {
                        if o.entry == i.entry {
                            i.thumb = o.thumb;
                        }
                    }
                }
                s.error = None;
            }
            Err(e) => {
                s.items.clear();
                s.error = Some(e);
            }
        }
        let names: std::collections::HashSet<&str> =
            s.items.iter().map(|i| i.entry.name.as_str()).collect();
        s.selected.retain(|n| names.contains(n.as_str()));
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
        self.reload_other();
        self.reload_pages();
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
        let [sheet, side] =
            [self.built.sheet, self.built.side].map(|n| self.ui.scroll_offset(n?).ok());
        let menu_open = self.ui.menu_owner().is_some();
        self.state.look.touch = self.ui.input_mode() == ultar_ui::tokens::InputMode::Touch;
        self.builds += 1;
        self.built = match self.mode {
            Mode::Window => {
                let compact = self.ui.size().w <= ultar_ui::tokens::layout::COMPACT_MAX;
                view::build(&mut self.ui, &self.state, compact, &self.fs)?
            }
            Mode::Desk => view::desk::build(&mut self.ui, &self.state, &self.fs)?,
        };
        self.build_text()?;
        self.built.menus_for = self.state.selected.clone();
        self.shown = Some(here);
        // a dialog with choices keeps the focus on the one just changed (keyboard)
        let choice = focus.as_ref().is_some_and(selection::keeps_focus);
        if let Some(n) = focus.and_then(|t| self.built.node(&t)) {
            if self.state.dialog.is_none() || choice {
                let _ = self.ui.focus(n);
            }
        }
        for (node, offset) in [(self.built.sheet, sheet), (self.built.side, side)] {
            if let (Some(n), Some(offset)) = (node, offset) {
                let _ = self.ui.set_scroll_offset(n, offset);
            }
        }
        // after the focus (focusing the tall table would show its top)
        if let (Some(scroll), Some(offset)) = (self.built.scroll, offset) {
            let _ = self.ui.set_scroll_offset(scroll, offset);
        }
        self.reveal_selected();
        self.sync_pick();
        self.show_notice()?;
        self.show_offer(menu_open)
    }

    /// The notice of the state as a toast.
    fn show_notice(&mut self) -> Result<(), UiError> {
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
        let (actions, mut rebuild) = self.text_actions(actions)?;
        let before = self.goes_on(&actions);
        if self.is_space_on_items(&actions, key_input) {
            let effects = self.space_glance(actions);
            return self.finish(effects, true);
        }
        for a in actions {
            let target = self.built.targets.get(&a.node).cloned();
            match (&target, &a.kind) {
                (_, ActionKind::ToastAction(_)) => effects.extend(self.undo()),
                (_, ActionKind::ToastClosed(_)) => self.state.notice = None,
                (_, ActionKind::SelectionChanged | ActionKind::Selected(_))
                    if Some(a.node) == self.built.items =>
                {
                    self.read_selection()
                }
                (Some(t), ActionKind::TextChanged) => effects.extend(self.typed(t, a.node)),
                (Some(Target::RenameField), ActionKind::Submitted)
                | (Some(Target::DialogOk), ActionKind::Activated)
                    if self.asks_text() =>
                {
                    effects.extend(self.confirm_rename());
                    rebuild = true;
                }
                (Some(t @ (Target::PlacesMenu | Target::More)), kind) => {
                    effects.extend(self.menu_button(a.node, t, kind)?)
                }
                (
                    Some(t @ (Target::Items | Target::OtherSide)),
                    kind @ (ActionKind::Selected(_)
                    | ActionKind::RowActivated(_)
                    | ActionKind::DoubleActivated),
                ) => effects.extend(self.row_action(t, kind)),
                (
                    Some(Target::Item(_) | Target::Items),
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
        self.sync_menus();
        Ok(())
    }

    /// A picker's "Choose" is usable exactly while there is something to hand over (the
    /// selection changes without a new tree); "Save as" says beside it why a name cannot be
    /// used.
    fn sync_pick(&mut self) {
        if let Some(ok) = self.built.pick_ok {
            let nothing = crate::pick::target(&self.state).is_none();
            let _ = self.ui.set_disabled(ok, nothing);
        }
        self.pick_hint();
    }

    /// Key presses the widgets did not use (shortcuts). Without keys nothing happens: the
    /// binary calls this every turn of its loop.
    pub fn keys(&mut self, events: Vec<Event>) -> Result<(), UiError> {
        if events.is_empty() {
            return Ok(());
        }
        let mut effects = Vec::new();
        let before = fingerprint(&self.state);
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
        // the selection may have changed (select all, Escape): the tiles or rows show it; a
        // shortcut may have changed what the tree shows without an effect (Ctrl+1, Ctrl+2)
        let changed = !effects.is_empty()
            || !self.tree_shows_selection()
            || fingerprint(&self.state) != before;
        self.finish(effects, changed)
    }
}

/// What the tree shows besides the selection (a change means: build it again).
fn fingerprint(s: &State) -> String {
    format!(
        "{:?}{:?}{:?}{:?}{:?}{:?}{}{}{}{}",
        s.folder,
        s.dialog,
        s.look.view,
        s.look.sort,
        s.notice,
        s.error,
        s.job.is_some(),
        s.edit.clipboard.is_some(),
        s.search.query,
        crate::panes::fingerprint(s)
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

/// Marks the running job (used by [`App::apply`]).
pub(crate) fn running(kind: crate::model::JobKind, cancel: Cancel) -> Running {
    Running {
        kind,
        progress: Default::default(),
        cancel,
    }
}
