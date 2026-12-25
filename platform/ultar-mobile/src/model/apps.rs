//! The apps of the phone: what the home screen pages and the dock show.

use ultar_ui::icon::family::{self, AppGroup};
use ultar_ui::icon::IconId;

/// The group of the app `id` in the app symbol family (UI plan §3.2, B9; the table is
/// `[apps]` of `tokens.toml`): its colour role is a token, the shell only asks. An app the
/// table does not know is a tools app (as an unknown store category).
pub fn group(id: &str) -> AppGroup {
    family::app_symbol(id).map_or(AppGroup::Tools, |(group, _)| group)
}

/// The sign of the app `id` from the family table, else `fallback`.
fn sign(id: &str, fallback: IconId) -> IconId {
    family::app_symbol(id).map_or(fallback, |(_, sign)| sign)
}

/// An installed app as the shell shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// Its identifier (`org.ultar.files`).
    pub id: String,
    /// Catalog key of its name (system apps) …
    pub key: Option<String>,
    /// … or its name as the package gives it (other apps).
    pub name: String,
    /// Its icon.
    pub icon: IconId,
}

impl App {
    /// A system app with its name from the shell's catalog (`mobile.app.<short>`); its sign
    /// comes from the family table (`icon` only for an app the table does not know).
    pub fn system(id: &str, short: &str, icon: IconId) -> App {
        App {
            id: id.to_owned(),
            key: Some(format!("mobile.app.{short}")),
            name: String::new(),
            icon: sign(id, icon),
        }
    }

    /// An app with the name its package gives (sign from the family table when it is there).
    pub fn named(id: &str, name: &str, icon: IconId) -> App {
        App {
            id: id.to_owned(),
            key: None,
            name: name.to_owned(),
            icon: sign(id, icon),
        }
    }
}

/// Identifier of the phone app (its dock cell is the one in the accent colour).
pub const PHONE: &str = "org.ultar.phone";

/// Identifier of the assistant: no package of the launcher yet, so it is only shown (and the
/// voice button of the home screen only offered) while the launcher lists it.
pub const ASSISTANT: &str = "org.ultar.assistant";

/// The system apps that come with every phone, in the order of the home screen; each id is
/// the one the launcher lists (`org.ultar.<package id>`, the App Builder under its publisher),
/// so that every installed app is named in the language – not by its id.
pub fn system_apps() -> Vec<App> {
    vec![
        App::system("org.ultar.settings", "settings", IconId::Gear),
        App::system("org.ultar.files", "files", IconId::Folder),
        App::system("org.ultar.store", "store", IconId::Bag),
        App::system("org.ultar.browser", "browser", IconId::Browser),
        App::system(PHONE, "phone", IconId::Phone),
        App::system("org.ultar.camera", "camera", IconId::Video),
        App::system("org.ultar.editor", "editor", IconId::Editor),
        App::system("org.ultar.doc", "doc", IconId::KindText),
        App::system("org.ultar.sheet", "sheet", IconId::KindSheet),
        App::system("org.ultar.pdf", "pdf", IconId::PlaceDocuments),
        App::system("org.ultar.calendar", "calendar", IconId::Calendar),
        App::system("org.ultar.office-suite", "office", IconId::Office),
        App::system("org.ultar.images", "images", IconId::KindImage),
        App::system("org.ultar.media", "media", IconId::Media),
        App::system("org.ultar.terminal", "terminal", IconId::Terminal),
        App::system("org.ultar.remote", "remote", IconId::Monitor),
        App::system("org.ultar.disks", "disks", IconId::Disk),
        App::system("org.ultar.tasks", "tasks", IconId::Chip),
        App::system("org.ultar.backup", "backup", IconId::Backup),
        App::system("org.ultar.manual", "manual", IconId::Book),
        App::system(ASSISTANT, "assistant", IconId::Spark),
        App::system("km-code-craft.appbuilder", "appbuilder", IconId::Code),
    ]
}

/// The dock at the bottom of the home screen (old phone: camera, browser, messages, phone;
/// the phone last, at the end side).
pub fn default_dock() -> Vec<String> {
    [
        "org.ultar.files",
        "org.ultar.browser",
        "org.ultar.store",
        PHONE,
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect()
}

/// Splits `apps` into pages of `per_page` (at least one page, even without apps).
pub fn pages<T>(apps: &[T], per_page: usize) -> Vec<&[T]> {
    let per_page = per_page.max(1);
    if apps.is_empty() {
        return vec![&[]];
    }
    apps.chunks(per_page).collect()
}

/// Apps whose name (as shown) or identifier contains `query`, case and Arabic letter forms
/// ignored by the caller's `fold`.
pub fn matching<'a>(apps: &'a [App], query: &str, shown: impl Fn(&App) -> String) -> Vec<&'a App> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    apps.iter()
        .filter(|a| shown(a).to_lowercase().contains(&q) || a.id.to_lowercase().contains(&q))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_hold_at_most_per_page_and_never_none() {
        let apps = system_apps();
        let p = pages(&apps, 4);
        assert_eq!(p.len(), apps.len().div_ceil(4));
        assert!(p.iter().all(|page| (1..=4).contains(&page.len())));
        assert_eq!(pages::<App>(&[], 16).len(), 1);
        assert_eq!(pages(&apps, 0).len(), apps.len());
    }

    #[test]
    fn the_dock_ends_with_the_phone_and_every_dock_app_exists() {
        let dock = default_dock();
        assert_eq!(dock.last().map(String::as_str), Some(PHONE));
        let apps = system_apps();
        assert!(dock.iter().all(|d| apps.iter().any(|a| &a.id == d)));
    }

    #[test]
    fn every_app_has_a_group_of_the_family() {
        use ultar_ui::tokens::ColorRole;
        assert_eq!(group(PHONE), AppGroup::Communication);
        assert_eq!(group("org.ultar.settings").role(), ColorRole::AppSystem);
        assert_eq!(group("org.ultar.files"), AppGroup::System);
        assert_eq!(group("org.ultar.browser"), AppGroup::Internet);
        assert_eq!(group("foreign.apk-notes"), AppGroup::Tools);
    }

    #[test]
    fn grid_and_dock_draw_the_sign_of_the_family() {
        // the painter colours the square by the sign: sign and group must agree
        for app in system_apps() {
            let (group, sign) = family::app_symbol(&app.id).expect("system app in the table");
            assert_eq!(app.icon, sign, "{}", app.id);
            assert_eq!(AppGroup::for_icon(app.icon), group, "{}", app.id);
        }
    }

    #[test]
    fn search_finds_by_name_and_id() {
        let apps = system_apps();
        let hits = matching(&apps, "FIL", |a| a.id.clone());
        assert_eq!(hits.len(), 1);
        assert!(matching(&apps, "  ", |a| a.name.clone()).is_empty());
    }
}
