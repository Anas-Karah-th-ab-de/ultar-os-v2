//! The Wi-Fi list inside the quick settings (UI plan §3.4: the tile's arrow opens its list in
//! the same sheet). What it shows and what a tap does is the shared model of `ultar-netui`
//! (the desktop and Settings decide alike); here only the phone's view and words. Every state
//! has its words and its way out (rule R3): no service, no adapter, blocked, off, no list,
//! searching, nothing in range, the networks – and the password step with the reason a try
//! failed. The password stays in the field until it goes into the one `net.join` call.

use super::home::small_wrap;
use super::Builder;
use crate::click::Click;
use crate::model::Mobile;
use ultar_bus::messages::net::{JoinOutcome, NetworkInfo, WifiSecurity};
use ultar_netui::wifi::{network_line, NetworkLine, MAX_SSID};
use ultar_netui::{wifi_page, Joining, WifiPage};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{size, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Checkbox, IconButton, Label, List, ListItem, Text, TextField,
};

/// Longest Wi-Fi password: 63 characters (or 64 hex digits).
pub const MAX_PASSWORD: usize = 64;

/// The list, or the password step while one is open.
pub fn panel(b: &mut Builder<'_>, parent: NodeId, m: &Mobile) -> Result<(), UiError> {
    match &m.wifi.joining {
        Some(j) => join(b, parent, j),
        None => list(b, parent, m),
    }
}

/// Back arrow and title.
fn head(b: &mut Builder<'_>, parent: NodeId, key: &str) -> Result<(), UiError> {
    let row = b.flex(
        parent,
        Flex::row().gap(Space::S8).cross(CrossAlign::Center),
        Sizing::AUTO,
    )?;
    let back = IconButton::new(IconId::Back, Label::key("mobile.wifi.back"));
    b.click(row, back, Sizing::AUTO, Click::PanelBack)?;
    let spec = TextSpec::title(TypeSize::S20).weight(Weight::Semibold);
    b.add(row, Text::new(Label::key(key)).spec(spec), Sizing::grow(1))?;
    Ok(())
}

/// The words and the way out of a state without networks.
fn state(page: WifiPage) -> Option<(&'static str, Option<(&'static str, Click)>)> {
    Some(match page {
        WifiPage::NoService => ("mobile.wifi.no_service", None),
        WifiPage::NoAdapter => ("mobile.wifi.no_adapter", None),
        WifiPage::Blocked => ("mobile.wifi.blocked", None),
        WifiPage::Off => (
            "mobile.wifi.off",
            Some(("mobile.wifi.turn_on", Click::WifiOn)),
        ),
        WifiPage::NoList => ("mobile.wifi.no_list", None),
        WifiPage::Loading => ("mobile.wifi.searching", None),
        WifiPage::Empty => (
            "mobile.wifi.none",
            Some(("mobile.wifi.scan", Click::WifiScan)),
        ),
        WifiPage::Ready => return None,
    })
}

/// The networks (connected, saved, strongest first), or the state with its way out, and
/// the way to every setting of Wi-Fi.
fn list(b: &mut Builder<'_>, parent: NodeId, m: &Mobile) -> Result<(), UiError> {
    head(b, parent, "mobile.qs.wifi")?;
    let page = wifi_page(m.status.net.as_ref(), &m.wifi);
    if let Some((key, way_out)) = state(page) {
        let text =
            Text::new(Label::key(key)).spec(TextSpec::new(TypeSize::S14).overflow(Overflow::Wrap));
        b.add(parent, text, Sizing::AUTO)?;
        if page == WifiPage::Loading {
            b.add(
                parent,
                ultar_ui::widgets::Progress::new(Label::key(key)),
                Sizing::AUTO,
            )?;
        }
        if let Some((label, click)) = way_out {
            let button = Button::new(Label::key(label)).variant(ButtonVariant::Primary);
            b.click(parent, button, touch(), click)?;
        }
    } else {
        let networks = List::new().name(Label::key("mobile.wifi.networks"));
        let networks = b.add(parent, networks, Sizing::AUTO)?;
        for n in m.wifi.listed() {
            let id = b.click(
                networks,
                row(n, m),
                Sizing::AUTO,
                Click::Network(n.ssid.clone()),
            )?;
            if !n.joinable && !n.connected {
                b.ui.set_disabled(id, true)?;
            }
        }
        let again = Button::new(Label::key("mobile.wifi.scan")).variant(ButtonVariant::Quiet);
        b.click(parent, again, touch(), Click::WifiScan)?;
    }
    let settings = Button::new(Label::key("mobile.wifi.settings")).variant(ButtonVariant::Quiet);
    b.click(parent, settings, touch(), Click::WifiSettings)?;
    Ok(())
}

/// One network: its name, the line under it (connected, saved, open, secured, joining …).
fn row(n: &NetworkInfo, m: &Mobile) -> ListItem {
    let name: String = n.ssid.chars().take(MAX_SSID).collect();
    let signal = n.signal_percent.min(100).to_string();
    let key = if m.wifi.join_running() == Some(n.ssid.as_str()) {
        "mobile.wifi.joining"
    } else {
        line_key(n)
    };
    let icon = if n.security == WifiSecurity::Open {
        IconId::Wifi
    } else {
        IconId::Lock
    };
    let item = ListItem::new(Label::data(&name))
        .sublabel(Label::key_with(key, &[("signal", &signal)]))
        .icon(icon);
    if n.connected {
        item.selected()
    } else {
        item
    }
}

/// Catalog key of a network's line.
pub fn line_key(n: &NetworkInfo) -> &'static str {
    match network_line(n) {
        NetworkLine::Connected => "mobile.wifi.connected",
        NetworkLine::Unsupported => "mobile.wifi.unsupported",
        NetworkLine::SavedOpen => "mobile.wifi.saved_open",
        NetworkLine::Open => "mobile.wifi.open",
        NetworkLine::Saved => "mobile.wifi.saved",
        NetworkLine::Secured => "mobile.wifi.secured",
    }
}

/// Catalog key of the line under the password field after a try that did not connect: the
/// cause, with the way out on the same sheet (type again, or cancel).
pub fn join_error_key(outcome: JoinOutcome) -> &'static str {
    match outcome {
        JoinOutcome::Connected => "mobile.wifi.join.connected",
        JoinOutcome::NoDevice => "mobile.wifi.join.no_device",
        JoinOutcome::RadioOff => "mobile.wifi.join.radio_off",
        JoinOutcome::NotFound => "mobile.wifi.join.not_found",
        JoinOutcome::PasswordNeeded => "mobile.wifi.join.password_needed",
        JoinOutcome::BadPassword => "mobile.wifi.join.bad_password",
        JoinOutcome::WrongPassword => "mobile.wifi.join.wrong_password",
        JoinOutcome::Unsupported => "mobile.wifi.join.unsupported",
        JoinOutcome::Refused => "mobile.wifi.join.refused",
        JoinOutcome::Timeout => "mobile.wifi.join.timeout",
        JoinOutcome::Busy => "mobile.wifi.join.busy",
        JoinOutcome::Failed => "mobile.wifi.join.failed",
    }
}

/// The password step: the network, the field (its error says why the last try failed),
/// "save this network", join (the one main action) and cancel.
fn join(b: &mut Builder<'_>, parent: NodeId, j: &Joining) -> Result<(), UiError> {
    head(b, parent, "mobile.wifi.join.title")?;
    let name: String = j.ssid.chars().take(MAX_SSID).collect();
    let spec = TextSpec::new(TypeSize::S16).weight(Weight::Semibold);
    b.add(
        parent,
        Text::new(Label::data(&name)).spec(spec),
        Sizing::AUTO,
    )?;
    let field = TextField::password(Label::key_with(
        "mobile.wifi.join.password",
        &[("name", &name)],
    ))
    .labelled()
    .max_len(MAX_PASSWORD);
    let field = b.add(parent, field, Sizing::AUTO)?;
    b.built.wifi_password = Some(field);
    b.ui.set_disabled(field, j.busy)?;
    let error = j.failed.map(|o| Label::key(join_error_key(o)));
    b.ui.set_error(field, error)?;
    if j.type_again() {
        b.add(
            parent,
            small_wrap(Label::key("mobile.wifi.join.again")),
            Sizing::AUTO,
        )?;
    }
    let remember = Checkbox::new(Label::key("mobile.wifi.join.remember"), j.remember);
    b.click(parent, remember, Sizing::AUTO, Click::WifiRemember)?;
    let buttons = b.flex(
        parent,
        Flex::column().gap(Space::S8).main(MainAlign::Start),
        Sizing::AUTO,
    )?;
    let connect =
        Button::new(Label::key("mobile.wifi.join.connect")).variant(ButtonVariant::Primary);
    let connect = b.click(buttons, connect, touch(), Click::WifiJoin)?;
    b.ui.set_disabled(connect, j.busy)?;
    b.ui.set_loading(connect, j.busy)?;
    let cancel = Button::new(Label::key("mobile.wifi.join.cancel"));
    b.click(buttons, cancel, touch(), Click::WifiCancel)?;
    Ok(())
}

/// A full-width button of finger size.
fn touch() -> Sizing {
    Sizing::AUTO.with_height(size::TARGET_TOUCH_MIN)
}
