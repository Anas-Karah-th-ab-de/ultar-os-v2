//! The other questions as phone sheets: permission, administrator password, Bluetooth
//! pairing and "keep these display settings?" – the same texts and answers as the desktop's
//! dialogs, under `mobile.dialog.*`.

use super::handoff::asker;
use super::sheet::{heading, Sheet};
use super::{DialogClick, Dialogs};
use ultar_bus::messages::agent_memory::{AskForget, MAX_ENTRY};
use ultar_bus::messages::bluetooth::{PairConfirm, PairQuestion};
use ultar_bus::messages::docsign::{AskDocSign, MAX_DOCUMENT_NAME};
use ultar_bus::messages::print::AskPrint;
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::sysdialog::{AskConsent, AskPermission, Authenticate};
use ultar_bus::{Text as BusText, TextArg};
use ultar_dialog_core::shown::{asked, shown};
use ultar_dialog_core::KEEP_SECONDS;
use ultar_i18n::Translator;
use ultar_ui::icon::IconId;
use ultar_ui::layout::Sizing;
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{ColorRole, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{ButtonVariant, Label, Progress, Text, TextField};

/// Longest Bluetooth device name shown (characters; data from the air).
const MAX_DEVICE: usize = 64;

/// A text of another service (key and arguments) as a label of this catalog.
pub fn label_of(text: &BusText, tr: &Translator) -> Label {
    let values: Vec<(String, String)> = text
        .args
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let v = match a {
                TextArg::Verbatim(s) => s.clone(),
                TextArg::Number(n) => n.to_string(),
                TextArg::Key(k) => tr.t(k).into_owned(),
            };
            (format!("arg{i}"), v)
        })
        .collect();
    let args: Vec<(&str, &str)> = values
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    Label::key_with(text.key.clone(), &args)
}

/// The same as words.
fn said(text: &BusText, tr: &Translator) -> String {
    label_of(text, tr).resolve(tr).into_owned()
}

/// What the app wants and why: always allow, allow once, deny.
pub fn permission(b: &mut Sheet<'_>, _body: NodeId, p: &AskPermission) -> Result<(), UiError> {
    let tr = b.ui.translator().clone();
    let word = format!("mobile.dialog.permission.{}", p.permission.word());
    let what = tr.t(&word).into_owned();
    let app = asker(&p.app_name, &tr);
    let title = Label::key_with(
        "mobile.dialog.permission.title",
        &[("app", &app), ("what", &what)],
    );
    let reason = p
        .reason
        .as_ref()
        .map_or(Label::key("mobile.dialog.permission.text"), |r| {
            label_of(r, &tr)
        });
    b.texts(title, reason)?;
    if ultar_bus::messages::sysdialog::two_choices(p) {
        // board CompactCameraMic: "Allow" (kept; taken back in Settings › Apps) and "Don't
        // allow: video without sound" – no "this time"
        let allow = "mobile.dialog.allow";
        let mic = Some(IconId::Mic);
        b.button(allow, ButtonVariant::Primary, mic, DialogClick::AllowAlways)?;
        b.yes_no(None, "mobile.dialog.deny_video_silent")?;
        return Ok(());
    }
    let always = "mobile.dialog.allow_always";
    b.button(
        always,
        ButtonVariant::Primary,
        None,
        DialogClick::AllowAlways,
    )?;
    let once = "mobile.dialog.allow_once";
    b.button(once, ButtonVariant::Plain, None, DialogClick::AllowOnce)?;
    b.yes_no(None, "mobile.dialog.deny")?;
    Ok(())
}

/// `sysdialog.bt_pair`: consent, the number to compare, or the number to type on the device.
pub fn bt_pair(b: &mut Sheet<'_>, body: NodeId, p: &PairConfirm) -> Result<(), UiError> {
    let name = p.device_name.chars().take(MAX_DEVICE).collect::<String>();
    let who = [("name", name.as_str())];
    if p.question == PairQuestion::Type {
        return bt_type(b, body, &who);
    }
    let (title, number, yes, no) = match p.question {
        // (Type was answered above)
        PairQuestion::Consent | PairQuestion::Type => (
            Label::key_with("mobile.dialog.bt.consent", &who),
            None,
            Some("mobile.dialog.bt.pair"),
            "mobile.dialog.cancel",
        ),
        PairQuestion::Compare(n) => (
            Label::key_with("mobile.dialog.bt.compare", &who),
            Some(format!("{n:06}")),
            Some("mobile.dialog.bt.yes"),
            "mobile.dialog.bt.no",
        ),
        PairQuestion::Show(n) => {
            let number = format!("{n:06}");
            let args = [("name", name.as_str()), ("number", number.as_str())];
            let title = Label::key_with("mobile.dialog.bt.show", &args);
            (title, Some(number), None, "mobile.dialog.cancel")
        }
    };
    match number {
        None => b.texts(title, Label::key("mobile.dialog.bt.consent.text"))?,
        Some(number) => {
            b.add(body, Text::new(title).spec(heading()), Sizing::AUTO)?;
            // The number large, in digits only (no letters to misread).
            let big = TextSpec::new(TypeSize::S28).weight(Weight::Bold);
            b.add(
                body,
                Text::new(Label::data(&number)).spec(big),
                Sizing::AUTO,
            )?;
        }
    }
    b.yes_no(yes.map(|k| (k, DialogClick::Accept)), no)?;
    Ok(())
}

/// `sysdialog.memory_forget` (board CompactHelperMemory): forget one note or task of the
/// helper (its words as plain text), or all of them? "Cancel" has the focus.
pub fn forget(b: &mut Sheet<'_>, a: &AskForget) -> Result<(), UiError> {
    let (title, text) = match &a.entry {
        Some(words) => {
            let words: String = words.chars().take(MAX_ENTRY).collect();
            let text = Label::key_with(
                "mobile.dialog.forget.one.text",
                &[("entry", words.as_str())],
            );
            (Label::key("mobile.dialog.forget.one"), text)
        }
        None => (
            Label::key("mobile.dialog.forget.all"),
            Label::key("mobile.dialog.forget.all.text"),
        ),
    };
    b.texts(title, text)?;
    b.yes_no(
        Some(("mobile.dialog.forget.yes", DialogClick::Accept)),
        "mobile.dialog.cancel",
    )?;
    Ok(())
}

/// The number a device with a display shows, typed here: six digits in a field ("Pair" or
/// Enter answers, a wrong entry leaves the question), "Cancel" says no.
fn bt_type(b: &mut Sheet<'_>, body: NodeId, who: &[(&str, &str)]) -> Result<(), UiError> {
    let title = Label::key_with("mobile.dialog.bt.type", who);
    b.add(body, Text::new(title).spec(heading()), Sizing::AUTO)?;
    let field = TextField::new(Label::key("mobile.dialog.bt.type.field")).max_len(6);
    let field = b.add(body, field, Sizing::AUTO)?;
    b.built.password = Some(field);
    let pair = "mobile.dialog.bt.pair";
    b.button(
        pair,
        ButtonVariant::Primary,
        None,
        DialogClick::Authenticate,
    )?;
    b.yes_no(None, "mobile.dialog.cancel")?;
    b.built.focus = Some(field);
    Ok(())
}

/// `sysdialog.doc_sign` (OFFEN-PLAN 11.3): may the app sign the document with the person's
/// signature? Names are data, shown as plain text; "Cancel" has the focus.
pub fn doc_sign(b: &mut Sheet<'_>, a: &AskDocSign) -> Result<(), UiError> {
    let app = asker(&a.app_name, b.ui.translator());
    let document: String = a.document.chars().take(MAX_DOCUMENT_NAME).collect();
    let signer: String = a.signer.chars().take(64).collect();
    let args = [("app", app.as_str()), ("document", document.as_str())];
    let title = Label::key_with("mobile.dialog.docsign.title", &args);
    let text = Label::key_with("mobile.dialog.docsign.text", &[("signer", signer.as_str())]);
    b.texts(title, text)?;
    b.yes_no(
        Some(("mobile.dialog.docsign.sign", DialogClick::Accept)),
        "mobile.dialog.cancel",
    )?;
    Ok(())
}

/// `sysdialog.print` (OFFEN-PLAN 11.20): may the app add the printer at this address, or
/// print the document there? Names are data, shown as plain text; "Cancel" has the focus.
pub fn print(b: &mut Sheet<'_>, a: &AskPrint) -> Result<(), UiError> {
    let app = asker(&a.app_name, b.ui.translator());
    let address: String = a.address.chars().take(64).collect();
    let printer: String = a.printer.chars().take(64).collect();
    let (title, text, yes) = match &a.document {
        None => {
            let args = [("app", app.as_str()), ("address", address.as_str())];
            (
                Label::key_with("mobile.dialog.print.add_title", &args),
                Label::key("mobile.dialog.print.add_text"),
                "mobile.dialog.print.add",
            )
        }
        Some(document) => {
            let document: String = document.chars().take(MAX_DOCUMENT_NAME).collect();
            let (pages, copies) = (a.pages.to_string(), a.copies.to_string());
            let args = [("app", app.as_str()), ("document", document.as_str())];
            let details = [
                ("printer", printer.as_str()),
                ("address", address.as_str()),
                ("pages", pages.as_str()),
                ("copies", copies.as_str()),
            ];
            (
                Label::key_with("mobile.dialog.print.title", &args),
                Label::key_with("mobile.dialog.print.text", &details),
                "mobile.dialog.print.print",
            )
        }
    };
    b.texts(title, text)?;
    b.yes_no(Some((yes, DialogClick::Accept)), "mobile.dialog.cancel")?;
    Ok(())
}

/// The error under the password field.
fn auth_error(d: &Dialogs, now_ms: u64) -> Option<Label> {
    let waiting = d.wrong_until.map_or(0, |t| t.saturating_sub(now_ms));
    match (d.admin.is_none(), d.wrong_until) {
        (true, _) => Some(Label::key("mobile.dialog.auth.no_admin")),
        (false, Some(_)) if waiting > 0 => Some(Label::key_with(
            "mobile.dialog.auth.wait",
            &[("seconds", &waiting.div_ceil(1000).to_string())],
        )),
        (false, Some(_)) => Some(Label::key("mobile.dialog.auth.wrong")),
        _ => None,
    }
}

/// `sysdialog.consent`: may the helper do this one thing? No password; "Deny" has the focus.
pub fn consent(b: &mut Sheet<'_>, a: &AskConsent) -> Result<(), UiError> {
    let tr = b.ui.translator().clone();
    let say = |text: &BusText| said(text, &tr);
    let action = say(&shown(&a.subject, &say));
    let app = asker(&a.app_name, &tr);
    let args = [("app", app.as_str()), ("action", action.as_str())];
    let text = Label::key_with("mobile.dialog.auth.text", &args);
    b.texts(Label::key("mobile.dialog.consent.title"), text)?;
    if let Some(why) = &a.why {
        let body = b.body;
        let why = Text::new(label_of(why, &tr)).spec(super::sheet::SMALL);
        b.add(body, why.color(ColorRole::TextMuted), Sizing::AUTO)?;
    }
    let allow = Some(("mobile.dialog.allow", DialogClick::Accept));
    b.yes_no(allow, "mobile.dialog.deny")?;
    Ok(())
}

/// An administrator's password for an action of an app.
pub fn auth(
    b: &mut Sheet<'_>,
    body: NodeId,
    d: &Dialogs,
    a: &Authenticate,
    now_ms: u64,
) -> Result<(), UiError> {
    let tr = b.ui.translator().clone();
    let say = |text: &BusText| said(text, &tr);
    let action = say(&asked(a, &say));
    let app = asker(&a.app_name, &tr);
    let args = [("app", app.as_str()), ("action", action.as_str())];
    let text = Label::key_with("mobile.dialog.auth.text", &args);
    b.texts(Label::key("mobile.dialog.auth.title"), text)?;
    let name = d
        .admin
        .as_ref()
        .map_or(String::new(), |u| u.display_name.clone());
    let label = Label::key_with("mobile.dialog.auth.password", &[("user", &name)]);
    let field = TextField::password(label).max_len(ultar_bus::messages::auth::MAX_SECRET);
    let field = b.add(body, field, Sizing::AUTO)?;
    b.built.password = Some(field);
    b.ui.set_error(field, auth_error(d, now_ms))?;
    let waiting = d.wrong_until.is_some_and(|t| t > now_ms);
    let blocked = d.checking || waiting || d.admin.is_none();
    b.ui.set_disabled(field, blocked)?;
    let confirm = "mobile.dialog.auth.confirm";
    let ok = b.button(
        confirm,
        ButtonVariant::Primary,
        None,
        DialogClick::Authenticate,
    )?;
    b.ui.set_disabled(ok, blocked)?;
    b.ui.set_loading(ok, d.checking)?;
    let cancel = b.yes_no(None, "mobile.dialog.cancel")?;
    b.built.focus = Some(if blocked { cancel } else { field });
    Ok(())
}

/// "Keep these display settings?" with the countdown: keep, revert, more time.
pub fn keep(
    b: &mut Sheet<'_>,
    body: NodeId,
    value: &SettingValue,
    remaining_ms: u64,
) -> Result<(), UiError> {
    let tr = b.ui.translator().clone();
    let mode = match value {
        SettingValue::Text(t) => format!("mobile.dialog.keep.mode.{t}"),
        _ => "mobile.dialog.keep.mode.other".to_owned(),
    };
    let mode = tr.t(&mode).into_owned();
    let text = Label::key_with("mobile.dialog.keep.text", &[("mode", &mode)]);
    b.texts(Label::key("mobile.dialog.keep.title"), text)?;
    let seconds = remaining_ms.div_ceil(1000).min(u64::from(KEEP_SECONDS) * 4);
    let timer = Label::key_with(
        "mobile.dialog.keep.timer",
        &[("seconds", &seconds.to_string())],
    );
    let spec = TextSpec::new(TypeSize::S15).weight(Weight::Semibold);
    b.add(body, Text::new(timer).spec(spec), Sizing::AUTO)?;
    let share = (remaining_ms as f32 / (KEEP_SECONDS as f32 * 1000.0)).clamp(0.0, 1.0);
    let progress = Progress::new(Label::key("mobile.dialog.keep.left")).value(share);
    b.add(body, progress, Sizing::AUTO)?;
    let keep = "mobile.dialog.keep.keep";
    b.button(
        keep,
        ButtonVariant::Primary,
        Some(IconId::Check),
        DialogClick::Keep,
    )?;
    b.yes_no(None, "mobile.dialog.keep.revert")?;
    let more = "mobile.dialog.keep.more";
    b.button(more, ButtonVariant::Quiet, None, DialogClick::MoreTime)?;
    Ok(())
}
