//! Helpers of the tests of the pages below an area: click by action as a person does, choose in
//! a list, read what is shown, and (with `ULTAR_TAFELN=<dir>`) write what was built as a picture.
#![allow(dead_code)]

use super::common::*;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::App;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::tokens::ThemeKind;

/// The languages every page is looked at in.
pub const LANGS: [Lang; 3] = [Lang::Ar, Lang::De, Lang::En];

/// The wide window, tall enough for a whole page.
pub fn tall(world: &Shared, lang: Lang, area: &str, height: f32) -> App {
    let size = content_size(1440.0, height);
    app(world, lang, ThemeKind::Dark, size, area)
}

/// The window of a phone.
pub fn phone(world: &Shared, lang: Lang, area: &str, height: f32) -> App {
    let size = ultar_ui::Size::new(360.0, height);
    app(world, lang, ThemeKind::Dark, size, area)
}

/// Clicks the element of `act`, scrolled into view first.
pub fn press(app: &mut App, act: Act) {
    let n = node(app, act);
    app.ui.scroll_into_view(n).expect("in view");
    click(app, n);
}

/// Chooses entry `index` of the list of `act`.
pub fn choose(app: &mut App, act: Act, index: usize) {
    let node = node(app, act);
    let kind = ActionKind::Selected(index);
    app.actions(vec![Action { node, kind }]).expect("chosen");
}

/// Turns the switch of `act`.
pub fn toggle(app: &mut App, act: Act, on: bool) {
    let node = node(app, act);
    let kind = ActionKind::Toggled(on);
    app.actions(vec![Action { node, kind }]).expect("toggled");
}

/// Types into the open dialog's field `n`.
pub fn type_field(app: &mut App, n: usize, text: &str) {
    let field = app.view.dialog_fields[n];
    app.ui.set_text(field, text).expect("typed");
}

/// The error the open dialog shows.
pub fn dialog_error(app: &App) -> Option<String> {
    let error = app.state.dialog.as_ref().and_then(|d| d.error.clone());
    error.map(|e| e.key)
}

/// Everything the page says, translated, one line each.
pub fn said(app: &mut App) -> String {
    super::groups_world::texts(app).join("\n")
}

/// Every text of the page that is still a key (a missing translation).
pub fn untranslated(app: &mut App) -> Vec<String> {
    let texts = super::groups_world::texts(app);
    let key = |t: &String| t.starts_with("app.settings.") || t.starts_with("settings.");
    texts.into_iter().filter(key).collect()
}

/// Writes the window as `<name>.png` into `ULTAR_TAFELN` (nothing without it).
pub fn shot(app: &mut App, name: &str) {
    if let Some(out) = std::env::var_os("ULTAR_TAFELN") {
        let path = std::path::PathBuf::from(out).join(format!("{name}.png"));
        write_png(&path, &mut app.ui);
    }
}
