//! Apps and permissions by the names a person knows: an app of the base system in the
//! language, every other one by the readable part of its id (as the bar names it), a
//! permission in words. A raw id is shown nowhere.

use ultar_i18n::Translator;
use ultar_ui::icon::family::{app_symbol, name_of_id};
use ultar_ui::icon::IconId;
use ultar_ui::widgets::Label;

/// Prefix of the apps of the base system in the shells.
const BASE: &str = "org.ultar.";

/// The catalog key of an app of the base system. Its id has one part; an app of the Store has a
/// publisher in front and can never take such a name.
fn base_key(tr: &Translator, id: &str) -> Option<String> {
    let short = id.strip_prefix(BASE).unwrap_or(id);
    let key = format!("app.settings.app.{short}");
    (!short.contains('.') && tr.has(&key)).then_some(key)
}

/// The name of app `id` (`media`, `org.ultar.media`, `foreign.deb-mousepad`).
pub fn app(tr: &Translator, id: &str) -> Label {
    match base_key(tr, id) {
        Some(key) => Label::key(key),
        None => Label::data(&name_of_id(id)),
    }
}

/// The same as text: for a sentence that names the app, and to sort by.
pub fn app_text(tr: &Translator, id: &str) -> String {
    match base_key(tr, id) {
        Some(key) => tr.t(&key).into_owned(),
        None => name_of_id(id),
    }
}

/// The sign of app `id`, as its symbol carries it; one the system does not know (a program of
/// another system, an app of the Store) is a package.
pub fn sign(id: &str) -> IconId {
    app_symbol(id).map_or(IconId::Package, |(_, sign)| sign)
}

/// What a permission of the launcher allows (`network`, `ui.capture`).
pub fn permission(tr: &Translator, name: &str) -> Label {
    let key = format!("app.settings.permission.{}", name.replace('.', "_"));
    if tr.has(&key) {
        Label::key(key)
    } else {
        Label::data(name)
    }
}

/// The same as text.
pub fn permission_text(tr: &Translator, name: &str) -> String {
    permission(tr, name).resolve(tr).into_owned()
}
