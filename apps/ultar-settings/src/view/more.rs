//! What the Users, Apps, Storage and Updates pages show above their settingsd rows: the
//! local users of the account service ([`super::users`]), a card for each installed app with its
//! permissions, the storage and the mounted drives with how full they are, and the updater's state
//! with "Check now" and "Update from a drive".

use super::{k, muted, names, section, spec, Cx};
use crate::action::{Act, NetAct};
use crate::i18n::label;
use crate::service::system::AppEntry;
use ultar_bus::messages::launcher::Rest;
use ultar_bus::Text as BusText;
use ultar_i18n::units::{drive_name, format_size};
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Badge, Button, ButtonVariant, InfoBar, Label, Progress, Row, Switch, Text, Tone,
};

/// Whether a panel's page has a part of its own above its rows (users, apps, drives,
/// updates): it stays useful even when none of its rows is shown.
pub fn has_top(panel: &str) -> bool {
    matches!(panel, "users" | "apps" | "storage" | "updates")
}

/// Builds the service part of the page of settingsd panel `panel` (nothing for the others).
pub fn top(cx: &mut Cx<'_>, content: NodeId, panel: &str) -> Result<(), UiError> {
    match panel {
        "users" => super::users::build(cx, content),
        "apps" => apps(cx, content),
        "storage" => drives(cx, content),
        "updates" => updates(cx, content),
        "privacy" => super::security::build(cx, content),
        "assistant" => super::helper::allowed(cx, content),
        "accessibility" => super::reader::voice(cx, content),
        _ => Ok(()),
    }
}

/// A warning that a service could not be read.
pub(super) fn unread(cx: &mut Cx<'_>, content: NodeId, error: &BusText) -> Result<(), UiError> {
    let bar = InfoBar::new(Tone::Warning, k("app.settings.status.unavailable"))
        .message(label(error, cx.tr));
    cx.ui.add(content, bar)?;
    Ok(())
}

/// A card with a title; a row saying `empty` when `count` is 0.
pub(super) fn list_card(
    cx: &mut Cx<'_>,
    content: NodeId,
    title: &str,
    sub: &str,
    (count, empty): (usize, &str),
) -> Result<(NodeId, NodeId), UiError> {
    let (card, header) = section(cx.ui, content, Sizing::AUTO, k(title), Some(k(sub)))?;
    if count == 0 {
        cx.ui.add(card, Row::new(k(empty)).last())?;
    }
    Ok((card, header))
}

/// The buttons of a row: they go onto a further line when a language's words make them wider
/// than the row (S29).
fn buttons(cx: &mut Cx<'_>, row: NodeId) -> Result<NodeId, UiError> {
    cx.ui.add(
        row,
        Flex::row().gap(Space::S8).cross(CrossAlign::Center).wrap(),
    )
}

/// The apps that run without a window (`launcher.rests`): which stand still until they are
/// needed, and which wake so often that they are left running – that costs power, so they come
/// first. Nothing where no app does either.
fn background(cx: &mut Cx<'_>, content: NodeId, apps: &[AppEntry]) -> Result<(), UiError> {
    let with = |rest: Rest| {
        let of = move |a: &&AppEntry| a.rest.is_some_and(|(r, _)| r == rest);
        apps.iter().filter(of)
    };
    let rows: Vec<&AppEntry> = with(Rest::Throttled).chain(with(Rest::Asleep)).collect();
    if rows.is_empty() {
        return Ok(());
    }
    let (title, sub) = ("app.settings.apps.rest", "app.settings.apps.rest.sub");
    let (card, _) = section(cx.ui, content, Sizing::AUTO, k(title), Some(k(sub)))?;
    for (n, app) in rows.iter().enumerate() {
        let does = match app.rest {
            Some((Rest::Throttled, wakes)) => {
                Label::key_count("app.settings.apps.rest.throttled", "times", wakes.into())
            }
            _ => k("app.settings.apps.rest.asleep"),
        };
        let mut row = Row::new(names::app(cx.tr, &app.id)).sublabel(does);
        if n + 1 == rows.len() {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        if matches!(app.rest, Some((Rest::Throttled, _))) {
            let badge = Badge::new(k("app.settings.apps.rest.badge")).tone(Tone::Warning);
            cx.ui.add(row, badge.with_icon())?;
        }
    }
    Ok(())
}

fn apps(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let more = cx.state.more.clone();
    if let Some(error) = &more.apps_view.error {
        return unread(cx, content, error);
    }
    background(cx, content, &more.apps)?;
    let (title, sub) = ("app.settings.apps.title", "app.settings.apps.sub");
    if more.apps.is_empty() {
        let none = (0, "app.settings.apps.none");
        return list_card(cx, content, title, sub, none).map(|_| ());
    }
    // what the switches below do, said once and not in every card
    let head = cx.ui.add(content, Flex::column())?;
    cx.ui
        .add(head, Text::new(k(title)).spec(spec::card_title()))?;
    muted(cx.ui, head, k(sub))?;
    for (n, app) in more.apps.iter().enumerate() {
        app_card(cx, content, n, app)?;
    }
    Ok(())
}

/// One app (draft board *SettingsAppNetworks*): its name, below it a line for each permission it
/// asks for.
fn app_card(cx: &mut Cx<'_>, content: NodeId, n: usize, app: &AppEntry) -> Result<(), UiError> {
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        names::app(cx.tr, &app.id),
        None,
    )?;
    if app.permissions.is_empty() {
        let row = Row::new(k("app.settings.apps.no_permissions")).last();
        return cx.ui.add(card, row).map(|_| ());
    }
    let app_name = names::app_text(cx.tr, &app.id);
    let waits = cx.state.more.apps_view.asking.is_some();
    for (p, (permission, granted)) in app.permissions.iter().enumerate() {
        let networks = super::net_apps::offered(cx.state, app, &app.permissions[p]);
        let mut row = Row::new(names::permission(cx.tr, permission));
        let only = networks.as_ref();
        if let Some(only) = only.and_then(|n| super::net_apps::line(n, cx.tr)) {
            row = row.sublabel(only);
        }
        if p + 1 == app.permissions.len() {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        let row = super::controls(cx, row)?;
        if let Some(networks) = &networks {
            let select = super::net_apps::select(networks, &app_name);
            cx.act(row, select, Act::Net(NetAct::AppNetworks(n)))?;
        }
        let what = names::permission_text(cx.tr, permission);
        let args = [("app", app_name.as_str()), ("permission", what.as_str())];
        let name = Label::key_with("app.settings.apps.permission.name", &args);
        let switch = cx.act(row, Switch::new(name, *granted), Act::AppRevoke(n, p))?;
        // switched on, the launcher asks in the system dialog; meanwhile the switch waits
        cx.ui.set_disabled(switch, waits)?;
    }
    Ok(())
}

fn drives(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let more = cx.state.more.clone();
    if let Some(error) = &more.drives_error {
        return unread(cx, content, error);
    }
    let (card, _) = list_card(
        cx,
        content,
        "app.settings.storage.title",
        "app.settings.storage.sub",
        (more.drives.len(), "app.settings.storage.none"),
    )?;
    let count = more.drives.len();
    for (n, drive) in more.drives.iter().enumerate() {
        let name = if drive.own {
            k("app.settings.storage.internal")
        } else {
            let (kind, total) = (drive.kind.word(), drive.total_bytes);
            Label::data(&drive_name(kind, &drive.name, total, cx.tr))
        };
        let used = drive.total_bytes.saturating_sub(drive.free_bytes);
        let sizes =
            [drive.free_bytes, drive.total_bytes, used].map(|bytes| format_size(bytes, cx.tr));
        let (free, total, used_text) = (sizes[0].as_str(), sizes[1].as_str(), sizes[2].as_str());
        let usage = Label::key_with(
            "app.settings.storage.usage",
            &[("free", free), ("total", total)],
        );
        let mut row = Row::new(name).sublabel(usage);
        if n + 1 == count {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        let share = if drive.total_bytes == 0 {
            0.0
        } else {
            used as f32 / drive.total_bytes as f32
        };
        let bar = Progress::new(Label::key_with(
            "app.settings.storage.used",
            &[("used", used_text), ("total", total)],
        ))
        .value(share);
        cx.ui.add(row, bar)?;
    }
    Ok(())
}

fn updates(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.updates.title"),
        None,
    )?;
    let state = match &cx.state.drivers.firmware {
        Some((_, Some(error))) => k(error),
        Some((phase, None)) => k(phase),
        None => k("app.settings.updates.sub"),
    };
    let row = Row::new(k("app.settings.updates.state"))
        .sublabel(state)
        .last();
    let row = cx.ui.add(card, row)?;
    let end = buttons(cx, row)?;
    // The next step of the release the check found: download it, then install it (a restart
    // from the power menu starts it; the state line says so). That step is the primary button.
    let phase = cx.state.drivers.firmware.as_ref().map(|(p, _)| p.as_str());
    let next = match phase {
        Some("update.state.available" | "update.state.paused") => {
            Some((k("app.settings.updates.download"), Act::UpdateDownload))
        }
        Some("update.state.staged") => {
            Some((k("app.settings.updates.install"), Act::UpdateInstall))
        }
        _ => None,
    };
    let check = Button::new(k("app.settings.updates.check"));
    let check = if next.is_some() {
        check
    } else {
        check.variant(ButtonVariant::Primary)
    };
    cx.act(end, check, Act::FirmwareCheck)?;
    cx.act(
        end,
        Button::new(k("app.settings.updates.usb")),
        Act::FirmwareUsb,
    )?;
    if let Some((label, act)) = next {
        cx.act(end, Button::new(label).variant(ButtonVariant::Primary), act)?;
    }
    Ok(())
}
