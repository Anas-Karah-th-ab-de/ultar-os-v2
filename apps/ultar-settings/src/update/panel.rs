//! Rows of a generic `settingsd` page: a switch, a choice or a slider stores its value at
//! once; a text field (texts, lists, numbers with many steps) when Enter is pressed.

use super::{load_panels, set, Ctl, Outcome};
use crate::service::Ports;
use crate::state::{PendingPick, State};
use crate::view::panel::{is_place_format, LIST_SEPARATOR};
use ultar_bus::messages::agent::ACT_KEY;
use ultar_bus::messages::docsign::PROVIDER_SETTING;
use ultar_bus::messages::filepick::{Picked, Purpose};
use ultar_bus::messages::settings::{ItemKind, SettingValue};
use ultar_ui::event::ActionKind;
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::Tone;

/// Row `index` of the open panel reported `kind`. A place is chosen in Files, never typed:
/// its button opens the picker and the answer is stored when it arrives ([`picked`]); every
/// other row stores its value ([`item`]).
pub(super) fn row(c: &mut Ctl<'_>, index: usize, node: NodeId, kind: ActionKind) -> Outcome {
    let Some(id) = c.state.open_panel() else {
        return Outcome::default();
    };
    let place = c
        .state
        .panel(id)
        .and_then(|p| p.items.get(index))
        .and_then(|i| Some((i.key.clone(), place_request(&i.kind)?)));
    match place {
        Some((key, (purpose, list))) if kind == ActionKind::Activated => {
            start_pick(c, &key, purpose, list)
        }
        Some(_) => Outcome::default(),
        None => item(c, index, node, kind),
    }
}

/// Row `index` of the open panel reported `kind`: its value is stored.
fn item(c: &mut Ctl<'_>, index: usize, node: NodeId, kind: ActionKind) -> Outcome {
    let Some(id) = c.state.open_panel() else {
        return Outcome::default();
    };
    let Some(item) = c.state.panel(id).and_then(|p| p.items.get(index)).cloned() else {
        return Outcome::default();
    };
    let typed = || c.ui.text(node).map(str::to_owned).unwrap_or_default();
    let value = match (&item.kind, kind) {
        (ItemKind::Toggle, ActionKind::Toggled(on)) => SettingValue::Flag(on),
        (ItemKind::Choice { choices }, ActionKind::Selected(i)) => match choices.get(i) {
            Some(choice) => SettingValue::Text(choice.id.clone()),
            None => return Outcome::default(),
        },
        // a default app chosen from the launcher's candidates (the row is a Select)
        (ItemKind::Text { .. }, ActionKind::Selected(i))
            if item.key.starts_with("apps.default.") =>
        {
            let current = match &item.value {
                SettingValue::Text(t) => t.clone(),
                _ => String::new(),
            };
            let options = crate::view::panel::default_options(&c.state.more, &item.key, &current);
            match options.get(i) {
                Some(app) => SettingValue::Text(app.clone()),
                None => return Outcome::default(),
            }
        }
        (ItemKind::Text { .. }, ActionKind::Selected(i))
            if item.key == crate::view::panel::THEME_PACK =>
        {
            let current = match &item.value {
                SettingValue::Text(t) => t.clone(),
                _ => String::new(),
            };
            // the order does not depend on the language the names are shown in
            let options = crate::view::panel::pack_options(&current, "en", &ultar_ui::pack::DIRS);
            match options.get(i) {
                Some((id, _)) => SettingValue::Text(id.clone()),
                None => return Outcome::default(),
            }
        }
        (ItemKind::Integer { .. }, ActionKind::ValueChanged(v)) => {
            SettingValue::Integer(v.round() as i64)
        }
        (ItemKind::Integer { .. }, ActionKind::Submitted) => match typed().trim().parse() {
            Ok(n) => SettingValue::Integer(n),
            Err(_) => return Outcome::toast(Tone::Danger, "app.settings.panel.bad_number"),
        },
        (ItemKind::Text { .. }, ActionKind::Submitted) => SettingValue::Text(typed()),
        (ItemKind::List { .. }, ActionKind::Submitted) => SettingValue::List(list_of(&typed())),
        _ => return Outcome::default(),
    };
    let out = set(c, &item.key, value);
    stored(c, &item.key, out)
}

/// After a row was stored: the panels read again; the developer option "show planned
/// settings" shows or hides the planned rows at once. A switch changes in place; the page is
/// built again only where it says more of the value: "what the helper may do" above the rows of
/// Assistant, the warning below a provider of time stamps without TLS.
fn stored(c: &mut Ctl<'_>, key: &str, out: Outcome) -> Outcome {
    if out.toast.is_some() {
        return out;
    }
    load_panels(c.state, c.ports);
    if key == crate::wired::SHOW_PLANNED {
        return Outcome {
            rebuild: true,
            nav: true,
            ..out
        };
    }
    Outcome {
        rebuild: out.rebuild || key == ACT_KEY || key == PROVIDER_SETTING,
        ..out
    }
}

/// What a place row asks of the picker: a file or a folder, and whether the setting is a
/// list that gets the folder added. `None`: not a place.
fn place_request(kind: &ItemKind) -> Option<(Purpose, bool)> {
    match kind {
        ItemKind::Text { format } if format == "file" => Some((Purpose::File, false)),
        ItemKind::Text { format } if is_place_format(format) => Some((Purpose::Folder, false)),
        ItemKind::List { format, .. } if is_place_format(format) => Some((Purpose::Folder, true)),
        _ => None,
    }
}

/// Opens Files as the picker for the setting `key`.
fn start_pick(c: &mut Ctl<'_>, key: &str, purpose: Purpose, list: bool) -> Outcome {
    let ticket = new_ticket();
    match c.ports.picker.open(purpose, &ticket) {
        Ok(()) => {
            c.state.pick = Some(PendingPick {
                ticket,
                key: key.to_owned(),
                list,
            });
            Outcome::default()
        }
        Err(_) => Outcome::toast(Tone::Danger, "app.settings.place.unavailable"),
    }
}

/// A ticket nobody else uses: 32 hex digits from the process's random hash keys.
pub(super) fn new_ticket() -> String {
    use std::hash::{BuildHasher, Hasher};
    let part = || {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u32(std::process::id());
        hasher.finish()
    };
    format!("{:016x}{:016x}", part(), part())
}

/// Takes the picker's answers: the one with the waiting ticket is stored in its setting
/// (a list gets the folder added once); every other answer is not ours. "Cancelled" changes
/// nothing.
pub(super) fn picked(state: &mut State, ports: &mut Ports, answers: &[Picked]) -> Option<Outcome> {
    let mut out = None;
    for answer in answers {
        if state.pick.as_ref().map(|p| p.ticket.as_str()) != Some(answer.ticket.as_str()) {
            continue;
        }
        let Some(pending) = state.pick.take() else {
            continue;
        };
        let Some(choice) = answer.choice.clone() else {
            continue;
        };
        let value = if pending.list {
            let mut list = match state
                .panels
                .iter()
                .flat_map(|p| &p.items)
                .find(|i| i.key == pending.key)
                .map(|i| &i.value)
            {
                Some(SettingValue::List(l)) => l.clone(),
                _ => Vec::new(),
            };
            if !list.contains(&choice.path) {
                list.push(choice.path);
            }
            SettingValue::List(list)
        } else {
            SettingValue::Text(choice.path)
        };
        let mut done = Outcome::rebuild();
        if let Err(e) = ports.settings.set(&pending.key, value) {
            done.toast = Some((Tone::Danger, e.text()));
        }
        load_panels(state, ports);
        out = Some(done);
    }
    out
}

/// "Remove" of a place row: the setting names no place any more.
pub(super) fn clear(c: &mut Ctl<'_>, index: usize) -> Outcome {
    let Some(id) = c.state.open_panel() else {
        return Outcome::default();
    };
    let Some(item) = c.state.panel(id).and_then(|p| p.items.get(index)).cloned() else {
        return Outcome::default();
    };
    let value = match &item.kind {
        ItemKind::Text { format } if is_place_format(format) => SettingValue::Text(String::new()),
        ItemKind::List { format, .. } if is_place_format(format) => SettingValue::List(Vec::new()),
        _ => return Outcome::default(),
    };
    let mut out = set(c, &item.key, value);
    load_panels(c.state, c.ports);
    out.rebuild = true;
    out
}

/// The entries of a list typed as "a, b, c" (empty entries dropped).
pub fn list_of(text: &str) -> Vec<String> {
    text.split(LIST_SEPARATOR)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_split_at_commas_and_trimmed() {
        assert_eq!(list_of(" /home/a , ,/srv/b"), ["/home/a", "/srv/b"]);
        assert!(list_of("  ").is_empty());
    }
}
