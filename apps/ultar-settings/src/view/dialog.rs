//! Dialogs of the app: driver switch, update from a drive, change password, delete account,
//! remove device, QR code. The "keep these display settings?" question is not here: the
//! system dialog service asks it (it follows `settings.pending`).

use super::{k, muted, View};
use crate::action::{Act, NetAct};
use crate::state::{DialogPurpose, State};
use ultar_ui::layout::Flex;
use ultar_ui::paint::TextSpec;
use ultar_ui::tokens::{Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Dialog, InfoBar, Label, Text, TextDirection, TextField, Tone,
};

/// Longest text typed into a dialog field.
pub const MAX_FIELD: usize = 512;

pub(super) struct Spec {
    title: &'static str,
    message: Label,
    fields: Vec<(&'static str, bool)>,
    ok: &'static str,
    danger: bool,
    /// The first field starts with this text (a name, in its own direction).
    pub(super) prefill: Option<String>,
    /// What the fields start with, read from left to right (numbers, addresses).
    pub(super) texts: Vec<String>,
    /// A second choice beside the confirming button ([`Act::DialogAlt`]).
    pub(super) alt: Option<&'static str>,
    /// Longest text of a field (bytes).
    max: usize,
}

pub(super) fn plain(
    title: &'static str,
    message: Label,
    ok: &'static str,
    fields: &[(&'static str, bool)],
    danger: bool,
) -> Spec {
    Spec {
        title,
        message,
        fields: fields.to_vec(),
        ok,
        danger,
        prefill: None,
        texts: Vec::new(),
        alt: None,
        max: MAX_FIELD,
    }
}

fn driver_name(state: &State, row: usize, alt: usize) -> String {
    let d = state.drivers.devices.get(row);
    let offered = d.map(crate::update::offered_drivers).unwrap_or_default();
    offered
        .get(alt)
        .map_or_else(String::new, |a| format!("{} {}", a.id, a.version))
}

fn device_name(state: &State, n: usize) -> String {
    let devices = state.account.state.as_ref().map(|s| s.devices.as_slice());
    devices
        .and_then(|d| d.get(n))
        .map_or_else(String::new, |d| d.name.clone())
}

const PW_FIELDS: [(&str, bool); 3] = [
    ("app.settings.dialog.pw.old", true),
    ("app.settings.dialog.pw.new", true),
    ("app.settings.dialog.pw.again", true),
];

/// "Forget …?": a question without fields whose answer cannot be taken back.
fn forget(purpose: DialogPurpose) -> Spec {
    let (ok, title, text) = match purpose {
        DialogPurpose::CloudClear => (
            "app.settings.cloud.clear",
            "app.settings.cloud.clear.title",
            "app.settings.cloud.clear.text",
        ),
        _ => (
            "app.settings.helper.forget",
            "app.settings.helper.forget.title",
            "app.settings.helper.forget.text",
        ),
    };
    plain(title, k(text), ok, &[], true)
}

fn spec(state: &State, purpose: DialogPurpose) -> Spec {
    let d = "app.settings.dialog.";
    match purpose {
        DialogPurpose::DriverSwitch { row, alt } => {
            let name = driver_name(state, row, alt);
            let text = Label::key_with(format!("{d}switch.text"), &[("driver", &name)]);
            plain(
                "app.settings.dialog.switch",
                text,
                "app.settings.dialog.switch.ok",
                &[],
                false,
            )
        }
        DialogPurpose::RemoveDevice(n) => {
            let name = device_name(state, n);
            let text = Label::key_seen(format!("{d}remove.text"), &[("name", &name)]);
            let ok = "app.settings.account.device.remove";
            plain("app.settings.dialog.remove", text, ok, &[], true)
        }
        DialogPurpose::UserRemove(n)
        | DialogPurpose::UserDelete(n)
        | DialogPurpose::UserRename(n) => super::users::dialog(state, purpose, n),
        // users.new_kind: the dialog says which kind the new user will be.
        DialogPurpose::UserAdd => user_add(state),
        DialogPurpose::MeshPairShow | DialogPurpose::MeshPairJoin | DialogPurpose::MeshUnpair => {
            mesh(state, purpose)
        }
        // the key is typed hidden and never shown again
        DialogPurpose::CloudKey => plain(
            "app.settings.cloud.key.title",
            k("app.settings.cloud.key.text"),
            "app.settings.cloud.key.save",
            &[("app.settings.cloud.key.field", true)],
            false,
        ),
        DialogPurpose::CloudAddress => plain(
            "app.settings.cloud.address.title",
            k("app.settings.cloud.address.text"),
            "app.settings.cloud.key.save",
            &[("app.settings.cloud.address", false)],
            false,
        ),
        DialogPurpose::CloudClear | DialogPurpose::HelperForget => forget(purpose),
        DialogPurpose::ForeignRemove => foreign_remove(state),
        DialogPurpose::NetRuleMore => super::net_rules::dialog(state),
        DialogPurpose::VpnRemove(n) => super::net_vpn::dialog(state, n),
        DialogPurpose::Fix => fix(state),
        DialogPurpose::FlowSteps | DialogPurpose::FlowOpen(_) => flow(state, purpose),
        other => fixed(other),
    }
}

/// Name and password of the Wi-Fi for guests; what is left empty stays.
fn share() -> Spec {
    let fields = [
        ("app.settings.wifi.hidden.name", false),
        ("app.settings.net.share.wifi.password", true),
    ];
    let title = "app.settings.net.share.wifi";
    let text = k("app.settings.net.share.wifi.text");
    plain(title, text, "app.settings.net.ipv6.use", &fields, false)
}

/// A fixed IPv6 address: with prefix, the router, the name servers.
fn ipv6() -> Spec {
    let fields = [
        ("app.settings.net.ipv6.address", false),
        ("app.settings.net.ipv6.router", false),
        ("app.settings.net.ipv6.dns", false),
    ];
    let title = "app.settings.net.ipv6.dialog";
    let text = k("app.settings.net.ipv6.dialog.text");
    plain(title, text, "app.settings.net.ipv6.use", &fields, false)
}

/// The line of a public key (an RSA key is far longer than any other text typed here).
fn ssh_key() -> Spec {
    let field = [("app.settings.developer.add.field", false)];
    Spec {
        max: ultar_bus::messages::ssh::MAX_KEY_LINE,
        ..plain(
            "app.settings.developer.add.title",
            k("app.settings.developer.add.text"),
            "app.settings.developer.add.ok",
            &field,
            false,
        )
    }
}

/// "New routine": name, time (time trigger) and steps; or one routine with Delete.
fn flow(state: &State, purpose: DialogPurpose) -> Spec {
    let f = &state.status.helper.flows;
    if let DialogPurpose::FlowOpen(n) = purpose {
        let flow = f.flows().get(n);
        let name = flow.map_or("", |f| f.name.as_str());
        let steps = flow.map_or_else(String::new, |f| f.steps.join(" · "));
        let (kind, arg) = flow.map_or(("manual", String::new()), |f| {
            super::flows::trigger_parts(&f.trigger)
        });
        let text = Label::key_with(
            format!("app.settings.flows.open.text.{kind}"),
            &[("name", name), ("steps", &steps), ("arg", &arg)],
        );
        return plain(
            "app.settings.flows.open.title",
            text,
            "app.settings.flows.delete",
            &[],
            true,
        );
    }
    const TIMED: [(&str, bool); 3] = [
        ("app.settings.flows.name", false),
        ("app.settings.flows.time", false),
        ("app.settings.flows.words", false),
    ];
    let timed = f.draft.trigger == crate::state::flows::TriggerKind::Time;
    let fields: &[(&str, bool)] = if timed { &TIMED } else { &[TIMED[0], TIMED[2]] };
    plain(
        "app.settings.flows.steps.title",
        k("app.settings.flows.steps.text"),
        "app.settings.flows.save",
        fields,
        false,
    )
}

/// "Do this?" before a fix of the problem solver: what it changes, in plain words.
fn fix(state: &State) -> Spec {
    let ok = state.fix.as_ref().map_or("app.settings.close", |f| f.key());
    let text = k(&format!("{ok}.ask"));
    plain("app.settings.fix.ask", text, ok, &[], false)
}

/// "Remove this app from another system?": says whether its data stays.
fn foreign_remove(state: &State) -> Spec {
    let f = &state.status.foreign;
    let name = f.app().map_or("", |a| a.name.as_str());
    let text = if f.keep_data {
        "app.settings.foreign.remove.text.keep"
    } else {
        "app.settings.foreign.remove.text"
    };
    plain(
        "app.settings.foreign.remove.title",
        Label::key_seen(text, &[("name", name)]),
        "app.settings.foreign.remove",
        &[],
        true,
    )
}

/// The three dialogs of Settings › Mesh (boards *MeshPairShow*, *MeshPairJoin*; unpair).
fn mesh(state: &State, purpose: DialogPurpose) -> Spec {
    let m = &state.status.mesh;
    let near = m.near();
    let joined = near.iter().find(|p| Some(&p.id) == m.join.as_ref());
    let name = match purpose {
        DialogPurpose::MeshPairJoin => joined.map_or("", |p| p.name.as_str()),
        // the other device lists this one by its name: that is where the number goes
        DialogPurpose::MeshPairShow => m.state.as_ref().map_or("", |s| s.name.as_str()),
        _ => m.leaving().map_or("", |p| p.name.as_str()),
    };
    let text = |key: &str| Label::key_seen(key, &[("name", name)]);
    match purpose {
        DialogPurpose::MeshPairShow => plain(
            "app.settings.mesh.pair.show",
            text("app.settings.mesh.pair.show.text"),
            "app.settings.cancel",
            &[],
            false,
        ),
        DialogPurpose::MeshPairJoin => {
            // a code read from a QR code stands in the field; the person still confirms
            let message = match m.scanned {
                Some(_) => "app.settings.mesh.scan.text",
                None => "app.settings.mesh.pair.join.text",
            };
            let mut spec = plain(
                "app.settings.mesh.pair.join.title",
                text(message),
                "app.settings.mesh.pair.join",
                &[("app.settings.mesh.pair.code", false)],
                false,
            );
            spec.prefill = m.scanned.clone();
            spec
        }
        _ => plain(
            "app.settings.mesh.unpair.title",
            text("app.settings.mesh.unpair.text"),
            "app.settings.mesh.unpair",
            &[],
            true,
        ),
    }
}

/// What a dialog shows large: the account number, or the pairing code in two groups.
fn large(state: &State, purpose: DialogPurpose) -> Option<String> {
    match purpose {
        DialogPurpose::Qr => state.account.state.as_ref().map(|a| a.number.clone()),
        DialogPurpose::MeshPairShow => {
            let code = &state.status.mesh.code.as_ref()?.code;
            let (a, b) = code.split_at(code.len().min(3));
            Some(format!("{a} {b}"))
        }
        _ => None,
    }
}

/// The pairing link of the code this device shows (`settings://mesh/pair?device=…&code=…`,
/// [`PairJoin::link`]): what the other device's camera reads (board *MeshPairQR*,
/// OFFEN-PLAN 6.13 (a)). Pairing still needs the person's confirmation over there.
pub fn pair_link(state: &State, purpose: DialogPurpose) -> Option<String> {
    if purpose != DialogPurpose::MeshPairShow {
        return None;
    }
    let mesh = &state.status.mesh;
    let join = ultar_bus::messages::mesh::PairJoin {
        device: mesh.state.as_ref()?.id.clone(),
        code: mesh.code.as_ref()?.code.clone(),
    };
    Some(join.link())
}

/// What the dialog shows large: the account number, or the pairing code – then with its QR
/// code, and on a phone with "Scan another device's code" (board *CompactMeshPairQR*).
fn large_block(
    ui: &mut Ui,
    view: &mut View,
    id: NodeId,
    state: &State,
    purpose: DialogPurpose,
) -> Result<(), UiError> {
    let Some(text) = large(state, purpose) else {
        return Ok(());
    };
    let big = Text::new(Label::data(&text)).spec(TextSpec::title(TypeSize::S28));
    let Some(link) = pair_link(state, purpose) else {
        return ui.add(id, big).map(|_| ());
    };
    pair_code(ui, id, &link, big)?;
    if super::narrow(ui) {
        let scan = ultar_ui::widgets::Button::new(k("app.settings.mesh.pair.scan"))
            .icon(ultar_ui::icon::IconId::Qr);
        let scan = ui.add(id, scan)?;
        view.page.add(scan, Act::MeshScan);
    }
    Ok(())
}

/// Edge of the pairing QR code in points (boards *MeshPairQR*: `qr(48)`, 4 points a unit).
pub const PAIR_QR_EDGE: u16 = 192;

/// The QR code of `link` beside the six digits ("or type the number"). A link the QR code
/// cannot hold leaves the digits alone.
fn pair_code(ui: &mut Ui, dialog: NodeId, link: &str, big: Text) -> Result<(), UiError> {
    let line = if super::narrow(ui) {
        // a phone: the code above the digits (board CompactMeshPairQR)
        Flex::column().gap(Space::S16)
    } else {
        Flex::row().gap(Space::S24)
    };
    let line = ui.add(dialog, line.cross(ultar_ui::layout::CrossAlign::Center))?;
    let qr = ultar_ui::widgets::QrCode::new(k("app.settings.mesh.pair.qr"), link.as_bytes());
    // as large as on the boards (48 grid units): another device's camera reads it from afar
    if let Ok(qr) = qr.map(|q| q.edge(PAIR_QR_EDGE)) {
        ui.add(line, qr)?;
    }
    let texts = ui.add(line, Flex::column().gap(Space::S8))?;
    muted(ui, texts, k("app.settings.mesh.pair.or"))?;
    ui.add(texts, big).map(|_| ())
}

const USER_FIELDS: [(&str, bool); 3] = [
    ("app.settings.users.name", false),
    ("app.settings.account.password", true),
    ("app.settings.account.password_again", true),
];
/// Another password for a user that has one.
const NEW_PASSWORD: [(&str, bool); 2] = [
    ("app.settings.dialog.pw.new", true),
    ("app.settings.dialog.pw.again", true),
];

/// The add-user dialog: its text says the kind `users.new_kind` proposes.
fn user_add(state: &State) -> Spec {
    let text = match state.new_user_kind() {
        ultar_bus::messages::account_local::UserKind::Administrator => {
            "app.settings.users.add.text.admin"
        }
        _ => "app.settings.users.add.text",
    };
    plain(
        "app.settings.users.add",
        k(text),
        "app.settings.users.add",
        &USER_FIELDS,
        false,
    )
}

fn fixed(purpose: DialogPurpose) -> Spec {
    match purpose {
        DialogPurpose::SshKey => return ssh_key(),
        DialogPurpose::NetIpv6(_) => return ipv6(),
        DialogPurpose::NetShare => return share(),
        _ => {}
    }
    let (title, text, ok, fields, danger): (_, _, _, &[(&str, bool)], _) = match purpose {
        DialogPurpose::FirmwareUsb => (
            "app.settings.dialog.usb",
            "app.settings.dialog.usb.text",
            "app.settings.dialog.usb.ok",
            &[("app.settings.dialog.usb.path", false)],
            false,
        ),
        DialogPurpose::ChangePassword => (
            "app.settings.account.change_password",
            "app.settings.dialog.pw.text",
            "app.settings.dialog.pw.ok",
            &PW_FIELDS,
            false,
        ),
        DialogPurpose::UserPassword(_) => (
            "app.settings.users.password",
            "app.settings.users.password.text",
            "app.settings.dialog.pw.ok",
            &NEW_PASSWORD,
            false,
        ),
        DialogPurpose::DeleteAccount => (
            "app.settings.dialog.delete",
            "app.settings.dialog.delete.text",
            "app.settings.account.delete",
            &[("app.settings.account.password", true)],
            true,
        ),
        _ => (
            "app.settings.account.qr",
            "app.settings.dialog.qr.text",
            "app.settings.close",
            &[],
            false,
        ),
    };
    plain(title, k(text), ok, fields, danger)
}

/// The clickables of the closed dialog are gone.
fn forget_dialog_acts(view: &mut View) {
    view.page.retain(|_, a| {
        !matches!(
            a,
            Act::DialogOk
                | Act::DialogCancel
                | Act::DialogAlt
                | Act::DialogField(_)
                | Act::FlowTrigger
                | Act::FlowFolder
                | Act::FlowCancel
                | Act::FlowNext
                | Act::Net(NetAct::AppPick(_) | NetAct::SignInMethod)
                | Act::Net(NetAct::SignInFile(_) | NetAct::SignInRemember)
        )
    });
}

/// Builds and opens the dialog of `state.dialog` (closes any other first).
pub fn open(ui: &mut Ui, state: &State, view: &mut View) -> Result<(), UiError> {
    if let Some(old) = view.dialog.take() {
        ui.close_dialog(old)?;
        ui.remove(old)?;
    }
    forget_dialog_acts(view);
    view.dialog_fields.clear();
    let (Some(dialog), Some(parent)) = (state.dialog.as_ref(), view.content) else {
        return Ok(());
    };
    match dialog.purpose {
        DialogPurpose::WifiJoin => return super::wifi_join::open(ui, state, view, parent),
        DialogPurpose::WifiHidden => return super::wifi_hidden::open(ui, state, view, parent),
        DialogPurpose::NetIpv4(n) => return super::net_ipv4::open(ui, state, view, parent, n),
        DialogPurpose::FlowTrigger => return super::flows::trigger_dialog(ui, state, view, parent),
        DialogPurpose::SignIn => return super::net_sign_in::open(ui, state, view, parent),
        DialogPurpose::AppNetworks(n) => return super::net_apps::open(ui, state, view, parent, n),
        _ => {}
    }
    let s = spec(state, dialog.purpose);
    let mut widget = Dialog::new(k(s.title)).flex(Flex::column().gap(Space::S16));
    if s.danger {
        widget = widget.alert();
    }
    let id = ui.add(parent, widget)?;
    view.dialog = Some(id);
    muted(ui, id, s.message.clone())?;
    large_block(ui, view, id, state, dialog.purpose)?;
    for (i, (key, secret)) in s.fields.iter().enumerate() {
        let field = match (&s.prefill, i) {
            _ if *secret => TextField::password(k(key)),
            // a name the person reads (Arabic or Latin) keeps its own direction
            (Some(text), 0) => TextField::new(k(key)).text(text),
            _ => {
                let text = s.texts.get(i).map_or("", String::as_str);
                TextField::new(k(key))
                    .direction(TextDirection::Ltr)
                    .text(text)
            }
        };
        let f = ui.add(id, field.labelled().max_len(s.max))?;
        view.page.add(f, Act::DialogField(i));
        view.dialog_fields.push(f);
    }
    if let Some(error) = &dialog.error {
        let label = crate::i18n::label(error, ui.translator());
        ui.add(id, InfoBar::new(Tone::Danger, label))?;
    }
    let one_button = matches!(
        dialog.purpose,
        DialogPurpose::Qr | DialogPurpose::MeshPairShow
    );
    buttons(ui, view, id, one_button, &s)?;
    ui.open_dialog(id)
}

/// Cancel (not for the QR code, which only closes) and the confirming button.
fn buttons(
    ui: &mut Ui,
    view: &mut View,
    id: NodeId,
    close_only: bool,
    s: &Spec,
) -> Result<(), UiError> {
    // three words side by side need a second line on a phone
    let end = Flex::row()
        .gap(Space::S8)
        .main(ultar_ui::layout::MainAlign::End)
        .wrap();
    let buttons = ui.add(id, end)?;
    let mut cancel = None;
    if !close_only {
        let c = ui.add(buttons, Button::new(k("app.settings.cancel")))?;
        view.page.add(c, Act::DialogCancel);
        cancel = Some(c);
    }
    let variant = if s.danger {
        ButtonVariant::Danger
    } else {
        ButtonVariant::Primary
    };
    if let Some(alt) = s.alt {
        let a = ui.add(buttons, Button::new(k(alt)))?;
        view.page.add(a, Act::DialogAlt);
    }
    let ok = ui.add(buttons, Button::new(k(s.ok)).variant(variant))?;
    view.page.add(ok, Act::DialogOk);
    ui.set_default_action(id, Some(ok))?;
    ui.set_cancel_action(id, cancel.or(Some(ok)))
}
