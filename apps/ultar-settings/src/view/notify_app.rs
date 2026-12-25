//! Settings › Notifications: what each app may do (draft boards *SettingsNotifyApps* and
//! *SettingsNotifyApp*, OFFEN-PLAN section D). The area's page lists the installed apps with
//! what holds for them; the page of one app has a switch for each of the settings
//! `notifications.app.<app>.*`, which the notification service follows (`ultar-notifyd`
//! `rules.rs`).

use super::{k, more, names, pages, Cx};
use crate::action::Act;
use crate::i18n::label;
use crate::state::{State, SubPage};
use ultar_bus::messages::notify_show::app_setting;
use ultar_bus::messages::settings::{ItemInfo, SettingValue};
use ultar_i18n::collation::collation_key;
use ultar_ui::icon::IconId;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Card, IconButton, InfoBar, Label, Row, Switch, Tone};

/// The settings panel (and area) of these pages.
pub const PANEL: &str = "notifications";
/// The settings of one app, in the order of its page; the others hold only with the first.
pub const KINDS: [&str; 5] = ["enabled", "banner", "sound", "lock_screen", "important"];
/// The setting that shows notifications on the lock screen at all.
const LOCK: &str = "notifications.lock_screen.show";

/// Setting `what` of `app` as the service lists it: what is stored for this app, else what
/// holds for every app until it is changed.
pub fn item<'a>(state: &'a State, app: &str, what: &str) -> Option<&'a ItemInfo> {
    let items = &state.panel(PANEL)?.items;
    let own = app_setting(app, what)?;
    let family = format!("notifications.app.<id>.{what}");
    let find = |key: &str| items.iter().find(|i| i.key == key);
    find(&own).or_else(|| find(&family))
}

fn is_on(item: Option<&ItemInfo>) -> bool {
    matches!(item.map(|i| &i.value), Some(SettingValue::Flag(true)))
}

/// What holds for an app, in one line.
fn summary(state: &State, app: &str) -> Label {
    let on = |what: &str| is_on(item(state, app, what));
    k(
        match (on("enabled"), on("banner"), on("sound"), on("important")) {
            (false, ..) => "app.settings.notify.state.off",
            (_, false, false, _) => "app.settings.notify.state.list",
            (_, false, true, _) => "app.settings.notify.state.no_banner",
            (_, true, false, _) => "app.settings.notify.state.silent",
            (_, true, true, true) => "app.settings.notify.state.important",
            _ => "app.settings.notify.state.on",
        },
    )
}

/// The installed apps below the rows of the area's page, by name.
pub(crate) fn list(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let state = cx.state;
    if state.panel(PANEL).is_none() {
        return Ok(());
    }
    if let Some(error) = &state.more.apps_view.error {
        return more::unread(cx, content, error);
    }
    let named = state.more.apps.iter().enumerate();
    let mut apps: Vec<(String, usize, &str)> = named
        .map(|(n, app)| (names::app_text(cx.tr, &app.id), n, app.id.as_str()))
        .collect();
    apps.sort_by_cached_key(|(name, _, id)| (collation_key(name), *id));
    let (card, _) = more::list_card(
        cx,
        content,
        "app.settings.notify.apps",
        "app.settings.notify.apps.sub",
        (apps.len(), "app.settings.apps.none"),
    )?;
    let last = apps.len().saturating_sub(1);
    for (i, (name, n, id)) in apps.iter().enumerate() {
        let mut row = Row::new(names::app(cx.tr, id)).sublabel(summary(state, id));
        if i == last {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        let open = Label::key_with("app.settings.notify.open", &[("app", name)]);
        let button = IconButton::new(IconId::Forward, open);
        cx.act(row, button, Act::OpenPage(SubPage::NotifyApp(*n)))?;
    }
    Ok(())
}

/// The page of installed app `n`.
pub(crate) fn page(cx: &mut Cx<'_>, content: NodeId, n: usize) -> Result<(), UiError> {
    let state = cx.state;
    let Some(app) = state.more.apps.get(n) else {
        // taken off the device while its page was open
        let title = k("app.settings.notify.apps");
        pages::head(cx, content, title, k("app.settings.notify.app.sub"))?;
        let bar = InfoBar::new(Tone::Info, k("app.settings.notify.gone"));
        return cx.ui.add(content, bar).map(|_| ());
    };
    let title = names::app(cx.tr, &app.id);
    pages::head(cx, content, title, k("app.settings.notify.app.sub"))?;
    let card = cx.ui.add(content, Card::new())?;
    let allowed = is_on(item(state, &app.id, KINDS[0]));
    let locked_out = {
        let items = state.panel(PANEL).map(|p| p.items.iter());
        let lock = items.and_then(|mut i| i.find(|i| i.key == LOCK));
        lock.is_some() && !is_on(lock)
    };
    let rows: Vec<(usize, &ItemInfo)> = (0..KINDS.len())
        .filter_map(|i| Some((i, item(state, &app.id, KINDS[i])?)))
        .collect();
    let last = rows.last().map(|(i, _)| *i);
    for (i, item) in rows {
        let hidden = KINDS[i] == "lock_screen" && locked_out;
        let sub = if hidden {
            k("app.settings.notify.lock_off")
        } else {
            label(&item.description, cx.tr)
        };
        let mut row = Row::new(label(&item.label, cx.tr)).sublabel(sub);
        if Some(i) == last {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        let switch = Switch::new(label(&item.label, cx.tr), is_on(Some(item)));
        let node = cx.act(row, switch, Act::NotifyApp(i))?;
        if (i > 0 && !allowed) || hidden || !item.writable {
            cx.ui.set_disabled(node, true)?;
        }
    }
    Ok(())
}
