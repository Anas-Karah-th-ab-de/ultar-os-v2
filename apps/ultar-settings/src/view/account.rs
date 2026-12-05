//! Settings > Accounts > Ultar account (board *Account*, DESKTOP-SPEC §12.1).

use super::{k, metrics, muted, section, spec, Cx};
use crate::action::Act;
use ultar_bus::messages::account_service::{
    AccountService, AccountState, DeviceEntry, Pairing, Phase,
};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Badge, BarEdge, Button, ButtonVariant, Card, EmptyState, IconButton, InfoBar, Label, Row,
    Switch, Text, TextField, Tone,
};

/// Longest typed user name, password and server address in bytes.
pub const MAX_FIELD: usize = 256;

/// Catalog key stem of an account service.
pub fn service_key(s: AccountService) -> &'static str {
    match s {
        AccountService::Calls => "app.settings.account.svc.calls",
        AccountService::Vpn => "app.settings.account.svc.vpn",
        AccountService::StorePurchases => "app.settings.account.svc.store",
        AccountService::Backup => "app.settings.account.svc.backup",
        AccountService::MeshOverInternet => "app.settings.account.svc.mesh",
    }
}

/// Narrowest the middle column (sign-in) may be beside the other two.
const MIDDLE_MIN: f32 = 320.0;

/// The account service's key of "no account server is set".
const NO_SERVER: &str = "accountd.link.no_server";

/// The account service's key of a refused sign-in password (the only failure that uses up an
/// attempt).
const WRONG_PASSWORD: &str = "accountd.link.wrong_password";

fn header_row(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let row = cx.ui.add(
        content,
        Flex::row().gap(Space::S8).cross(CrossAlign::Center),
    )?;
    let back = IconButton::new(IconId::Back, k("app.settings.account.back"));
    cx.act(row, back, Act::AccountBack)?;
    cx.ui.add(
        row,
        Text::new(k("app.settings.account.title")).spec(spec::page_title()),
    )?;
    Ok(())
}

/// Builds the page.
pub fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    header_row(cx, content)?;
    let columns = cx.ui.add(
        content,
        Flex::row().gap(Space::S16).cross(CrossAlign::Start),
    )?;
    // three columns only when all of them fit (status, account, devices); else one below the other
    let gaps = 2.0 * Space::S16.points();
    let three =
        metrics::account_status_column() + metrics::account_devices_column() + MIDDLE_MIN + gaps;
    let narrow = super::shell::compact(cx.ui) || super::content_width(cx.ui) < three;
    let (a, b, c) = if narrow {
        (Sizing::grow(1), Sizing::grow(1), Sizing::grow(1))
    } else {
        (
            Sizing::width(metrics::account_status_column()),
            Sizing::grow(1),
            Sizing::width(metrics::account_devices_column()),
        )
    };
    let parent = if narrow {
        cx.ui.add(content, Flex::column().gap(Space::S16))?
    } else {
        columns
    };
    let col1 = cx.ui.add_sized(parent, Flex::column().gap(Space::S16), a)?;
    status_card(cx, col1)?;
    let col2 = cx.ui.add_sized(parent, Flex::column().gap(Space::S16), b)?;
    account_card(cx, col2)?;
    let col3 = cx.ui.add_sized(parent, Flex::column().gap(Space::S16), c)?;
    devices_card(cx, col3)
}

fn state(cx: &Cx<'_>) -> AccountState {
    cx.state.account.state.clone().unwrap_or_default()
}

/// Signed in with a working account (an older account waiting for the portal link is not).
fn working(st: &AccountState) -> bool {
    matches!(st.phase, Phase::SignedIn | Phase::Offline)
}

fn status_card(cx: &mut Cx<'_>, col: NodeId) -> Result<(), UiError> {
    let st = state(cx);
    let signed_in = working(&st) || st.phase == Phase::LinkRequired;
    let title = if signed_in { "signed_in" } else { "signed_out" };
    let (card, _) = section(
        cx.ui,
        col,
        Sizing::AUTO,
        k(&format!("app.settings.account.{title}")),
        Some(k("app.settings.account.purpose")),
    )?;
    let body = cx.ui.add(
        card,
        Flex::column()
            .padding(Padding::all(Space::S16))
            .gap(Space::S12),
    )?;
    status_bar(cx, body, &st)?;
    match (&st.pairing, st.phase) {
        (Some(p), Phase::Pairing) => pairing_block(cx, body, p)?,
        (_, Phase::SignedIn | Phase::Offline) => {}
        _ => portal_form(cx, body, &st)?,
    }
    let server = TextField::new(k("app.settings.account.server"))
        .labelled()
        .direction(ultar_ui::widgets::TextDirection::Ltr)
        .max_len(MAX_FIELD)
        .text(&cx.state.account.server);
    let server = cx.act(body, server, Act::AccountServer)?;
    if signed_in || cx.state.account.state.is_none() {
        cx.ui.set_disabled(server, true)?;
        cx.ui
            .set_tooltip(server, Some(k("app.settings.account.server.locked")))?;
    }
    Ok(())
}

fn status_bar(cx: &mut Cx<'_>, body: NodeId, st: &AccountState) -> Result<(), UiError> {
    let bar = if let Some(error) = &cx.state.account.error {
        Some(
            InfoBar::new(Tone::Danger, k("app.settings.account.unavailable"))
                .message(crate::i18n::label(error, cx.tr)),
        )
    } else {
        match st.phase {
            Phase::Offline => Some(
                InfoBar::new(Tone::Warning, k("app.settings.account.offline"))
                    .message(k("app.settings.account.offline.sub")),
            ),
            Phase::LinkRequired => Some(
                InfoBar::new(Tone::Warning, k("app.settings.account.link_required"))
                    .message(k("app.settings.account.link_required.sub")),
            ),
            Phase::Locked => {
                let m = st.locked_minutes.to_string();
                Some(
                    InfoBar::new(Tone::Danger, k("app.settings.account.locked")).message(
                        Label::key_with("app.settings.account.locked.sub", &[("n", &m)]),
                    ),
                )
            }
            _ => st.error.as_ref().map(|e| {
                let reason = crate::i18n::label(e, cx.tr);
                // the attempts left only after a refused password: a server that cannot be
                // reached (or any other reason) uses none up and says only why
                let message = if e.key == WRONG_PASSWORD {
                    let remaining = st.attempts_remaining.to_string();
                    Label::key_with(
                        "app.settings.account.failed.sub",
                        &[("reason", &reason.resolve(cx.tr)), ("n", &remaining)],
                    )
                } else {
                    reason
                };
                // no account server (the honest state of a device without one) is information,
                // not a failed sign-in: nobody tried
                if e.key == NO_SERVER {
                    InfoBar::new(Tone::Info, k("app.settings.account.no_server")).message(message)
                } else {
                    InfoBar::new(Tone::Danger, k("app.settings.account.failed")).message(message)
                }
            }),
        }
    };
    if let Some(bar) = bar {
        cx.ui.add(body, bar)?;
    }
    Ok(())
}

/// Signed out (or an older account waiting for its link): sign in with the KM account of the
/// company portal. Name and password of an older Ultar account are optional: given, that account
/// is taken over once.
fn portal_form(cx: &mut Cx<'_>, body: NodeId, st: &AccountState) -> Result<(), UiError> {
    muted(cx.ui, body, k("app.settings.account.portal.sub"))?;
    let portal = Button::new(k("app.settings.account.portal"))
        .variant(ButtonVariant::Primary)
        .icon(IconId::Qr);
    // Boards: the button as wide as its text, at the start edge.
    let line = cx.ui.add(body, Flex::row())?;
    let portal = cx.act(line, portal, Act::AccountPortal)?;
    if st.phase == Phase::Locked || cx.state.account.state.is_none() {
        cx.ui.set_disabled(portal, true)?;
    }
    muted(cx.ui, body, k("app.settings.account.portal.register"))?;
    // an account signed in here is attached by itself; name and password only for another one
    if st.phase == Phase::LinkRequired {
        return Ok(());
    }
    cx.ui.add(
        body,
        Text::new(k("app.settings.account.older")).spec(spec::label()),
    )?;
    muted(cx.ui, body, k("app.settings.account.older.sub"))?;
    let user = TextField::new(k("app.settings.account.user"))
        .labelled()
        .direction(ultar_ui::widgets::TextDirection::Ltr)
        .max_len(MAX_FIELD)
        .text(&cx.state.account.user);
    cx.act(body, user, Act::AccountUser)?;
    // Boards: the password field and its show button beside it (bottoms aligned).
    let line = cx
        .ui
        .add(body, Flex::row().gap(Space::S8).cross(CrossAlign::End))?;
    let password = TextField::password(k("app.settings.account.password"))
        .direction(ultar_ui::widgets::TextDirection::Auto)
        .labelled()
        .reveal_outside()
        .max_len(MAX_FIELD);
    cx.act_sized(line, password, Sizing::grow(1), Act::AccountPassword)?;
    let show = IconButton::new(IconId::Eye, k("app.settings.account.show"));
    cx.act(line, show, Act::AccountShow)?;
    Ok(())
}

/// The waiting sign-in: QR code of the address with the code, the code large, where to type it.
fn pairing_block(cx: &mut Cx<'_>, body: NodeId, p: &Pairing) -> Result<(), UiError> {
    let narrow = super::narrow(cx.ui);
    let line = Flex::row().gap(Space::S16).cross(CrossAlign::Center);
    let line = cx.ui.add(body, super::reflow(line, narrow))?;
    match ultar_ui::widgets::QrCode::new(
        k("app.settings.account.pairing.qr"),
        p.url_complete.as_bytes(),
    ) {
        Ok(qr) => {
            cx.ui.add(line, qr)?;
        }
        Err(_) => {
            let icon =
                ultar_ui::widgets::Icon::new(IconId::Qr).name(k("app.settings.account.pairing.qr"));
            cx.ui.add(line, icon)?;
        }
    }
    let texts = cx
        .ui
        .add_sized(line, Flex::column().gap(Space::S4), super::beside(narrow))?;
    muted(cx.ui, texts, k("app.settings.account.pairing.code"))?;
    let big = ultar_ui::paint::TextSpec::new(TypeSize::S20)
        .weight(ultar_ui::text::Weight::Bold)
        .role(ultar_ui::text::FontRole::Mono);
    cx.ui
        .add(texts, Text::new(Label::data(&p.code)).spec(big))?;
    let minutes = p.minutes_remaining.to_string();
    muted(
        cx.ui,
        texts,
        Label::key_with(
            "app.settings.account.pairing.sub",
            &[("url", &p.url), ("n", &minutes)],
        ),
    )?;
    let wait = cx
        .ui
        .add(body, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    cx.ui.add(
        wait,
        Badge::new(k("app.settings.account.pairing.waiting")).tone(Tone::Info),
    )?;
    let cancel = Button::new(k("app.settings.cancel"));
    cx.act(wait, cancel, Act::AccountPortalCancel)?;
    Ok(())
}

fn account_card(cx: &mut Cx<'_>, col: NodeId) -> Result<(), UiError> {
    let st = state(cx);
    if !working(&st) {
        let card = cx.ui.add(col, Card::padded())?;
        let empty = EmptyState::new(IconId::Cloud, k("app.settings.account.none"))
            .message(k("app.settings.account.none.sub"));
        cx.ui.add(card, empty)?;
        return Ok(());
    }
    let card = cx.ui.add(col, Card::new())?;
    let narrow = super::narrow(cx.ui);
    let head = cx.ui.add(
        card,
        Card::rule(BarEdge::Bottom).flex(super::reflow(
            Flex::row()
                .padding(Padding::all(Space::S16))
                .gap(Space::S12)
                .cross(CrossAlign::Center),
            narrow,
        )),
    )?;
    // Boards: a 48-point avatar place with the cloud in its middle.
    let avatar = cx.ui.add_sized(
        head,
        Flex::row()
            .main(ultar_ui::layout::MainAlign::Center)
            .cross(CrossAlign::Center),
        Sizing::width(Space::S48.points()).with_height(Space::S48.points()),
    )?;
    cx.ui
        .add(avatar, ultar_ui::widgets::Icon::new(IconId::Cloud))?;
    let names = cx
        .ui
        .add_sized(head, Flex::column(), super::beside(narrow))?;
    cx.ui.add(
        names,
        Text::new(Label::data(&st.user)).spec(spec::card_title()),
    )?;
    muted(cx.ui, names, Label::data(&st.server))?;
    cx.ui.add(
        head,
        Badge::new(k("app.settings.account.signed_in"))
            .tone(Tone::Success)
            .with_icon(),
    )?;
    number_block(cx, card, &st)?;
    service_rows(cx, card, &st)?;
    account_buttons(cx, card)
}

/// Unix seconds now.
fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The state of a paid function: "active until …", "ran out on …" or "not bought".
fn paid_label(cx: &Cx<'_>, st: &AccountState, feature: &str) -> Label {
    let date = |until: u64| {
        i64::try_from(until)
            .ok()
            .and_then(|s| ultar_i18n::Date::from_unix_seconds(s, 0).ok())
            .map(|d| ultar_i18n::datefmt::format_date_numeric(d, cx.tr))
            .unwrap_or_default()
    };
    match st.features.iter().find(|f| f.feature == feature) {
        Some(f) if f.until > now_secs() => Label::key_with(
            "app.settings.account.paid.until",
            &[("date", &date(f.until))],
        ),
        Some(f) => Label::key_with(
            "app.settings.account.paid.ended",
            &[("date", &date(f.until))],
        ),
        None => k("app.settings.account.paid.none"),
    }
}

fn service_rows(cx: &mut Cx<'_>, card: NodeId, st: &AccountState) -> Result<(), UiError> {
    for s in AccountService::ALL {
        let key = service_key(s);
        // VPN and calls are bought in the portal: the row says until when (or that they are not)
        let sub = match s.paid_feature() {
            Some(f) => paid_label(cx, st, f),
            None => k(&format!("{key}.sub")),
        };
        let row = Row::new(k(key)).sublabel(sub);
        let row = cx.ui.add(card, row)?;
        let on = st.services.contains(&s);
        let switch = cx.act(row, Switch::new(k(key), on), Act::AccountServiceSwitch(s))?;
        if st.phase == Phase::Offline {
            cx.ui.set_disabled(switch, true)?;
        }
    }
    // the helper's key functions: bought in the portal, used by the helper (no switch here)
    let row = Row::new(k("app.settings.account.svc.helper")).sublabel(paid_label(cx, st, "helper"));
    cx.ui.add(card, row)?;
    Ok(())
}

fn account_buttons(cx: &mut Cx<'_>, card: NodeId) -> Result<(), UiError> {
    // Boards: one wrapping row under a hairline; deleting the account comes last.
    let buttons = cx.ui.add(
        card,
        Card::rule(BarEdge::Top).flex(
            Flex::row()
                .padding(Padding::all(Space::S16))
                .gap(Space::S8)
                .wrap(),
        ),
    )?;
    let change = Button::new(k("app.settings.account.change_password"));
    cx.act(buttons, change, Act::AccountChangePassword)?;
    let out = Button::new(k("app.settings.account.sign_out"));
    cx.act(buttons, out, Act::AccountSignOut)?;
    let delete = Button::new(k("app.settings.account.delete"))
        .variant(ButtonVariant::Danger)
        .icon(IconId::Trash);
    cx.act(buttons, delete, Act::AccountDelete)?;
    Ok(())
}

fn number_block(cx: &mut Cx<'_>, card: NodeId, st: &AccountState) -> Result<(), UiError> {
    let block = cx.ui.add(
        card,
        Card::rule(BarEdge::Bottom).flex(
            Flex::column()
                .padding(Padding::all(Space::S16))
                .gap(Space::S12),
        ),
    )?;
    let narrow = super::narrow(cx.ui);
    let line = Flex::row().gap(Space::S16).cross(CrossAlign::Center);
    let line = cx.ui.add(block, super::reflow(line, narrow))?;
    match ultar_ui::widgets::QrCode::new(k("app.settings.account.qr_image"), st.number.as_bytes()) {
        Ok(qr) => {
            cx.ui.add(line, qr)?;
        }
        Err(_) => {
            let icon =
                ultar_ui::widgets::Icon::new(IconId::Qr).name(k("app.settings.account.qr_image"));
            cx.ui.add(line, icon)?;
        }
    }
    let texts = cx
        .ui
        .add_sized(line, Flex::column(), super::beside(narrow))?;
    muted(cx.ui, texts, k("app.settings.account.number"))?;
    let big = ultar_ui::paint::TextSpec::new(TypeSize::S20)
        .weight(ultar_ui::text::Weight::Bold)
        .role(ultar_ui::text::FontRole::Mono);
    cx.ui
        .add(texts, Text::new(Label::data(&st.number)).spec(big))?;
    muted(cx.ui, texts, k("app.settings.account.number.sub"))?;
    let buttons = cx.ui.add(block, Flex::row().gap(Space::S8))?;
    let copied = cx.state.account.copied;
    let copy_key = if copied {
        "app.settings.account.copied"
    } else {
        "app.settings.account.copy"
    };
    let copy = Button::new(k(copy_key)).icon(IconId::Copy);
    let copy = cx.act(buttons, copy, Act::AccountCopy)?;
    cx.ui
        .set_tooltip(copy, Some(k("app.settings.account.copy.name")))?;
    let qr = Button::new(k("app.settings.account.qr")).icon(IconId::Qr);
    cx.act(buttons, qr, Act::AccountQr)?;
    Ok(())
}

fn devices_card(cx: &mut Cx<'_>, col: NodeId) -> Result<(), UiError> {
    let st = state(cx);
    let (card, _) = section(
        cx.ui,
        col,
        Sizing::AUTO,
        k("app.settings.account.devices"),
        Some(k("app.settings.account.devices.sub")),
    )?;
    if st.devices.is_empty() {
        let body = cx
            .ui
            .add(card, Flex::column().padding(Padding::all(Space::S16)))?;
        muted(cx.ui, body, k("app.settings.account.devices.none"))?;
        return Ok(());
    }
    for (i, d) in st.devices.iter().enumerate() {
        device_item(cx, card, i, d)?;
    }
    Ok(())
}

fn device_item(cx: &mut Cx<'_>, card: NodeId, i: usize, d: &DeviceEntry) -> Result<(), UiError> {
    let item = cx.ui.add(
        card,
        Card::rule(BarEdge::Bottom).flex(
            Flex::column()
                .padding(Padding::symmetric(Space::S16, Space::S8))
                .gap(Space::S8),
        ),
    )?;
    let texts_h = super::lines_height(cx.ui, TypeSize::S15, 1.0)
        + super::lines_height(cx.ui, TypeSize::S13, 1.0);
    let line = cx.ui.add_sized(
        item,
        Flex::row().gap(Space::S12).cross(CrossAlign::Center),
        Sizing::AUTO.with_height(texts_h),
    )?;
    let icon = match d.kind.as_str() {
        "phone" => IconId::Phone,
        "laptop" => IconId::Device,
        _ => IconId::Monitor,
    };
    cx.ui.add(
        line,
        ultar_ui::widgets::Icon::new(icon).color(ultar_ui::tokens::ColorRole::TextMuted),
    )?;
    let texts = cx.ui.add_sized(line, Flex::column(), Sizing::grow(1))?;
    cx.ui
        .add(texts, Text::new(Label::data(&d.name)).spec(spec::label()))?;
    let kind = format!("app.settings.account.kind.{}", d.kind);
    let kind = if cx.tr.has(&kind) {
        kind
    } else {
        "app.settings.account.kind.device".into()
    };
    let kind = cx.tr.t(&kind).into_owned();
    let seen = if d.last_seen == 0 {
        Label::key_with("app.settings.account.active_now", &[("kind", &kind)])
    } else {
        Label::key_with("app.settings.account.last_seen", &[("kind", &kind)])
    };
    muted(cx.ui, texts, seen)?;
    device_actions(cx, item, i, d)
}

/// The actions of a device of the account (or the "this device" badge), at the end.
fn device_actions(cx: &mut Cx<'_>, item: NodeId, i: usize, d: &DeviceEntry) -> Result<(), UiError> {
    // the badge: 24 high plus its two borders (CSS content box)
    let actions_h = if d.this_device { 26.0 } else { 32.0 };
    let actions = cx.ui.add_sized(
        item,
        Flex::row()
            .gap(Space::S8)
            .cross(CrossAlign::Center)
            .main(ultar_ui::layout::MainAlign::End),
        Sizing::AUTO.with_height(actions_h),
    )?;
    if d.this_device {
        let badge = Badge::new(k("app.settings.account.this_device"))
            .tone(Tone::Success)
            .with_icon();
        cx.ui.add(actions, badge)?;
        return Ok(());
    }
    let out = Button::new(k("app.settings.account.device.sign_out")).variant(ButtonVariant::Quiet);
    let out = cx.act(actions, out, Act::AccountDeviceSignOut(i))?;
    let name = Label::key_with(
        "app.settings.account.device.sign_out.name",
        &[("name", &d.name)],
    );
    cx.ui.set_accessible_name(out, Some(name))?;
    let remove =
        Button::new(k("app.settings.account.device.remove")).variant(ButtonVariant::Danger);
    let remove = cx.act(actions, remove, Act::AccountDeviceRemove(i))?;
    let name = Label::key_with(
        "app.settings.account.device.remove.name",
        &[("name", &d.name)],
    );
    cx.ui.set_accessible_name(remove, Some(name))?;
    Ok(())
}
