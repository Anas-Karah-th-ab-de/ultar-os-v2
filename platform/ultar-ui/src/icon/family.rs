//! The app symbol family ("Ultar Klar", plan §3.2, finding B9): every app is a rounded square
//! in the muted colour of its group with a white outline sign in the middle. No photos, no 3D,
//! no gloss. The assignment app → group → sign stands once, in `[apps]` of `tokens.toml`;
//! this module only reads it.

use super::IconId;
use crate::tokens::{apps, ColorRole};

/// The eight groups of the family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppGroup {
    /// Settings, store, files, helper.
    System,
    /// Browser.
    Internet,
    /// Documents, sheets, PDF, editor.
    Office,
    /// Media, pictures, camera.
    Media,
    /// Phone, messages, contacts.
    Communication,
    /// Terminal, disks, remote access.
    Tools,
    /// App builder, coder.
    Development,
    /// Android, Windows and Linux programs, Firefox: they keep their origin sign.
    Foreign,
}

impl AppGroup {
    /// Every group.
    pub const ALL: [AppGroup; 8] = [
        AppGroup::System,
        AppGroup::Internet,
        AppGroup::Office,
        AppGroup::Media,
        AppGroup::Communication,
        AppGroup::Tools,
        AppGroup::Development,
        AppGroup::Foreign,
    ];

    /// The group's word in `tokens.toml`.
    pub const fn word(self) -> &'static str {
        match self {
            AppGroup::System => "system",
            AppGroup::Internet => "internet",
            AppGroup::Office => "office",
            AppGroup::Media => "media",
            AppGroup::Communication => "communication",
            AppGroup::Tools => "tools",
            AppGroup::Development => "development",
            AppGroup::Foreign => "foreign",
        }
    }

    /// The group of a word of `tokens.toml`.
    pub fn parse(word: &str) -> Option<AppGroup> {
        AppGroup::ALL.into_iter().find(|g| g.word() == word)
    }

    /// The colour role of the group's tile (`[app_groups]`); tools when the table lacks it.
    pub fn role(self) -> ColorRole {
        apps::GROUPS
            .iter()
            .find(|(word, _)| *word == self.word())
            .map_or(ColorRole::AppTools, |(_, role)| *role)
    }

    /// The group of a store category (`[app_categories]`); tools for an unknown one.
    pub fn for_category(category: &str) -> AppGroup {
        apps::CATEGORIES
            .iter()
            .find(|(c, _)| *c == category)
            .and_then(|(_, g)| AppGroup::parse(g))
            .unwrap_or(AppGroup::Tools)
    }

    /// The group an app sign stands for (the tiles of the shells know the sign only); a sign
    /// the table does not name (the "all apps" grid, an app without a known sign) is drawn
    /// as a system symbol. Foreign apps are in the table with their origin sign.
    pub fn for_icon(icon: IconId) -> AppGroup {
        apps::TABLE
            .iter()
            .find(|(_, _, sign)| *sign == icon.name())
            .and_then(|(_, g, _)| AppGroup::parse(g))
            .unwrap_or(AppGroup::System)
    }
}

/// The table entry of an app: `org.ultar.files` and `files` both name the Files app.
fn entry(app_id: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let short = app_id.strip_prefix("org.ultar.").unwrap_or(app_id);
    apps::TABLE.iter().find(|(id, _, _)| *id == short)
}

/// Group and sign of an app id from the table; `None` for an app the table does not know.
pub fn app_symbol(app_id: &str) -> Option<(AppGroup, IconId)> {
    let (_, group, sign) = entry(app_id)?;
    let icon = IconId::ALL.iter().copied().find(|i| i.name() == *sign)?;
    Some((AppGroup::parse(group)?, icon))
}

/// The origin sign of a foreign app (`android`, `windows`, `linux`): its own icon is not
/// trusted to look like a system app, the family draws the origin instead.
pub fn origin_sign(source: &str) -> Option<IconId> {
    match source {
        "android" => Some(IconId::Android),
        "windows" => Some(IconId::Windows),
        "linux" => Some(IconId::Package),
        _ => None,
    }
}

/// The system a program comes from, as the word of its kind of package in the launcher's id
/// (`foreign.deb-mousepad`: `deb`; `None`: no program of another system).
pub fn package_kind(app_id: &str) -> Option<&str> {
    app_id.strip_prefix("foreign.")?.split('-').next()
}

/// A readable name made from an id nothing names: its last part, without the kind of package
/// of a program from another system (`foreign.deb-mousepad`: `Mousepad`).
pub fn name_of_id(app_id: &str) -> String {
    let last = app_id.rsplit('.').next().unwrap_or(app_id);
    let short = match package_kind(app_id) {
        Some(kind) => last
            .strip_prefix(kind)
            .map_or(last, |r| r.trim_start_matches('-')),
        None => last,
    };
    let mut name: String = short.chars().take(1).flat_map(char::to_uppercase).collect();
    name.extend(short.chars().skip(1));
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_gives_a_readable_name() {
        for (id, name) in [
            ("foreign.deb-mousepad", "Mousepad"),
            ("foreign.exe-notepad-2", "Notepad-2"),
            ("km-code-craft.appbuilder", "Appbuilder"),
            ("notes", "Notes"),
            ("", ""),
        ] {
            assert_eq!(name_of_id(id), name, "{id}");
        }
        assert_eq!(package_kind("foreign.apk-chat"), Some("apk"));
        assert_eq!(package_kind("acme.apk-chat"), None);
    }

    #[test]
    fn every_table_row_resolves() {
        for (id, group, sign) in apps::TABLE {
            assert!(AppGroup::parse(group).is_some(), "{id}: group {group}");
            assert!(
                IconId::ALL.iter().any(|i| i.name() == *sign),
                "{id}: sign {sign}"
            );
            assert!(app_symbol(id).is_some(), "{id}");
        }
        for group in AppGroup::ALL {
            assert!(apps::GROUPS.iter().any(|(w, _)| *w == group.word()));
        }
    }

    #[test]
    fn a_sign_belongs_to_one_group() {
        for (_, group, sign) in apps::TABLE {
            for (_, other, same) in apps::TABLE {
                if sign == same {
                    assert_eq!(group, other, "sign {sign} in two groups");
                }
            }
        }
    }

    #[test]
    fn lookups() {
        assert_eq!(
            app_symbol("org.ultar.settings"),
            Some((AppGroup::System, IconId::Gear))
        );
        assert_eq!(app_symbol("org.example.unknown"), None);
        assert_eq!(AppGroup::for_icon(IconId::Browser), AppGroup::Internet);
        assert_eq!(AppGroup::for_icon(IconId::Firefox), AppGroup::Foreign);
        assert_eq!(AppGroup::for_icon(IconId::Apps), AppGroup::System);
        assert_eq!(AppGroup::for_category("android"), AppGroup::Foreign);
        assert_eq!(AppGroup::for_category("nonsense"), AppGroup::Tools);
        assert_eq!(AppGroup::Media.role(), ColorRole::AppMedia);
        assert_eq!(origin_sign("windows"), Some(IconId::Windows));
        assert_eq!(origin_sign("ultar"), None);
    }
}
