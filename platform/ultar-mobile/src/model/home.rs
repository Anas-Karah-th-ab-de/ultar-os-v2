//! How the person arranged the home screen (OFFEN-PLAN 11.15): the order of the grid, the
//! favourites row (dock) and folders. A long press on an app opens its menu (open, favourites,
//! earlier/later, new folder, into a folder, out of the folder); "All apps" lists every app
//! by name; an app is also moved by dragging it (`super::drag`). The arrangement is kept per
//! person in the shell's state folder (`home`, plain lines, checked when read: a damaged file
//! gives the standard arrangement).

use super::apps::App;
use super::{Mobile, Screen};
use std::path::{Path, PathBuf};

/// Most folders.
pub const MAX_FOLDERS: usize = 6;
/// Most apps in one folder.
pub const MAX_IN_FOLDER: usize = 16;
/// Most apps in the favourites row.
pub const MAX_DOCK: usize = 4;
/// Longest folder name in characters.
pub const NAME_LIMIT: usize = 24;
/// Most entries of the order kept.
const MAX_ORDER: usize = 512;
/// Longest app id accepted from the file.
const ID_LIMIT: usize = 128;
/// First line of the file.
const HEADER: &str = "ULTAR-HOME 1";

/// One place of the grid as arranged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// An app (its id).
    App(String),
    /// A folder (its id).
    Folder(u32),
}

/// A folder of apps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// Its id (stays when it is renamed).
    pub id: u32,
    /// Its name (empty: "Folder <n>" in the language).
    pub name: String,
    /// The apps in it, in order.
    pub apps: Vec<String>,
}

/// The person's arrangement.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Layout {
    /// The grid's order (apps not named here come after, in the launcher's order).
    pub order: Vec<Entry>,
    /// The folders.
    pub folders: Vec<Folder>,
}

/// What a place of the grid shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// An app.
    App(App),
    /// A folder with its installed apps (the first few draw its sign).
    Folder(Folder),
}

/// The entries of an app's menu (long press; ids of the menu items).
pub mod menu {
    /// Open the app.
    pub const OPEN: u32 = 1;
    /// Into the favourites row.
    pub const TO_DOCK: u32 = 2;
    /// Out of the favourites row.
    pub const FROM_DOCK: u32 = 3;
    /// One place earlier.
    pub const EARLIER: u32 = 4;
    /// One place later.
    pub const LATER: u32 = 5;
    /// A new folder with this app.
    pub const NEW_FOLDER: u32 = 6;
    /// Out of its folder.
    pub const OUT: u32 = 7;
    /// The app's page in the Store (as `apps.app` of the desktop, OFFEN-PLAN 11.15).
    pub const DETAILS: u32 = 8;
    /// The Store's removal dialog of the app (apps of the system cannot be removed).
    pub const REMOVE: u32 = 9;
    /// Into folder n: `INTO + n`.
    pub const INTO: u32 = 100;
}

impl Layout {
    /// The folder `id`.
    pub fn folder(&self, id: u32) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }

    pub(crate) fn folder_mut(&mut self, id: u32) -> Option<&mut Folder> {
        self.folders.iter_mut().find(|f| f.id == id)
    }

    /// The folder holding `app`.
    pub fn folder_of(&self, app: &str) -> Option<u32> {
        self.folders
            .iter()
            .find(|f| f.apps.iter().any(|a| a == app))
            .map(|f| f.id)
    }

    /// The grid as shown: `apps` installed, `dock` not repeated, folders in their place.
    pub fn items(&self, apps: &[App], dock: &[String]) -> Vec<Item> {
        let installed = |id: &str| apps.iter().find(|a| a.id == id);
        let free = |id: &str| !dock.iter().any(|d| d == id) && self.folder_of(id).is_none();
        let mut out = Vec::new();
        let mut placed: Vec<&str> = Vec::new();
        let mut folders: Vec<u32> = Vec::new();
        for entry in &self.order {
            match entry {
                Entry::App(id) => {
                    if let Some(app) = installed(id).filter(|_| free(id)) {
                        if !placed.contains(&id.as_str()) {
                            placed.push(&app.id);
                            out.push(Item::App(app.clone()));
                        }
                    }
                }
                Entry::Folder(fid) => {
                    if let Some(f) = self.shown_folder(*fid, apps) {
                        if !folders.contains(fid) {
                            folders.push(*fid);
                            out.push(Item::Folder(f));
                        }
                    }
                }
            }
        }
        for f in &self.folders {
            if !folders.contains(&f.id) {
                if let Some(f) = self.shown_folder(f.id, apps) {
                    out.push(Item::Folder(f));
                }
            }
        }
        for app in apps {
            if free(&app.id) && !placed.contains(&app.id.as_str()) {
                out.push(Item::App(app.clone()));
            }
        }
        out
    }

    /// The folder with only its installed apps (`None` when none of them is installed).
    fn shown_folder(&self, id: u32, apps: &[App]) -> Option<Folder> {
        let f = self.folder(id)?;
        let inside: Vec<String> = f
            .apps
            .iter()
            .filter(|a| apps.iter().any(|x| &x.id == *a))
            .cloned()
            .collect();
        (!inside.is_empty()).then(|| Folder {
            apps: inside,
            ..f.clone()
        })
    }

    /// The order as entries of what the grid shows now (so that a move has a place to go).
    pub(crate) fn settle(&mut self, apps: &[App], dock: &[String]) {
        self.order = self
            .items(apps, dock)
            .into_iter()
            .map(|i| match i {
                Item::App(a) => Entry::App(a.id),
                Item::Folder(f) => Entry::Folder(f.id),
            })
            .collect();
    }

    /// Moves `app` one place towards the start (`earlier`) or the end of the grid.
    pub fn shift(&mut self, app: &str, earlier: bool, apps: &[App], dock: &[String]) -> bool {
        self.settle(apps, dock);
        let Some(at) = self.order.iter().position(|e| e == &Entry::App(app.into())) else {
            return false;
        };
        let to = if earlier {
            at.checked_sub(1)
        } else {
            Some(at + 1).filter(|t| *t < self.order.len())
        };
        let Some(to) = to else { return false };
        self.order.swap(at, to);
        true
    }

    /// Puts `app` into a new folder at its place; `None` when no more folders may be made.
    pub fn new_folder(&mut self, app: &str, apps: &[App], dock: &[String]) -> Option<u32> {
        if self.folders.len() >= MAX_FOLDERS {
            return None;
        }
        self.settle(apps, dock);
        let id = self.folders.iter().map(|f| f.id).max().map_or(1, |m| m + 1);
        let at = self.order.iter().position(|e| e == &Entry::App(app.into()));
        self.take_out(app);
        self.folders.push(Folder {
            id,
            name: String::new(),
            apps: vec![app.to_owned()],
        });
        let entry = Entry::Folder(id);
        match at {
            Some(at) => self.order.insert(at.min(self.order.len()), entry),
            None => self.order.push(entry),
        }
        Some(id)
    }

    /// Puts `app` into folder `id` (at its end); `false` when it is full or gone.
    pub fn into_folder(&mut self, app: &str, id: u32) -> bool {
        if self
            .folder(id)
            .is_none_or(|f| f.apps.len() >= MAX_IN_FOLDER)
        {
            return false;
        }
        self.take_out(app);
        if let Some(f) = self.folder_mut(id) {
            f.apps.push(app.to_owned());
        }
        true
    }

    /// Takes `app` out of its folder and puts it right after the folder; an empty folder goes.
    pub fn out_of_folder(&mut self, app: &str) -> bool {
        let Some(id) = self.folder_of(app) else {
            return false;
        };
        self.take_out(app);
        let at = self.order.iter().position(|e| e == &Entry::Folder(id));
        let entry = Entry::App(app.to_owned());
        match at {
            Some(at) => self.order.insert(at + 1, entry),
            None => self.order.push(entry),
        }
        self.drop_empty();
        true
    }

    /// Renames folder `id` (control characters dropped, at most [`NAME_LIMIT`] characters).
    pub fn rename(&mut self, id: u32, name: &str) {
        let clean: String = name
            .chars()
            .filter(|c| !c.is_control())
            .take(NAME_LIMIT)
            .collect();
        if let Some(f) = self.folder_mut(id) {
            f.name = clean;
        }
    }

    /// Takes `app` out of every folder and the order.
    pub(crate) fn take_out(&mut self, app: &str) {
        for f in &mut self.folders {
            f.apps.retain(|a| a != app);
        }
        self.order.retain(|e| e != &Entry::App(app.into()));
    }

    pub(crate) fn drop_empty(&mut self) {
        let empty: Vec<u32> = self
            .folders
            .iter()
            .filter(|f| f.apps.is_empty())
            .map(|f| f.id)
            .collect();
        self.folders.retain(|f| !f.apps.is_empty());
        self.order
            .retain(|e| !matches!(e, Entry::Folder(id) if empty.contains(id)));
    }
}

fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= ID_LIMIT
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// The file's text of `layout` and `dock`.
pub fn write(layout: &Layout, dock: &[String]) -> String {
    let mut out = format!("{HEADER}\n");
    for d in dock {
        out.push_str(&format!("dock {d}\n"));
    }
    for f in &layout.folders {
        // the name last: it may hold spaces
        out.push_str(&format!(
            "folder {} {} {}\n",
            f.id,
            f.apps.join(","),
            f.name
        ));
    }
    for e in &layout.order {
        match e {
            Entry::App(id) => out.push_str(&format!("app {id}\n")),
            Entry::Folder(id) => out.push_str(&format!("place {id}\n")),
        }
    }
    out
}

/// The arrangement in `text` (`None`: not such a file; anything doubtful is left out).
pub fn read(text: &str) -> Option<(Layout, Vec<String>)> {
    let mut lines = text.lines();
    if lines.next()? != HEADER {
        return None;
    }
    let (mut layout, mut dock) = (Layout::default(), Vec::new());
    for line in lines.take(MAX_ORDER + MAX_FOLDERS + MAX_DOCK) {
        let (word, rest) = line.split_once(' ')?;
        match word {
            "dock" if id_ok(rest) && dock.len() < MAX_DOCK && !dock.iter().any(|d| d == rest) => {
                dock.push(rest.to_owned());
            }
            "app" if id_ok(rest) => layout.order.push(Entry::App(rest.to_owned())),
            "place" => layout.order.push(Entry::Folder(rest.parse().ok()?)),
            "folder" if layout.folders.len() < MAX_FOLDERS => {
                let mut parts = rest.splitn(3, ' ');
                let id: u32 = parts.next()?.parse().ok()?;
                let list = parts.next()?;
                let apps: Vec<String> = list
                    .split(',')
                    .filter(|a| id_ok(a))
                    .take(MAX_IN_FOLDER)
                    .map(str::to_owned)
                    .collect();
                let mut f = Folder {
                    id,
                    name: String::new(),
                    apps,
                };
                let name = parts.next().unwrap_or("");
                f.name = name
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(NAME_LIMIT)
                    .collect();
                if !f.apps.is_empty() && layout.folder(id).is_none() {
                    layout.folders.push(f);
                }
            }
            _ => {}
        }
    }
    layout.order.truncate(MAX_ORDER);
    Some((layout, dock))
}

/// The file of `user` in the state folder `dir` (`None` without a folder or a plain name).
pub fn file(dir: Option<&Path>, user: Option<&str>) -> Option<PathBuf> {
    let dir = dir?;
    let user = user.unwrap_or(NOBODY);
    id_ok(user).then(|| dir.join(user).join("home"))
}

/// The folder of a phone that does not know whose home screen it shows: before it told people
/// apart, or without an account.
const NOBODY: &str = "default";
/// Most files taken over from [`NOBODY`].
const MAX_OWN: usize = 64;

fn is_account(user: &str) -> bool {
    user != NOBODY && user.starts_with(|c: char| c.is_ascii_lowercase()) && id_ok(user)
}

/// Deletes what is kept for `user` (their account was removed).
pub fn forget(dir: Option<&Path>, user: &str) {
    if let Some(dir) = dir.filter(|_| is_account(user)) {
        let _ = std::fs::remove_dir_all(dir.join(user));
    }
}

/// What the phone kept in [`NOBODY`] becomes `user`'s, the first administrator – like the files and
/// the apps' data (`ultar-launcher`, `people`) –, as far as they have nothing of the kind. `true`:
/// something did.
pub fn adopt(dir: Option<&Path>, user: &str) -> bool {
    let Some(dir) = dir.filter(|_| is_account(user)) else {
        return false;
    };
    let (before, own) = (dir.join(NOBODY), dir.join(user));
    let Ok(entries) = std::fs::read_dir(&before) else {
        return false;
    };
    let mut any = false;
    for entry in entries.flatten().take(MAX_OWN) {
        let to = own.join(entry.file_name());
        let file = entry.file_type().is_ok_and(|t| t.is_file());
        if file && std::fs::symlink_metadata(&to).is_err() {
            let made = std::fs::create_dir_all(&own);
            any |= made
                .and_then(|()| std::fs::rename(entry.path(), &to))
                .is_ok();
        }
    }
    let _ = std::fs::remove_dir_all(before);
    any
}

/// Reads the arrangement of `file` (`None`: none kept or not readable).
pub fn load(file: &Path) -> Option<(Layout, Vec<String>)> {
    let meta = std::fs::symlink_metadata(file).ok()?;
    // a small regular file only
    if !meta.file_type().is_file() || meta.len() > 64 * 1024 {
        return None;
    }
    read(&std::fs::read_to_string(file).ok()?)
}

/// Keeps the arrangement in `file` (written beside and moved into place).
pub fn save(file: &Path, layout: &Layout, dock: &[String]) -> bool {
    let Some(dir) = file.parent() else {
        return false;
    };
    let part = file.with_extension("part");
    std::fs::create_dir_all(dir).is_ok()
        && std::fs::write(&part, write(layout, dock)).is_ok()
        && std::fs::rename(&part, file).is_ok()
}

impl Mobile {
    /// The grid as arranged: apps and folders.
    pub fn grid_items(&self) -> Vec<Item> {
        self.launcher
            .layout
            .items(&self.launcher.apps, &self.launcher.dock)
    }

    /// Every installed app by its shown name (`shown`), for "All apps".
    pub fn all_apps(&self, shown: impl Fn(&App) -> String) -> Vec<App> {
        let mut all = self.launcher.apps.clone();
        all.sort_by_cached_key(|a| shown(a).to_lowercase());
        all
    }

    /// The installed apps of folder `id`.
    pub fn folder_apps(&self, id: u32) -> Vec<App> {
        let Some(f) = self.launcher.layout.folder(id) else {
            return Vec::new();
        };
        f.apps.iter().filter_map(|a| self.app(a)).cloned().collect()
    }

    /// Opens folder `id`.
    pub fn open_folder(&mut self, id: u32) {
        if self.launcher.layout.folder(id).is_some() {
            self.launcher.folder = Some(id);
            self.go(Screen::Folder);
        }
    }

    /// Carries out entry `item` of the menu of `app`; `true` when the arrangement changed.
    pub fn app_menu(&mut self, app: &str, item: u32) -> bool {
        let l = &mut self.launcher;
        let changed = match item {
            menu::TO_DOCK if l.dock.len() < MAX_DOCK && !l.dock.iter().any(|d| d == app) => {
                l.layout.take_out(app);
                l.layout.drop_empty();
                l.dock.push(app.to_owned());
                true
            }
            menu::FROM_DOCK if l.dock.iter().any(|d| d == app) => {
                l.dock.retain(|d| d != app);
                l.layout.order.push(Entry::App(app.to_owned()));
                true
            }
            menu::EARLIER | menu::LATER => {
                l.layout.shift(app, item == menu::EARLIER, &l.apps, &l.dock)
            }
            menu::NEW_FOLDER => l.layout.new_folder(app, &l.apps, &l.dock).is_some(),
            menu::OUT => l.layout.out_of_folder(app),
            n if n >= menu::INTO => {
                let id = l
                    .layout
                    .folders
                    .get((n - menu::INTO) as usize)
                    .map(|f| f.id);
                id.is_some_and(|id| l.layout.into_folder(app, id))
            }
            _ => false,
        };
        // a folder that emptied closes
        if self.screen == Screen::Folder
            && self
                .launcher
                .folder
                .is_none_or(|id| self.launcher.layout.folder(id).is_none())
        {
            self.go(Screen::Home);
        }
        if changed {
            self.launcher.dirty = true;
        }
        changed
    }

    /// The person's arrangement from the file (standard when none is kept).
    pub fn restore_home(&mut self, file: Option<&Path>) {
        if let Some((layout, dock)) = file.and_then(load) {
            self.launcher.layout = layout;
            if !dock.is_empty() {
                self.launcher.dock = dock;
            }
        }
    }
}

/// Standard folder-name key (the name is empty until the person gives one).
pub const FOLDER_KEY: &str = "mobile.folder.default";

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
