//! The dialog of a network that asks for a sign-in, 802.1X (draft board *SettingsSignIn*, OFFEN-PLAN
//! 8.5): a company's or a university's Wi-Fi, or a cable that asks for the same. How to sign in,
//! the person's name there, the password (or this device's certificate and its key), and who
//! the server has to be: its name, or the certificate of the operator – one of them must be said.
//! What is wrong stands at its field; the typed texts stay.

use super::{k, muted, View};
use crate::action::{Act, NetAct};
use crate::state::net::{KeyFile, SignInField, SignInView};
use crate::state::State;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::SignInMethod;
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Checkbox, Dialog, InfoBar, Label, Row, Select, TextDirection, TextField,
    Tone,
};

/// The ways offered, the most common first.
pub const METHODS: [SignInMethod; 4] = [
    SignInMethod::Peap,
    SignInMethod::TtlsMschapV2,
    SignInMethod::TtlsPap,
    SignInMethod::Certificate,
];

const fn method_key(method: SignInMethod) -> &'static str {
    match method {
        SignInMethod::Peap => "app.settings.signin.method.peap",
        SignInMethod::TtlsMschapV2 => "app.settings.signin.method.ttls",
        SignInMethod::TtlsPap => "app.settings.signin.method.pap",
        SignInMethod::Certificate => "app.settings.signin.method.certificate",
    }
}

/// The fields of `method`, in their order in the dialog.
pub fn fields(method: SignInMethod) -> Vec<SignInField> {
    let mut fields = vec![SignInField::Identity];
    if method != SignInMethod::Certificate {
        fields.push(SignInField::Password);
    }
    fields.extend([SignInField::Domain, SignInField::Outer]);
    fields
}

const fn field_key(field: SignInField) -> &'static str {
    match field {
        SignInField::Identity => "app.settings.signin.identity",
        SignInField::Password => "app.settings.wifi.join.password",
        SignInField::Domain => "app.settings.signin.domain",
        SignInField::Outer => "app.settings.signin.outer",
    }
}

fn text_of(s: &SignInView, field: SignInField) -> &str {
    let text = match field {
        SignInField::Identity => Some(&s.sign_in.identity),
        SignInField::Domain => s.sign_in.domain.as_ref(),
        SignInField::Outer => s.sign_in.outer.as_ref(),
        // (hidden in its field, as it was typed; it goes with the dialog)
        SignInField::Password => return s.sign_in.password.as_ref().map_or("", Secret::expose),
    };
    text.map_or("", String::as_str)
}

/// The files of `method`.
fn files(method: SignInMethod) -> &'static [(KeyFile, &'static str, &'static str)] {
    let all: &[(KeyFile, &str, &str)] = &[
        (
            KeyFile::Authority,
            "app.settings.signin.authority",
            "app.settings.signin.authority.none",
        ),
        (
            KeyFile::Certificate,
            "app.settings.signin.certificate",
            "app.settings.signin.file.none",
        ),
        (
            KeyFile::Key,
            "app.settings.signin.key",
            "app.settings.signin.file.none",
        ),
    ];
    match method {
        SignInMethod::Certificate => all,
        _ => &all[..1],
    }
}

fn head(ui: &mut Ui, id: NodeId, s: &SignInView) -> Result<(), UiError> {
    let text = match &s.ssid {
        Some(ssid) => {
            let name = ultar_netui::wifi::shown_name(ssid);
            Label::key_with("app.settings.signin.text", &[("name", &name)])
        }
        None => k("app.settings.signin.text.cable"),
    };
    muted(ui, id, text).map(|_| ())
}

/// Builds and opens the dialog below `parent`.
pub(super) fn open(
    ui: &mut Ui,
    state: &State,
    view: &mut View,
    parent: NodeId,
) -> Result<(), UiError> {
    let s = &state.status.lines.more.sign_in;
    let title = k("app.settings.signin.title");
    let id = ui.add(
        parent,
        Dialog::new(title).flex(Flex::column().gap(Space::S16)),
    )?;
    view.dialog = Some(id);
    head(ui, id, s)?;
    let method = s.sign_in.method;
    let names = METHODS.iter().map(|m| k(method_key(*m))).collect();
    let chosen = METHODS.iter().position(|m| *m == method).unwrap_or(0);
    let select = Select::new(k("app.settings.signin.method"), names).selected(chosen);
    let select = ui.add(id, select)?;
    view.page.add(select, Act::Net(NetAct::SignInMethod));
    for (i, field) in fields(method).into_iter().enumerate() {
        let name = k(field_key(field));
        let widget = match field {
            SignInField::Password => TextField::password(name).text(text_of(s, field)),
            _ => TextField::new(name)
                .direction(TextDirection::Ltr)
                .text(text_of(s, field)),
        };
        let node = ui.add(id, widget.labelled().max_len(super::dialog::MAX_FIELD))?;
        view.page.add(node, Act::DialogField(i));
        view.dialog_fields.push(node);
        if let Some((Some(wrong), why)) = &s.wrong {
            let why = (*wrong == field).then(|| crate::i18n::label(why, ui.translator()));
            ui.set_error(node, why)?;
        }
    }
    for (n, (file, title, none)) in files(method).iter().enumerate() {
        let chosen = s.files[n].as_deref().map_or_else(|| k(none), Label::data);
        let row = ui.add(id, Row::new(k(title)).sublabel(chosen))?;
        let choose = ui.add(row, Button::new(k("app.settings.signin.choose")))?;
        let what = k(title).resolve(ui.translator()).into_owned();
        let name = Label::key_with("app.settings.signin.choose.name", &[("what", &what)]);
        ui.set_accessible_name(choose, Some(name))?;
        view.page.add(choose, Act::Net(NetAct::SignInFile(*file)));
    }
    if let Some((None, why)) = &s.wrong {
        let why = crate::i18n::label(why, ui.translator());
        ui.add(id, InfoBar::new(Tone::Danger, why))?;
    }
    if s.ssid.is_some() {
        let remember = Checkbox::new(k("app.settings.wifi.join.remember"), s.remember)
            .sublabel(k("app.settings.wifi.join.remember.sub"));
        let remember = ui.add(id, remember)?;
        view.page.add(remember, Act::Net(NetAct::SignInRemember));
    }
    buttons(ui, view, id, s)?;
    ui.open_dialog(id)
}

fn buttons(ui: &mut Ui, view: &mut View, id: NodeId, s: &SignInView) -> Result<(), UiError> {
    let row = ui.add(id, Flex::row().gap(Space::S8).main(MainAlign::End).wrap())?;
    let cancel = ui.add(row, Button::new(k("app.settings.cancel")))?;
    view.page.add(cancel, Act::DialogCancel);
    let ok = match s.ssid {
        Some(_) => "app.settings.wifi.connect",
        None => "app.settings.net.save",
    };
    let ok = ui.add(row, Button::new(k(ok)).variant(ButtonVariant::Primary))?;
    view.page.add(ok, Act::DialogOk);
    ui.set_loading(ok, s.busy)?;
    ui.set_default_action(id, Some(ok))?;
    ui.set_cancel_action(id, Some(cancel))
}
