//! The Store's state (APP-RULES §2 `state.rs`): pure data, serialisable, no I/O.
//!
//! One `Store` holds everything the views show; [`crate::update`] changes it.

use crate::catalog::Catalog;
use crate::error::StoreError;
use std::collections::BTreeMap;

/// The areas of the Store (DESKTOP-SPEC §7.3, nav list and tabs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Area {
    /// Recommendations and components (the board "Store").
    Discover,
    /// Apps by category.
    Categories,
    /// Search results for the current query.
    Search,
    /// The app page (`store.open`).
    AppPage,
    /// Installed apps.
    Installed,
    /// Updates: system and apps.
    Updates,
    /// Install a package file from a stick or folder.
    InstallFile,
    /// Drives and folders with a signed catalogue.
    OfflineSources,
    /// Account (optional).
    Account,
}

/// The lifecycle state of one operation (install / update / remove).
#[derive(Debug, Clone, PartialEq)]
pub enum OpState {
    /// Running; `None` = no percentage known yet.
    Running(Option<f32>),
    /// Finished successfully.
    Done,
    /// Failed.
    Failed,
}

/// What is currently in flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpKind {
    /// Installing.
    Install,
    /// Updating.
    Update,
    /// Removing (kept data or not is remembered by the caller).
    Remove,
    /// Going back to the version before the last update (`store.rollback.confirm`).
    Rollback,
}

impl OpKind {
    /// The catalog key naming the kind (progress text and cancel dialog).
    pub fn key(self) -> &'static str {
        match self {
            Self::Install => "store.app.install",
            Self::Update => "store.app.update",
            Self::Remove => "store.app.remove",
            Self::Rollback => "store.app.rollback",
        }
    }
}

/// One in-flight operation.
#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    /// What kind.
    pub kind: OpKind,
    /// Per-app state.
    pub states: BTreeMap<String, OpState>,
    /// When the store ran out of space: the app that needs it (drives
    /// `store.free.*`).
    pub no_space_for: Option<String>,
    /// The part of the installation that runs, once it named itself: an app's download
    /// and then the launcher's check and unpacking, a runtime component's every phase.
    pub phase: Option<crate::component::OpPhase>,
}

impl Operation {
    /// A new operation for one app.
    pub fn started(kind: OpKind, app: &str) -> Self {
        let mut states = BTreeMap::new();
        states.insert(app.to_string(), OpState::Running(None));
        Self {
            kind,
            states,
            no_space_for: None,
            phase: None,
        }
    }

    /// The state of one app in this operation.
    pub fn state(&self, app: &str) -> Option<&OpState> {
        self.states.get(app)
    }
}

/// Where the catalogue and the device are right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Surface {
    /// Loading the catalogue.
    Loading,
    /// Catalogue ready.
    Ready,
    /// Offline: only installed apps and offline sources are shown.
    Offline,
    /// Error with its reason (message key).
    Error {
        /// The `store.error.*` catalog key explaining the cause.
        key: String,
    },
}

impl Surface {
    /// Whether a catalogue is usable in this surface.
    pub fn has_catalog(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

/// An installed app as the launcher reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    /// Package id.
    pub id: String,
    /// Installed version.
    pub version: String,
    /// Installed size in bytes, when known.
    pub size: Option<u64>,
    /// How a person knows it; `None`: the launcher is of an earlier version and does not say.
    pub about: Option<About>,
}

/// What the launcher tells of an installed app for a person (`launcher.about`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    /// Its name in the Store's language, from its signed manifest.
    pub name: String,
    /// Its program is part of the system: [`InstalledApp::size`] is not what it takes.
    pub in_system: bool,
    /// Bytes of the person's data in it alone, when measured.
    pub data: Option<u64>,
}

/// The size of an installed app with its origin ([`Store::installed_size`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstalledSize {
    /// What the app takes on this device, as the launcher reports it.
    Measured(u64),
    /// The installed size the signed catalogue names for this version (without the
    /// person's data).
    Catalogue(u64),
    /// The program is part of the system: only the person's data in it is its own, as far as
    /// the launcher measured it.
    InSystem(Option<u64>),
}

/// One selectable entry of the "what can be freed" list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeEntry {
    /// Stable id (`trash`, `temp`, `old-updates`, `staging`, `store-packages`).
    pub id: String,
    /// Bytes it would free, when known (the board shows `—` for unknown).
    pub size: Option<u64>,
    /// Whether it is selected (default: on, like the board).
    pub selected: bool,
}

/// The "not enough space" data of the surface on the board.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FreeSpace {
    /// The selectable items (drives `store.free.item` / `store.free.go`).
    pub entries: Vec<FreeEntry>,
    /// Bytes required by the blocked install (None = `—`).
    pub required: Option<u64>,
    /// Bytes free (None = `—`).
    pub available: Option<u64>,
    /// The launcher was asked what can be freed and has not answered yet ([`crate::patience`]).
    pub awaited: bool,
}

impl FreeSpace {
    /// Sum of the selected entries (the board recomputes it per click).
    pub fn selected_total(&self) -> u64 {
        self.entries
            .iter()
            .filter(|f| f.selected)
            .map(|f| f.size.unwrap_or_default())
            .sum()
    }
}

/// The catalogue and where it came from.
#[derive(Debug, Clone, Default)]
pub struct CatalogState {
    /// The data (`None` until the first successful load).
    pub data: Option<Catalog>,
    /// True when the catalogue signature was verified.
    pub verified: bool,
    /// The store server did not answer: the data is an earlier copy or the image's own.
    pub unreached: bool,
    /// Directory the catalogue was read from (packages sit next to it).
    pub dir: Option<String>,
    /// Drives and folders found as offline sources.
    pub sources: Vec<crate::source::FoundSource>,
    /// The Linux area of the service `foreign`: decides which runtime components of the
    /// catalogue are installed.
    pub runtime: crate::component::Runtime,
}

/// The state of the Store.
#[derive(Debug, Clone)]
pub struct Store {
    /// The current area.
    pub area: Area,
    /// The app whose app page is open (area == AppPage).
    pub open_app: Option<String>,
    /// The area the app page was opened from (back goes there, CLICKS `store.back`).
    pub back_to: Option<Area>,
    /// The chosen category on the Categories page.
    pub category: Option<String>,
    /// The questions of the app page (removal, going back) and the versions of the open
    /// app; drive the confirmation dialogs and the card "Versions".
    pub page: crate::versions::PageAsks,
    /// Current search query.
    pub query: String,
    /// Which page state is shown (loading / ready / offline / error).
    pub surface: Surface,
    /// The catalogue.
    pub catalog: CatalogState,
    /// Installed apps from the launcher.
    pub installed: Vec<InstalledApp>,
    /// The in-flight operation (install/update/remove).
    pub operation: Option<Operation>,
    /// The "not enough space" list.
    pub free: FreeSpace,
    /// Apps waiting in the "update all" chain (`store.update.all`).
    pub update_queue: Vec<String>,
    /// The last failure (drives the error surface and `store.log`).
    pub last_error: Option<StoreError>,
    /// Path of the last saved error report (`store.log` answer).
    pub log_saved: Option<String>,
    /// Components chosen at the installation (`apps.install_selection`).
    pub chosen: Vec<String>,
}

impl Store {
    /// A fresh store in the loading state.
    pub fn new() -> Self {
        Self {
            area: Area::Discover,
            open_app: None,
            back_to: None,
            category: None,
            query: String::new(),
            surface: Surface::Loading,
            catalog: CatalogState::default(),
            installed: Vec::new(),
            operation: None,
            free: FreeSpace::default(),
            update_queue: Vec::new(),
            last_error: None,
            log_saved: None,
            page: crate::versions::PageAsks::default(),
            chosen: Vec::new(),
        }
    }

    /// The catalogue entries chosen at the installation that are not installed yet and that this
    /// source can deliver, in catalogue order (an id the catalogue does not know is not shown).
    pub fn chosen_missing(&self) -> Vec<&crate::catalog::CatalogApp> {
        let missing = |a: &&crate::catalog::CatalogApp| self.is_chosen_missing(&a.id);
        self.apps().iter().filter(missing).collect()
    }

    /// Those of them this source has no package of: nobody can install them from here.
    pub fn chosen_absent(&self) -> Vec<&crate::catalog::CatalogApp> {
        let absent = |a: &&crate::catalog::CatalogApp| self.is_chosen_absent(&a.id);
        self.apps().iter().filter(absent).collect()
    }

    /// Was this app chosen at the installation, is it still missing, and can it be installed?
    pub fn is_chosen_missing(&self, id: &str) -> bool {
        self.is_chosen_open(id) && self.package_path(id).is_some()
    }

    /// Was this app chosen at the installation, and this source has no package of it?
    pub fn is_chosen_absent(&self, id: &str) -> bool {
        self.is_chosen_open(id) && self.package_path(id).is_none()
    }

    fn is_chosen_open(&self, id: &str) -> bool {
        self.chosen.iter().any(|c| c == id) && !self.is_installed(id)
    }

    /// An installation, update or removal runs (one app of it is still running). The backend
    /// does one after the other, so nothing else starts meanwhile: a second operation would
    /// only wait behind it and take the place of its progress and its Cancel.
    pub fn busy(&self) -> bool {
        self.operation
            .as_ref()
            .is_some_and(|o| o.states.values().any(|s| matches!(s, OpState::Running(_))))
    }

    /// Is the app (or runtime component) with this id installed?
    pub fn is_installed(&self, id: &str) -> bool {
        self.installed_app(id).is_some()
    }

    /// The installed record, if any (for a runtime component: the Linux area's).
    pub fn installed_app(&self, id: &str) -> Option<&InstalledApp> {
        self.installed
            .iter()
            .chain(&self.catalog.runtime.installed)
            .find(|a| a.id == id)
    }

    /// The size of an installed app and where the number comes from: measured by the
    /// launcher when it reports one, else the signed catalogue's figure – only for exactly
    /// the installed version (another version's size would be a guess). A program that is part
    /// of the system has none, only the person's data in it.
    pub fn installed_size(&self, id: &str) -> Option<InstalledSize> {
        let installed = self.installed_app(id)?;
        if let Some(about) = installed.about.as_ref().filter(|a| a.in_system) {
            return Some(InstalledSize::InSystem(about.data));
        }
        if let Some(bytes) = installed.size {
            return Some(InstalledSize::Measured(bytes));
        }
        let entry = self.entry(id)?;
        if entry.version.as_deref() != Some(installed.version.as_str()) {
            return None;
        }
        entry.size_installed.map(InstalledSize::Catalogue)
    }

    /// The bytes that installing `id` takes at least: the installed size by the signed
    /// catalogue. Where it names none, the weight of the package – that much must lie on the
    /// disk before anything is unpacked ([`Self::needs_more`]).
    pub fn needs(&self, id: &str) -> Option<u64> {
        let entry = self.entry(id)?;
        entry.size_installed.or(entry.size_download)
    }

    /// Whether [`Self::needs`] is only the least: the catalogue names no installed size.
    pub fn needs_more(&self, id: &str) -> bool {
        self.entry(id).is_some_and(|e| e.size_installed.is_none())
    }

    /// True when the catalogue offers a newer version than the installed one – and, for an app
    /// the person took back to the version before, a newer one than the version they left.
    pub fn update_available(&self, id: &str) -> bool {
        if self.is_component(id) {
            return self.component_update(id);
        }
        match (&self.catalog.data, self.installed_app(id)) {
            (Some(c), Some(inst)) => c.app(id).is_some_and(|a| {
                let held = self.page.held.get(id);
                a.is_update_for(&inst.version) && held.is_none_or(|v| a.is_update_for(v))
            }),
            _ => false,
        }
    }

    /// The catalogue entry of an id (accessor that keeps the views concise).
    pub fn entry(&self, id: &str) -> Option<&crate::catalog::CatalogApp> {
        self.catalog.data.as_ref().and_then(|c| c.app(id))
    }

    /// The app list of a whole catalogue (empty when none was loaded).
    pub fn apps(&self) -> &[crate::catalog::CatalogApp] {
        match &self.catalog.data {
            Some(c) => &c.apps,
            None => &[],
        }
    }

    /// The category list in catalogue order.
    pub fn categories(&self) -> Vec<&str> {
        match &self.catalog.data {
            Some(c) => c.categories(),
            None => Vec::new(),
        }
    }

    /// Whether the offline surface should also show a catalogue: it keeps the
    /// last good one but marks it as unverified-run (DESKTOP-SPEC §7.3).
    pub fn has_catalog(&self) -> bool {
        self.surface.has_catalog() && self.catalog.data.is_some()
    }
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a line of what can be freed starts selected: every one but the versions kept to go back
/// to (as the board draws them).
pub(crate) fn starts_selected(id: &str) -> bool {
    id != "old-updates"
}

/// The board's list, all sizes `—`: it stands in for an answer of the launcher that takes long
/// ([`Store::free_items_late`]).
pub(crate) fn default_free_entries() -> Vec<FreeEntry> {
    let line = |id: &str| FreeEntry {
        id: id.to_string(),
        size: None,
        selected: starts_selected(id),
    };
    ["trash", "temp", "old-updates"].map(line).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{CatalogApp, Loc, Source};

    fn catalog_with(id: &str, version: &str) -> Catalog {
        let loc = |s: &str| Loc {
            ar: s.into(),
            en: s.into(),
            de: None,
        };
        Catalog {
            format_version: crate::catalog::FORMAT_VERSION,
            generated: None,
            news: None,
            components: Vec::new(),
            apps: vec![CatalogApp {
                id: id.into(),
                name: loc("Media"),
                summary: loc("s"),
                description: loc("d"),
                publisher: "p".into(),
                category: "media".into(),
                icon: "media".into(),
                source: Source::Ultar,
                version: Some(version.into()),
                size_download: None,
                size_installed: None,
                file_types: Vec::new(),
                permissions: Vec::new(),
                requires: Vec::new(),
                pin: crate::catalog::PackagePin {
                    package: None,
                    sha256: None,
                },
            }],
        }
    }

    #[test]
    fn update_compare_uses_installed_version() {
        let mut s = Store::new();
        s.catalog.data = Some(catalog_with("media", "2.0.0"));
        assert!(!s.update_available("media"));
        s.installed.push(InstalledApp {
            id: "media".into(),
            version: "1.0.0".into(),
            size: None,
            about: None,
        });
        assert!(s.update_available("media"));
        s.installed[0].version = "2.0.0".into();
        assert!(!s.update_available("media"));
        assert!(s.is_installed("media"));
        assert!(!s.is_installed("other"));
    }

    #[test]
    fn free_total_follows_selection() {
        let mut s = Store::new();
        s.free.entries = vec![
            FreeEntry {
                id: "trash".into(),
                size: Some(10),
                selected: true,
            },
            FreeEntry {
                id: "temp".into(),
                size: Some(5),
                selected: false,
            },
            FreeEntry {
                id: "old".into(),
                size: None,
                selected: true,
            },
        ];
        assert_eq!(s.free.selected_total(), 10);
        s.free.entries[1].selected = true;
        assert_eq!(s.free.selected_total(), 15);
    }

    #[test]
    fn surface_catalog_presence() {
        assert!(!Surface::Loading.has_catalog());
        assert!(Surface::Ready.has_catalog());
        assert!(!Surface::Offline.has_catalog());
        assert!(!Surface::Error { key: String::new() }.has_catalog());
    }
}
