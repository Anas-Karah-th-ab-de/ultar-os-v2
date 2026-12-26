//! The other questions as phone sheets: permission, consent, Bluetooth
//! pairing and "keep these display settings?" – the same texts and answers as the desktop's
//! dialogs, under `mobile.dialog.*`.

use super::handoff::asker;
use super::sheet::{heading, Sheet};
use super::DialogClick;
use ultar_bus::messages::agent_memory::{AskForget, MAX_ENTRY};
use ultar_bus::messages::bluetooth::{PairConfirm, PairQuestion};
use ultar_bus::messages::docsign::{AskDocSign, MAX_DOCUMENT_NAME};
use ultar_bus::messages::print::{AskPrint, Connection};
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::sysdialog::{AskConsent, AskPermission};
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::{Text as BusText, TextArg};
use ultar_dialog_core::shown::{shown, Drives};
use ultar_dialog_core::KEEP_SECONDS;
use ultar_i18n::Translator;
use ultar_ui::icon::IconId;
use ultar_ui::layout::Sizing;
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{plain_name, Overflow, Weight};
use ultar_ui::tokens::{ColorRole, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{ButtonVariant, InfoBar, Label, Progress, Text, TextField, Tone};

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
pub(super) fn said(text: &BusText, tr: &Translator) -> String {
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
        let (mic, no) = if ultar_bus::messages::sysdialog::video_sound(p) {
            (Some(IconId::Mic), "mobile.dialog.deny_video_silent")
        } else {
            (None, "mobile.dialog.deny")
        };
        let allow = "mobile.dialog.allow";
        b.button(allow, ButtonVariant::Primary, mic, DialogClick::AllowAlways)?;
        b.yes_no(None, no)?;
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
    let name = plain_name(&p.device_name);
    let name: String = name.chars().take(MAX_DEVICE).collect();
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
    let document = plain_name(&a.document);
    let document: String = document.chars().take(MAX_DOCUMENT_NAME).collect();
    let signer: String = plain_name(&a.signer).chars().take(64).collect();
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

/// The words of `sysdialog.print`: title, text and the button that says yes.
fn print_words(a: &AskPrint, tr: &Translator) -> (Label, Label, &'static str) {
    let app = asker(&a.app_name, tr);
    let address: String = plain_name(&a.address).chars().take(64).collect();
    let printer: String = plain_name(&a.printer).chars().take(64).collect();
    if a.connection == Connection::NewKey {
        return (
            Label::key_with("mobile.dialog.print.key_title", &[("printer", &printer)]),
            Label::key_with("mobile.dialog.print.key_text", &[("address", &address)]),
            "mobile.dialog.print.trust",
        );
    }
    let Some(document) = &a.document else {
        let args = [("app", app.as_str()), ("address", address.as_str())];
        return (
            Label::key_with("mobile.dialog.print.add_title", &args),
            Label::key("mobile.dialog.print.add_text"),
            "mobile.dialog.print.add",
        );
    };
    let document = plain_name(document);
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

/// `sysdialog.print` (OFFEN-PLAN 11.20): may the app add the printer at this address, or
/// print the document there – named as unencrypted when the printer can do nothing else –, or
/// is a printer that shows another key still that printer? Names are data, shown as plain
/// text; "Cancel" has the focus.
pub fn print(b: &mut Sheet<'_>, a: &AskPrint) -> Result<(), UiError> {
    let (title, text, yes) = print_words(a, b.ui.translator());
    b.texts(title, text)?;
    let new_key = a.connection == Connection::NewKey;
    if a.connection == Connection::Open {
        let open = InfoBar::new(Tone::Warning, Label::key("mobile.dialog.print.open_title"))
            .message(Label::key("mobile.dialog.print.open_text"));
        let body = b.body;
        b.add(body, open, Sizing::AUTO)?;
    }
    if new_key {
        b.button(yes, ButtonVariant::Danger, None, DialogClick::Accept)?;
    }
    let yes = (!new_key).then_some((yes, DialogClick::Accept));
    b.yes_no(yes, "mobile.dialog.cancel")?;
    Ok(())
}

/// `sysdialog.consent`: may the helper do this one thing (board CompactHelperConsent)? Who asks,
/// what is done, and that a yes is for this step alone, once. No password; "Deny" has the focus.
pub fn consent(b: &mut Sheet<'_>, a: &AskConsent, told: &VolumesState) -> Result<(), UiError> {
    let tr = b.ui.translator().clone();
    let say = |text: &BusText| said(text, &tr);
    let action = say(&shown(&a.subject, Drives { told, tr: &tr }, &say));
    let app = asker(&a.app_name, &tr);
    let title = Label::key("mobile.dialog.consent.title");
    b.texts(title, Label::data(&app))?;
    let body = b.body;
    let long = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
    let action = Text::new(Label::data(&action)).spec(long);
    b.add(body, action, Sizing::AUTO)?;
    let why = a.why.as_ref().map(|why| label_of(why, &tr));
    let once = Label::key("mobile.dialog.consent.once");
    for line in why.into_iter().chain([once]) {
        let line = Text::new(line).spec(super::sheet::SMALL);
        b.add(body, line.color(ColorRole::TextMuted), Sizing::AUTO)?;
    }
    let allow = Some(("mobile.dialog.consent.allow", DialogClick::Accept));
    b.yes_no(allow, "mobile.dialog.deny")?;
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
    let count = i64::try_from(seconds).unwrap_or(i64::MAX);
    let timer = Label::key_count("mobile.dialog.keep.timer", "seconds", count);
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
