//! Runtime components in the Store: „Linux programs“, „Windows programs“ and „Android
//! apps“ are add-ons, not part of the base system (`docs/archiv/integration/ultar-foreign.md`,
//! „Der Linux-Bereich als Komponente“).
//!
//! An entry is shown only when the signed catalogue really offers the component for this
//! device (`[[component]]` with both files pinned). Installing one downloads its two files
//! into the person's Downloads area ([`fetch`]), checks them, and hands them to the service
//! `foreign` ([`install`]), which checks the signature again against the device's built-in
//! keys, asks an administrator in the system dialog and unpacks. The Store never unpacks
//! anything itself and never answers the administrator's question.
//!
//! This module is the model's side: what the service says about the Linux area, which
//! entries count as installed, and which can be installed without taking a part away.

pub mod check;
pub mod fetch;
pub mod install;
#[cfg(feature = "bus")]
pub mod port;
pub mod segments;

use crate::action::Command;
use crate::catalog::{Catalog, Source};
use crate::state::{InstalledApp, OpKind, Operation, Store};
pub use ultar_catalog::component::{version_key, Component};

/// What the service `foreign` says about the Linux area (`foreign.runtime_state`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RuntimeArea {
    /// The area is installed („Linux programs“).
    pub installed: bool,
    /// Its version (empty when not installed).
    pub version: String,
    /// The space it takes in bytes.
    pub size_bytes: u64,
    /// It has „Windows programs“ (Wine).
    pub windows: bool,
    /// It has „Android apps“.
    pub android: bool,
}

/// The Linux area as the Store knows it.
#[derive(Debug, Clone, Default)]
pub struct Runtime {
    /// The service's answer; `None`: the service was not reached (nothing can be handed
    /// over, so no component is offered for installation).
    pub area: Option<RuntimeArea>,
    /// The component entries that are installed (they are no apps of the launcher: they are
    /// not started and not removed from the Store).
    pub installed: Vec<InstalledApp>,
}

/// The two files of a component, as the signed catalogue pins them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentFiles {
    /// The catalogue's directory (a stick or folder, or the cache of the store server).
    pub dir: String,
    /// The small signed file.
    pub package: String,
    /// Its size in bytes.
    pub size_package: u64,
    /// Its SHA-256.
    pub sha256: String,
    /// The archive.
    pub archive: String,
    /// Its size in bytes.
    pub size_archive: u64,
    /// Its SHA-256.
    pub sha256_archive: String,
}

/// Where an installation is. A component runs through all of them (shown under its
/// progress); an app package only names `Download` and `Unpack` (the label of its percent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpPhase {
    /// The files are downloaded (or copied from the stick).
    Download,
    /// The downloaded files are checked.
    Check,
    /// The service waits for an administrator in the system dialog.
    Confirm,
    /// The service checks and unpacks.
    Unpack,
}

impl OpPhase {
    /// The catalog key of the phase.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Download => "store.component.phase.download",
            Self::Check => "store.component.phase.check",
            Self::Confirm => "store.component.phase.confirm",
            Self::Unpack => "store.component.phase.unpack",
        }
    }

    /// Whether the Store can still stop here (afterwards the job is the service's).
    pub const fn cancellable(self) -> bool {
        matches!(self, Self::Download | Self::Check)
    }
}

/// Why a component was not installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentError {
    /// The service `foreign` is not on the bus.
    NoService,
    /// The download broke off (it continues where it stopped).
    Download,
    /// The small file's signature is not valid for this device.
    Signature,
    /// Another job of the service runs.
    Busy,
    /// An administrator did not confirm.
    Declined,
    /// The confirmation could not be asked.
    NoConfirmation,
    /// The area holds programs of the person or a part the component lacks.
    Kept,
    /// The service found the files damaged.
    Damaged,
    /// Not enough space for the area.
    NoSpace,
    /// The device could not write the area though there is room (its disk, its file system).
    NotWritten,
    /// The service did not take the component (unknown publisher, other device type).
    NotAccepted,
    /// Something else failed in the service.
    Failed,
}

impl ComponentError {
    /// Every reason.
    pub const ALL: [Self; 12] = [
        Self::NoService,
        Self::Download,
        Self::Signature,
        Self::Busy,
        Self::Declined,
        Self::NoConfirmation,
        Self::Kept,
        Self::Damaged,
        Self::NoSpace,
        Self::NotWritten,
        Self::NotAccepted,
        Self::Failed,
    ];

    /// The catalog key that explains it.
    pub const fn key(self) -> &'static str {
        match self {
            Self::NoService => "store.error.component.no-service",
            Self::Download => "store.error.component.download",
            Self::Signature => "store.error.component.signature",
            Self::Busy => "store.error.component.busy",
            Self::Declined => "store.error.component.declined",
            Self::NoConfirmation => "store.error.component.no-confirmation",
            Self::Kept => "store.error.component.kept",
            Self::Damaged => "store.error.component.damaged",
            Self::NoSpace => "store.error.component.no-space",
            Self::NotWritten => "store.error.component.not-written",
            Self::NotAccepted => "store.error.component.not-accepted",
            Self::Failed => "store.error.component.failed",
        }
    }
}

/// The part of the area a kind of programs needs besides the area itself.
const fn part_of(source: Source) -> Option<&'static str> {
    match source {
        Source::Windows => Some("windows"),
        Source::Android => Some("android"),
        Source::Ultar | Source::Linux => None,
    }
}

/// Whether the component has this part: it provides it or it is its own kind.
fn has(component: &Component, part: &str) -> bool {
    component.has_part(part) || part_of(component.entry.source) == Some(part)
}

/// Keeps the components this device can use and lists them with the apps, so every page
/// (cards, search, categories, app page) shows them like any other entry. A component for
/// another processor is dropped: it is not offered here.
pub(crate) fn merge_offered(catalog: &mut Catalog) {
    catalog
        .components
        .retain(|c| c.arch == std::env::consts::ARCH && c.entry.source != Source::Ultar);
    for component in &catalog.components {
        catalog.apps.push(component.entry.clone());
    }
}

impl Store {
    /// The component with this entry id, when the catalogue offers it for this device.
    pub fn component(&self, id: &str) -> Option<&Component> {
        let data = self.catalog.data.as_ref()?;
        data.components.iter().find(|c| c.entry.id == id)
    }

    /// Whether the entry is a runtime component (not an app of the launcher).
    pub fn is_component(&self, id: &str) -> bool {
        self.component(id).is_some()
    }

    fn component_installed(&self, component: &Component) -> bool {
        let Some(area) = self.catalog.runtime.area.as_ref().filter(|a| a.installed) else {
            return false;
        };
        match component.entry.source {
            Source::Windows => area.windows,
            Source::Android => area.android,
            Source::Ultar | Source::Linux => true,
        }
    }

    /// Whether installing the component keeps every part the area has (installing replaces
    /// the whole area).
    fn component_covers(&self, component: &Component) -> bool {
        match self.catalog.runtime.area.as_ref().filter(|a| a.installed) {
            Some(area) => {
                (!area.windows || has(component, "windows"))
                    && (!area.android || has(component, "android"))
            }
            None => true,
        }
    }

    /// The catalogue offers a newer area than the installed one, and this entry can replace
    /// it without taking a part away.
    pub(crate) fn component_update(&self, id: &str) -> bool {
        let (Some(component), Some(area)) = (self.component(id), &self.catalog.runtime.area) else {
            return false;
        };
        let offered = component.entry.version.as_deref().unwrap_or_default();
        self.component_installed(component)
            && self.component_covers(component)
            && version_key(offered) > version_key(&area.version)
    }

    /// The entry is not installed and cannot be: the area has a part this component lacks
    /// („Android apps“ would be gone with a component that only has Wine).
    pub fn component_blocked(&self, id: &str) -> bool {
        self.component(id)
            .is_some_and(|c| !self.component_installed(c) && !self.component_covers(c))
    }

    /// The files of a component the Store can fetch from the current source.
    pub fn component_files(&self, id: &str) -> Option<ComponentFiles> {
        let component = self.component(id)?;
        let pin = &component.entry.pin;
        Some(ComponentFiles {
            dir: self.catalog.dir.clone()?,
            package: pin.package.clone()?,
            size_package: component.entry.size_download?,
            sha256: pin.sha256.clone()?,
            archive: component.archive.archive.clone(),
            size_archive: component.archive.size_archive,
            sha256_archive: component.archive.sha256_archive.clone(),
        })
    }

    /// Starts the installation of a component (`None`: `app` is not one, or this source
    /// cannot deliver it, or it would take a part of the area away).
    pub(crate) fn begin_component(&mut self, kind: OpKind, app: &str) -> Option<Vec<Command>> {
        self.component(app)?;
        if self.component_blocked(app) || self.catalog.runtime.area.is_none() {
            return Some(Vec::new());
        }
        let files = self.component_files(app)?;
        let mut operation = Operation::started(kind, app);
        operation.phase = Some(OpPhase::Download);
        self.operation = Some(operation);
        Some(vec![Command::InstallComponent {
            app: app.to_string(),
            files,
        }])
    }

    /// Takes the service's answer and works out which component entries are installed.
    pub(crate) fn set_runtime(&mut self, area: Option<RuntimeArea>) {
        self.catalog.runtime.area = area;
        self.refresh_runtime();
    }

    /// Works out the installed component entries again (after a new catalogue or answer).
    pub(crate) fn refresh_runtime(&mut self) {
        let mut installed = Vec::new();
        if let (Some(data), Some(area)) = (&self.catalog.data, &self.catalog.runtime.area) {
            for component in &data.components {
                if self.component_installed(component) {
                    installed.push(InstalledApp {
                        id: component.entry.id.clone(),
                        version: area.version.clone(),
                        size: Some(area.size_bytes).filter(|s| *s > 0),
                        last_used_ms: None,
                    });
                }
            }
        }
        self.catalog.runtime.installed = installed;
    }
}
