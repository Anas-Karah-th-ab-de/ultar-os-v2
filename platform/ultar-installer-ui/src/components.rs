//! Step 8: the components (DESKTOP-SPEC §6 no. 8, §7.2) and their rules: Firefox needs the
//! Linux programs; deselecting the Linux programs deselects Firefox (after a hint).
//!
//! Only components with at least one Store entry are offered ([`Component::offered`]): a component
//! without a package (communication, mesh, assistant, Firefox, containers – OFFEN-PLAN 2.2) is neither
//! shown nor preselected, because choosing it would install nothing.

use std::collections::BTreeSet;
use ultar_ui::icon::IconId;

/// A component of the installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Component {
    /// Office tools.
    Office,
    /// Developer tools.
    Developer,
    /// Media.
    Media,
    /// Communication.
    Communication,
    /// Mesh.
    Mesh,
    /// Assistant and local AI.
    Assistant,
    /// Linux programs (.deb in an isolated area).
    Linux,
    /// Firefox.
    Firefox,
    /// Windows programs.
    Windows,
    /// Android apps.
    Android,
    /// Containers and server.
    Containers,
    /// Remote access.
    Remote,
}

impl Component {
    /// Board order (two columns: start, end, start, end …).
    pub const ALL: [Component; 12] = [
        Component::Office,
        Component::Developer,
        Component::Media,
        Component::Communication,
        Component::Mesh,
        Component::Assistant,
        Component::Linux,
        Component::Firefox,
        Component::Windows,
        Component::Android,
        Component::Containers,
        Component::Remote,
    ];

    /// Stable id.
    pub fn id(self) -> &'static str {
        match self {
            Component::Office => "office",
            Component::Developer => "developer",
            Component::Media => "media",
            Component::Communication => "communication",
            Component::Mesh => "mesh",
            Component::Assistant => "assistant",
            Component::Linux => "linux",
            Component::Firefox => "firefox",
            Component::Windows => "windows",
            Component::Android => "android",
            Component::Containers => "containers",
            Component::Remote => "remote",
        }
    }

    /// The ids of the Store entries this component installs: apps of the release catalogue
    /// (`tools/release/catalog`, published to the store server) or – programs from other systems –
    /// the runtime component a signed catalogue offers (`foreign.*-runtime.toml`). Empty where
    /// the store offers no package for it yet: the selection then asks the Store for nothing.
    pub fn catalog_ids(self) -> &'static [&'static str] {
        match self {
            // Ultar Office (external/ibis-office); doc and sheet are the phone's small apps
            Component::Office => &["office-suite", "pdf", "editor"],
            Component::Developer => &["km-code-craft.appbuilder", "terminal"],
            Component::Media => &["media", "images"],
            Component::Linux => &["foreign.linux-programs"],
            Component::Windows => &["foreign.windows-programs"],
            Component::Android => &["foreign.android-apps"],
            Component::Remote => &["remote"],
            Component::Communication
            | Component::Mesh
            | Component::Assistant
            | Component::Firefox
            | Component::Containers => &[],
        }
    }

    /// Whether the installer offers it: only with at least one Store entry ([`Self::catalog_ids`]);
    /// the assistant has none – its language model is a signed model pack the model-pack service
    /// sets up from the choice of step 8 (ADR adr-modellpakete §7, OFFEN-PLAN 5.14c).
    pub fn is_offered(self) -> bool {
        self == Component::Assistant || !self.catalog_ids().is_empty()
    }

    /// The components the step shows, in board order ([`Self::ALL`] without those that have no
    /// package yet).
    pub fn offered() -> Vec<Component> {
        Self::ALL.into_iter().filter(|c| c.is_offered()).collect()
    }

    /// Icon (ICONS.md).
    pub fn icon(self) -> IconId {
        match self {
            Component::Office => IconId::Office,
            Component::Developer => IconId::Code,
            Component::Media => IconId::Media,
            Component::Communication => IconId::Mail,
            Component::Mesh => IconId::Mesh,
            Component::Assistant => IconId::Spark,
            Component::Linux => IconId::Package,
            Component::Firefox => IconId::Firefox,
            Component::Windows => IconId::Windows,
            Component::Android => IconId::Android,
            Component::Containers => IconId::Server,
            Component::Remote => IconId::Remote,
        }
    }
}

/// Selection size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    /// System and basic apps only.
    Base,
    /// Base plus office, media, communication, Linux programs and Firefox (of those offered).
    Extended,
    /// One by one.
    #[default]
    Custom,
}

impl Scope {
    /// Board order.
    pub const ALL: [Scope; 3] = [Scope::Base, Scope::Extended, Scope::Custom];

    /// Stable id.
    pub fn id(self) -> &'static str {
        match self {
            Scope::Base => "base",
            Scope::Extended => "extended",
            Scope::Custom => "custom",
        }
    }
}

/// The preselection (board: office, developer, assistant, Linux programs, Firefox), of those
/// the installer offers ([`Component::is_offered`]).
pub fn defaults() -> BTreeSet<Component> {
    [
        Component::Office,
        Component::Developer,
        Component::Assistant,
        Component::Linux,
        Component::Firefox,
    ]
    .into_iter()
    .filter(|c| c.is_offered())
    .collect()
}

/// The components a scope fills in.
pub fn of_scope(scope: Scope, current: &BTreeSet<Component>) -> BTreeSet<Component> {
    match scope {
        Scope::Base => BTreeSet::new(),
        Scope::Extended => [
            Component::Office,
            Component::Media,
            Component::Communication,
            Component::Linux,
            Component::Firefox,
        ]
        .into_iter()
        .filter(|c| c.is_offered())
        .collect(),
        Scope::Custom => current.clone(),
    }
}

/// What a toggle changed besides the component itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Nothing else.
    None,
    /// Firefox selected the Linux programs too.
    AddedLinux,
    /// Deselecting the Linux programs deselected Firefox (show a hint).
    RemovedFirefox,
}

/// Selects or deselects a component with the dependency rule; the scope becomes Custom.
pub fn toggle(set: &mut BTreeSet<Component>, c: Component, on: bool) -> Effect {
    if on {
        set.insert(c);
        if c == Component::Firefox && set.insert(Component::Linux) {
            return Effect::AddedLinux;
        }
        return Effect::None;
    }
    set.remove(&c);
    if c == Component::Linux && set.remove(&Component::Firefox) {
        return Effect::RemovedFirefox;
    }
    Effect::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firefox_needs_linux() {
        let mut s = BTreeSet::new();
        assert_eq!(toggle(&mut s, Component::Firefox, true), Effect::AddedLinux);
        assert!(s.contains(&Component::Linux));
        assert_eq!(toggle(&mut s, Component::Firefox, true), Effect::None);
        assert_eq!(
            toggle(&mut s, Component::Linux, false),
            Effect::RemovedFirefox
        );
        assert!(s.is_empty());
        assert_eq!(toggle(&mut s, Component::Media, false), Effect::None);
    }

    #[test]
    fn scopes_fill_the_list() {
        let d = defaults();
        assert!(of_scope(Scope::Base, &d).is_empty());
        assert_eq!(
            of_scope(Scope::Extended, &d),
            [Component::Office, Component::Media, Component::Linux].into()
        );
        assert_eq!(of_scope(Scope::Custom, &d), d);
        let ids: BTreeSet<_> = Component::ALL.iter().map(|c| c.id()).collect();
        assert_eq!(ids.len(), 12);
        assert_eq!(Scope::ALL.map(Scope::id), ["base", "extended", "custom"]);
    }

    #[test]
    fn only_components_with_a_store_entry_are_offered_or_preselected() {
        let offered = Component::offered();
        for c in &offered {
            assert!(
                !c.catalog_ids().is_empty() || *c == Component::Assistant,
                "{c:?} offered without a package"
            );
        }
        for c in Component::ALL {
            let package = !c.catalog_ids().is_empty() || c == Component::Assistant;
            assert_eq!(offered.contains(&c), package, "{c:?}");
        }
        assert_eq!(
            offered,
            [
                Component::Office,
                Component::Developer,
                Component::Media,
                Component::Assistant,
                Component::Linux,
                Component::Windows,
                Component::Android,
                Component::Remote,
            ]
        );
        assert_eq!(
            defaults(),
            [
                Component::Office,
                Component::Developer,
                Component::Assistant,
                Component::Linux
            ]
            .into()
        );
        for scope in Scope::ALL {
            assert!(of_scope(scope, &defaults()).iter().all(|c| c.is_offered()));
        }
    }
}
