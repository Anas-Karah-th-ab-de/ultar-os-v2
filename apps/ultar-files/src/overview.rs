//! The pages of the Explorer besides a folder (boards ExplorerStart, ExplorerDevice,
//! CompactExplorer; OFFEN-PLAN 9.3/9.4): the start page with pinned folders and recently used
//! files, "This device" with one tile per storage and how full it is, the hits of a search
//! everywhere, and the preview pane at the end side. Pure state and its changes; the trees are
//! in `view::overview`.

use crate::action::Effect;
use crate::fs::{AreaId, Fs, Kind, Loc};
use crate::model::State;
use crate::start::Start;
use ultar_i18n::arabic;

/// What the main part of the window shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// The folder of [`State::folder`].
    #[default]
    Folder,
    /// The start page (`files.start`).
    Start,
    /// "This device" (`files.device`).
    Device,
    /// The hits of a search everywhere (`files.scope`).
    Found,
    /// The person's shares (`files.shared`, OFFEN-PLAN 9.5).
    Shared,
}

impl Page {
    /// i18n key of its title; `None`: the folder says its own name.
    pub fn title(self) -> Option<&'static str> {
        match self {
            Page::Folder => None,
            Page::Start => Some("files.start"),
            Page::Device => Some("files.device"),
            Page::Found => Some("files.found"),
            Page::Shared => Some("files.shared"),
        }
    }
}

/// How full one storage is (`files.volume`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Storage {
    /// Its root: the home area for the device's own storage, else a drive's area.
    pub root: AreaId,
    /// Bytes in all and free (`None`: not measured).
    pub space: Option<(u64, u64)>,
}

/// The state of the pages.
#[derive(Debug, Default)]
pub struct Over {
    /// What the main part shows.
    pub page: Page,
    /// The page a search everywhere began on: shown again when its text is gone.
    pub from: Page,
    /// Pinned folders and recently used files.
    pub start: Start,
    /// The preview pane is shown (`files.preview`).
    pub preview: bool,
    /// The search looks everywhere, not only in the folder (`files.scope`).
    pub everywhere: bool,
    /// The hits of the search everywhere, each with whether it is a folder.
    pub found: Vec<(Loc, bool)>,
    /// The storages of "This device".
    pub storages: Vec<Storage>,
    /// Items whose name begins with a dot are shown too (`files.cmd.hidden`).
    pub hidden: bool,
    /// Names in the folder that are not shown for that reason.
    pub unseen: Vec<String>,
    /// The encrypted drives that are put in and closed (`files.locked`).
    pub closed: Vec<crate::service::Closed>,
    /// The encrypted drive that was opened from here: shown as soon as it is there.
    pub opening: Option<String>,
    /// The rows of the drives, each with "Eject".
    pub rows: ultar_ui::ui::Rows,
}

/// Most hits of a search everywhere.
pub const MAX_FOUND: usize = 200;
/// Most items looked at by one search everywhere.
const MAX_SEEN: usize = 20_000;
/// Deepest folder a search everywhere goes into.
const MAX_DEPTH: usize = 12;

/// Whether the search looks in every place: so chosen, or the page shown is no folder, which has
/// nothing "here".
pub fn looks_everywhere(s: &State) -> bool {
    s.sides.over.everywhere || s.sides.over.page != Page::Folder
}

/// Shows `page` (the folder stays what back and forward know).
pub fn show(s: &mut State, page: Page) -> Vec<Effect> {
    s.sides.over.page = page;
    s.selected.clear();
    s.search = Default::default();
    match page {
        // the storages (on a phone the start page shows them too) and the hits are read anew
        Page::Device | Page::Found | Page::Start | Page::Shared => vec![Effect::Reload],
        Page::Folder => Vec::new(),
    }
}

/// The storages: the device's own (the home area's file system) and every drive.
pub fn storages(fs: &Fs, s: &State) -> Vec<Storage> {
    let mut out = vec![Storage {
        root: AreaId::Home,
        space: space(fs, &AreaId::Home),
    }];
    for d in &s.drives {
        out.push(Storage {
            root: d.area.clone(),
            space: space(fs, &d.area),
        });
    }
    out
}

/// Bytes in all and free of the file system of `area`.
pub fn space(fs: &Fs, area: &AreaId) -> Option<(u64, u64)> {
    let dir = fs.dir(&Loc::root(area.clone())).ok()?;
    let st = rustix::fs::fstatvfs(&dir).ok()?;
    let block = st.f_frsize.max(1);
    Some((st.f_blocks * block, st.f_bavail * block))
}

/// The items of every place and drive whose name matches `query` (Arabic as the search in a
/// folder), breadth first, links not followed, at most [`MAX_FOUND`].
pub fn everywhere(fs: &Fs, roots: &[AreaId], query: &str) -> Vec<(Loc, bool)> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut queue: std::collections::VecDeque<Loc> = roots.iter().cloned().map(Loc::root).collect();
    let mut seen = 0;
    while let Some(folder) = queue.pop_front() {
        let Ok(entries) = fs.list(&folder) else {
            continue;
        };
        for e in entries {
            seen += 1;
            if seen > MAX_SEEN || found.len() >= MAX_FOUND {
                return found;
            }
            if e.name.starts_with('.') {
                continue;
            }
            let Ok(loc) = folder.child(&e.name) else {
                continue;
            };
            if arabic::search_matches(&e.name, query) {
                found.push((loc.clone(), e.kind == Kind::Folder));
            }
            if e.kind == Kind::Folder && loc.parts.len() < MAX_DEPTH {
                queue.push_back(loc);
            }
        }
    }
    found
}

/// The places a search everywhere looks in: the granted areas and the drives.
pub fn roots(s: &State) -> Vec<AreaId> {
    let mut roots: Vec<AreaId> = s.places.to_vec();
    roots.extend(s.drives.iter().map(|d| d.area.clone()));
    roots
}

/// Opens a hit, a recently used file or a pinned folder: a folder is shown, a file's folder is
/// shown with the file selected.
pub fn reveal(s: &mut State, loc: &Loc, folder: bool) -> Vec<Effect> {
    if folder {
        return crate::update::go(s, loc.clone());
    }
    let (Some(parent), Some(name)) = (loc.parent(), loc.name()) else {
        return Vec::new();
    };
    let name = name.to_owned();
    let mut effects = crate::update::go(s, parent);
    s.selected = vec![name];
    effects.push(Effect::FocusItems);
    effects
}
