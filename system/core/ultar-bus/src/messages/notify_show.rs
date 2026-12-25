//! How a notification is shown, by the person's settings (`notifications.*`,
//! `notifications.app.<app>.*`). The notification service decides it once, when it accepts a
//! notification; the shells and the lock screen only follow.

use serde::{Deserialize, Serialize};

/// What the lock screen tells of a notification.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LockShow {
    /// Nothing, not even that it is there.
    Nothing,
    /// Which app it is from.
    #[default]
    App,
    /// Its text as well (`notifications.lock_screen.show_content`).
    Text,
}

/// How a notification is shown.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Show {
    /// It appears on the screen when it arrives: not when the app may not, and not during "do
    /// not disturb" unless the app is important. It stands in the list either way.
    pub banner: bool,
    /// On the lock screen.
    pub lock: LockShow,
}

impl Default for Show {
    fn default() -> Show {
        Show {
            banner: true,
            lock: LockShow::App,
        }
    }
}

/// Prefix of the apps of the base system in the shells.
const BASE: &str = "org.ultar.";
/// Longest part of a key.
const MAX: usize = 48;

/// The `<app>` of `notifications.app.<app>.*` for an app id (`org.ultar.phone` and `phone`:
/// `phone`; a dot, which no part of a key may hold, becomes a dash).
pub fn app_part(app_id: &str) -> Option<String> {
    let id = app_id.strip_prefix(BASE).unwrap_or(app_id);
    let part: String = id
        .chars()
        .map(|c| match c.to_ascii_lowercase() {
            c @ ('a'..='z' | '0'..='9' | '_') => c,
            _ => '-',
        })
        .take(MAX)
        .collect();
    let part = part.trim_matches('-');
    (!part.is_empty()).then(|| part.to_owned())
}

/// The key of the setting `what` (`enabled`, `banner`, `sound`, `lock_screen`, `important`) of
/// an app.
pub fn app_setting(app_id: &str, what: &str) -> Option<String> {
    app_part(app_id).map(|app| format!("notifications.app.{app}.{what}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_app_has_one_key_whatever_name_it_is_called_by() {
        assert_eq!(app_part("org.ultar.phone").as_deref(), Some("phone"));
        assert_eq!(app_part("phone").as_deref(), Some("phone"));
        assert_eq!(
            app_setting("km-code-craft.appbuilder", "banner").as_deref(),
            Some("notifications.app.km-code-craft-appbuilder.banner")
        );
        assert_eq!(
            app_part("foreign.apk-Chat").as_deref(),
            Some("foreign-apk-chat")
        );
        assert_eq!(app_part(""), None);
        assert_eq!(app_part("..."), None);
        assert_eq!(app_part(&"x".repeat(200)).map(|p| p.len()), Some(MAX));
    }
}
