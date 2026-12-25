//! The one line of state of an area (UI plan §3.4 "Zusammenfassung oben", L6d): under the
//! title of its page and on its card of the start page. Always from what the services
//! report; "not available" only when the service is missing; no line for an area without
//! a state of its own.

use super::k;
use crate::state::State;
use ultar_bus::messages::settings::SettingValue;
use ultar_i18n::Translator;
use ultar_look::keys;
use ultar_ui::widgets::Label;

const MISSING: &str = "app.settings.summary.no_service";

/// The line of area `id` (`None`: the area has no state of its own).
pub(crate) fn line(tr: &Translator, state: &State, id: &str) -> Option<Label> {
    Some(match id {
        "wifi" => wifi(state),
        "network" => wired(state),
        "sound" => sound(tr, state),
        "appearance" => look(tr, state)?,
        "privacy" => security(state),
        "updates" => updates(state),
        "storage" => storage(tr, state)?,
        "history" => changes(state),
        _ => return super::summary::of(state, id),
    })
}

/// The Wi-Fi network with its signal; the summary's word otherwise.
fn wifi(state: &State) -> Label {
    let net = state.status.net.as_ref();
    match (
        net.and_then(ultar_netui::connected_name),
        net.and_then(|n| n.signal_percent),
    ) {
        (Some(name), Some(signal)) => Label::key_seen(
            "app.settings.home.net.signal",
            &[("name", name), ("signal", &signal.min(100).to_string())],
        ),
        _ => super::summary::of(state, "wifi").unwrap_or_else(|| k(MISSING)),
    }
}

/// The cable.
fn wired(state: &State) -> Label {
    match &state.status.net {
        None => k(MISSING),
        Some(n) if n.wired_connected() => k("app.settings.home.net.wired"),
        Some(n) if n.wired_link().is_none() => k("app.settings.status.net.no_wired_adapter"),
        Some(_) => k("app.settings.status.not_connected"),
    }
}

/// The network card of the start page: Wi-Fi, or the cable when no Wi-Fi is in use.
pub(crate) fn network_area(state: &State) -> &'static str {
    let net = state.status.net.as_ref();
    let wifi = net.and_then(ultar_netui::connected_name).is_some();
    let cable = net.is_some_and(|n| n.wired_connected());
    if cable && !wifi {
        "network"
    } else {
        "wifi"
    }
}

/// The output in use and its volume, or that it is muted.
fn sound(tr: &Translator, state: &State) -> Label {
    match &state.status.audio {
        None => k(MISSING),
        Some(a) if !a.present => k("app.settings.home.sound.none"),
        Some(a) if a.muted => Label::key_seen(
            "app.settings.home.sound.muted",
            &[("output", &a.output.text(tr))],
        ),
        Some(a) => Label::key_seen(
            "app.settings.home.sound.volume",
            &[
                ("output", &a.output.text(tr)),
                ("volume", &a.volume_percent.min(100).to_string()),
            ],
        ),
    }
}

/// Theme, accent and theme pack as settingsd lists them (read by `ultar-look`).
fn look(tr: &Translator, state: &State) -> Option<Label> {
    let items: Vec<_> = state.panels.iter().flat_map(|p| p.items.iter()).collect();
    let choice = items.iter().find(|i| i.key == keys::THEME)?;
    let SettingValue::Text(theme) = &choice.value else {
        return None;
    };
    let look = ultar_look::Look::from_values(items.iter().map(|i| (i.key.as_str(), &i.value)));
    let theme = tr
        .t(&format!("settings.appearance.theme.choice.{theme}"))
        .into_owned();
    let accent_key = format!("settings.appearance.accent_color.choice.{}", look.accent);
    let accent = tr.t(&accent_key).into_owned();
    let pack = if look.pack == ultar_look::SYSTEM_PACK {
        tr.t("app.settings.home.look.system").into_owned()
    } else {
        look.pack.clone()
    };
    Some(Label::key_with(
        "app.settings.home.look",
        &[("theme", &theme), ("accent", &accent), ("pack", &pack)],
    ))
}

/// The security overview in one line.
fn security(state: &State) -> Label {
    use super::security::Standing;
    match super::security::standing(state) {
        Standing::Protected => k("app.settings.home.security.protected"),
        Standing::Tasks(n) => Label::key_count(
            "app.settings.home.security.tasks",
            "count",
            i64::try_from(n).unwrap_or(i64::MAX),
        ),
        Standing::Unchecked => k("app.settings.home.security.unchecked"),
    }
}

/// The updater's phase (or its failure); unknown before it reported.
fn updates(state: &State) -> Label {
    match &state.drivers.firmware {
        Some((_, Some(error))) => k(error),
        Some((phase, None)) => k(phase),
        None => k("app.settings.home.updates.unknown"),
    }
}

/// How full the device's own storage is.
fn storage(tr: &Translator, state: &State) -> Option<Label> {
    let more = &state.more;
    if more.drives_error.is_some() {
        return Some(k(MISSING));
    }
    let own = more.drives.iter().find(|d| d.name.is_empty());
    let drive = own.or(more.drives.first())?;
    let used = drive.total_bytes.saturating_sub(drive.free_bytes);
    let used = ultar_i18n::units::format_size(used, tr);
    let total = ultar_i18n::units::format_size(drive.total_bytes, tr);
    Some(Label::key_with(
        "app.settings.storage.used",
        &[("used", &used), ("total", &total)],
    ))
}

/// How many changes the history holds.
fn changes(state: &State) -> Label {
    let s = &state.more.security;
    if s.history_error.is_some() {
        return k("app.settings.history.unavailable");
    }
    Label::key_count(
        "app.settings.home.history.count",
        "count",
        i64::try_from(s.history.len()).unwrap_or(i64::MAX),
    )
}
