//! The dialog brick of the boards (`gen.py` `dialog`: width `g(120)`, padding 24, gap 16,
//! title 16/600, text muted, actions at the end) inside the compositor's trusted frame:
//! permission, administrator password, "keep these display settings?" with its 15 s.

use super::{Dialogs, Question, KEEP_SECONDS};
use crate::view::calendar::label_of;
use crate::view::{new_ui, Look, Target, View};
use ultar_bus::messages::agent_memory::{AskForget, MAX_ENTRY};
use ultar_bus::messages::bluetooth::{PairConfirm, PairQuestion};
use ultar_bus::messages::docsign::{AskDocSign, MAX_DOCUMENT_NAME};
use ultar_bus::messages::print::{AskPrint, Connection};
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::sysdialog::AskPermission;
use ultar_i18n::Translator;
use ultar_ui::geom::Size;
use ultar_ui::layout::{Flex, MainAlign, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, InfoBar, Label, Progress, Text, TextField, Tone};

/// Width of a system dialog (`g(120)`).
pub const WIDTH: f32 = 120.0 * Space::S4.points();

/// The name of who asks as a person reads it: callers hand over a bus identity
/// (`system.power`, `app.settings`), the helper's `helper` or an app id – those are named
/// from the catalog in the person's language and never shown raw (plan B6); anything else
/// is the app's own name (an Android app's label) and stays as it is.
pub fn asker_name(raw: &str, tr: &Translator) -> String {
    if raw == "helper" {
        return tr.t("desk.helper.title").into_owned();
    }
    let system = raw.starts_with("system.");
    let id = match raw.split_once('.') {
        Some(("system" | "app", rest)) => format!("org.ultar.{rest}"),
        _ if is_app_id(raw) => raw.to_owned(),
        _ => return raw.to_owned(),
    };
    let (_, label) = crate::model::apps::named(&[], &id);
    let name = label.resolve(tr).into_owned();
    if system && name == tr.t(crate::model::apps::UNKNOWN_APP_KEY) {
        return tr.t("dialog.system").into_owned();
    }
    name
}

/// Whether `raw` has the shape of an app id (`org.ultar.camera`): lowercase parts with dots.
fn is_app_id(raw: &str) -> bool {
    raw.split('.').count() >= 3
        && raw
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}

/// Title of the trusted frame: the app that asks, or the system for "keep?".
pub fn frame_title(d: &Dialogs, tr: &Translator) -> String {
    match d.current().map(|e| &e.question) {
        Some(Question::Permission(p)) => asker_name(&p.app_name, tr),
        Some(Question::Authenticate(a)) => asker_name(&a.app_name, tr),
        Some(Question::DocSign(a)) => asker_name(&a.app_name, tr),
        Some(Question::Print(a)) => asker_name(&a.app_name, tr),
        Some(
            Question::Keep { .. }
            | Question::BtPair(_)
            | Question::Handoff(_)
            | Question::Forget(_)
            | Question::DrivePassword(_),
        )
        | None => tr.t("dialog.system").into_owned(),
    }
}

pub(super) fn texts(view: &mut View, title: Label, text: Label) -> Result<(), UiError> {
    let root = view.ui.root();
    // a long app name or language breaks the question into lines, it is never cut (S29)
    let heading = TextSpec::new(TypeSize::S17)
        .weight(Weight::Semibold)
        .overflow(Overflow::Wrap);
    view.ui.add(root, Text::new(title).spec(heading))?;
    let body = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
    view.ui
        .add(root, Text::new(text).spec(body).color(ColorRole::TextMuted))?;
    Ok(())
}

pub(super) fn button(
    view: &mut View,
    row: NodeId,
    key: &str,
    variant: ButtonVariant,
    target: Target,
) -> Result<NodeId, UiError> {
    let id = view
        .ui
        .add(row, Button::new(Label::key(key)).variant(variant))?;
    Ok(view.mark(id, target))
}

/// The permission question: what the app wants and why, deny / allow once / allow always.
fn permission(
    view: &mut View,
    root: NodeId,
    p: &AskPermission,
    tr: &Translator,
) -> Result<NodeId, UiError> {
    let what = tr
        .t(&format!("dialog.permission.{}", p.permission.word()))
        .into_owned();
    let app = asker_name(&p.app_name, tr);
    let title = Label::key_with("dialog.permission.title", &[("app", &app), ("what", &what)]);
    let reason = p
        .reason
        .as_ref()
        .map_or(Label::key("dialog.permission.text"), |r| label_of(r, tr));
    texts(view, title, reason)?;
    let row = view
        .ui
        .add(root, Flex::row().gap(Space::S8).main(MainAlign::End))?;
    if ultar_bus::messages::sysdialog::two_choices(p) {
        // board CameraMic: "Don't allow: video without sound" and "Allow" (kept; taken back
        // in Settings › Apps) – no "this time"
        let deny = button(
            view,
            row,
            "dialog.deny_video_silent",
            ButtonVariant::Plain,
            Target::Deny,
        )?;
        button(
            view,
            row,
            "dialog.allow",
            ButtonVariant::Primary,
            Target::AllowAlways,
        )?;
        return Ok(deny);
    }
    let deny = button(view, row, "dialog.deny", ButtonVariant::Plain, Target::Deny)?;
    button(
        view,
        row,
        "dialog.allow_once",
        ButtonVariant::Plain,
        Target::AllowOnce,
    )?;
    button(
        view,
        row,
        "dialog.allow_always",
        ButtonVariant::Primary,
        Target::AllowAlways,
    )?;
    Ok(deny)
}

/// `sysdialog.bt_pair` (docs/integration/system-services.md §3): consent, the number to
/// compare (six digits), or the number to type on the device; the device's name is data from
/// the air, shown as plain text.
fn bt_pair(view: &mut View, root: NodeId, p: &PairConfirm) -> Result<NodeId, UiError> {
    let name = p.device_name.chars().take(64).collect::<String>();
    if p.question == PairQuestion::Type {
        return bt_type(view, root, &name);
    }
    let args = |n: u32| [("name", name.clone()), ("number", format!("{n:06}"))];
    let (title, text, yes, no) = match p.question {
        PairQuestion::Consent | PairQuestion::Type => (
            Label::key_with("dialog.bt.consent", &[("name", &name)]),
            Label::key("dialog.bt.consent.text"),
            Some("dialog.bt.pair"),
            "dialog.cancel",
        ),
        PairQuestion::Compare(n) => {
            let a = args(n);
            (
                Label::key_with("dialog.bt.compare", &[("name", &a[0].1)]),
                Label::data(&a[1].1),
                Some("dialog.bt.yes"),
                "dialog.bt.no",
            )
        }
        PairQuestion::Show(n) => {
            let a = args(n);
            (
                Label::key_with("dialog.bt.show", &[("name", &a[0].1), ("number", &a[1].1)]),
                Label::data(&a[1].1),
                None,
                "dialog.cancel",
            )
        }
    };
    let root_title = TextSpec::new(TypeSize::S17).weight(Weight::Semibold);
    view.ui.add(root, Text::new(title).spec(root_title))?;
    if matches!(p.question, PairQuestion::Consent) {
        view.ui
            .add(root, Text::new(text).color(ColorRole::TextMuted))?;
    } else {
        // The number large, in digits only (no letters to misread).
        let number = TextSpec::new(TypeSize::S20).weight(Weight::Bold);
        view.ui.add(root, Text::new(text).spec(number))?;
    }
    let row = view
        .ui
        .add(root, Flex::row().gap(Space::S8).main(MainAlign::End))?;
    let cancel = button(view, row, no, ButtonVariant::Plain, Target::Deny)?;
    match yes {
        Some(key) => button(view, row, key, ButtonVariant::Primary, Target::AllowOnce),
        None => Ok(cancel),
    }
}

/// The number a device with a display shows, typed here: a field for six digits (Enter or
/// "Pair" answers, a wrong entry leaves the question), "Cancel" says no. The field has the focus.
fn bt_type(view: &mut View, root: NodeId, name: &str) -> Result<NodeId, UiError> {
    let title = Label::key_with("dialog.bt.type", &[("name", name)]);
    let heading = TextSpec::new(TypeSize::S17)
        .weight(Weight::Semibold)
        .overflow(Overflow::Wrap);
    view.ui.add(root, Text::new(title).spec(heading))?;
    let field = TextField::new(Label::key("dialog.bt.type.field")).max_len(6);
    let field = view.ui.add(root, field)?;
    let field = view.mark(field, Target::Password);
    let row = view
        .ui
        .add(root, Flex::row().gap(Space::S8).main(MainAlign::End))?;
    button(
        view,
        row,
        "dialog.cancel",
        ButtonVariant::Plain,
        Target::Deny,
    )?;
    button(
        view,
        row,
        "dialog.bt.pair",
        ButtonVariant::Primary,
        Target::Confirm,
    )?;
    Ok(field)
}

/// `sysdialog.doc_sign` (OFFEN-PLAN 11.3): may the app sign the document with the person's
/// signature? The document's and the signer's names are data, shown as plain text; the
/// answer that nobody gives is no.
fn doc_sign(
    view: &mut View,
    root: NodeId,
    a: &AskDocSign,
    tr: &Translator,
) -> Result<NodeId, UiError> {
    let app = asker_name(&a.app_name, tr);
    let document: String = a.document.chars().take(MAX_DOCUMENT_NAME).collect();
    let signer: String = a.signer.chars().take(64).collect();
    let title = Label::key_with(
        "dialog.docsign.title",
        &[("app", &app), ("document", &document)],
    );
    let text = Label::key_with("dialog.docsign.text", &[("signer", &signer)]);
    texts(view, title, text)?;
    let row = view
        .ui
        .add(root, Flex::row().gap(Space::S8).main(MainAlign::End))?;
    // the keyboard's first place is "Cancel": Enter alone never signs
    let cancel = button(
        view,
        row,
        "dialog.cancel",
        ButtonVariant::Plain,
        Target::Deny,
    )?;
    button(
        view,
        row,
        "dialog.docsign.sign",
        ButtonVariant::Primary,
        Target::AllowOnce,
    )?;
    Ok(cancel)
}

/// `sysdialog.memory_forget` (boards HelperMemory, CompactHelperMemory): forget one note or
/// task of the helper (its words as plain text), or all of them? "Cancel" has the focus: Enter
/// alone never forgets.
fn forget(view: &mut View, root: NodeId, a: &AskForget) -> Result<NodeId, UiError> {
    let (title, text) = match &a.entry {
        Some(words) => {
            let words: String = words.chars().take(MAX_ENTRY).collect();
            let text = Label::key_with("dialog.forget.one.text", &[("entry", &words)]);
            (Label::key("dialog.forget.one"), text)
        }
        None => (
            Label::key("dialog.forget.all"),
            Label::key("dialog.forget.all.text"),
        ),
    };
    texts(view, title, text)?;
    let row = view
        .ui
        .add(root, Flex::row().gap(Space::S8).main(MainAlign::End))?;
    let cancel = button(
        view,
        row,
        "dialog.cancel",
        ButtonVariant::Plain,
        Target::Deny,
    )?;
    button(
        view,
        row,
        "dialog.forget.yes",
        ButtonVariant::Danger,
        Target::AllowOnce,
    )?;
    Ok(cancel)
}

/// The words of `sysdialog.print`: title, text and the button that says yes.
fn print_words(a: &AskPrint, tr: &Translator) -> (Label, Label, &'static str) {
    let app = asker_name(&a.app_name, tr);
    let address: String = a.address.chars().take(64).collect();
    let printer: String = a.printer.chars().take(64).collect();
    if a.connection == Connection::NewKey {
        return (
            Label::key_with("dialog.print.key_title", &[("printer", &printer)]),
            Label::key_with("dialog.print.key_text", &[("address", &address)]),
            "dialog.print.trust",
        );
    }
    let Some(document) = &a.document else {
        let args = [("app", app.as_str()), ("address", address.as_str())];
        return (
            Label::key_with("dialog.print.add_title", &args),
            Label::key("dialog.print.add_text"),
            "dialog.print.add",
        );
    };
    let document: String = document.chars().take(MAX_DOCUMENT_NAME).collect();
    let (pages, copies) = (a.pages.to_string(), a.copies.to_string());
    let args = [
        ("printer", printer.as_str()),
        ("address", address.as_str()),
        ("pages", pages.as_str()),
        ("copies", copies.as_str()),
    ];
    let title = [("app", app.as_str()), ("document", document.as_str())];
    (
        Label::key_with("dialog.print.title", &title),
        Label::key_with("dialog.print.text", &args),
        "dialog.print.print",
    )
}

/// `sysdialog.print` (OFFEN-PLAN 11.20): may the app add the printer at this address, or
/// print the document there – named as unencrypted when the printer can do nothing else –, or
/// is a printer that shows another key still that printer? Names are data, shown as plain
/// text; "Cancel" has the focus.
fn print(view: &mut View, root: NodeId, a: &AskPrint, tr: &Translator) -> Result<NodeId, UiError> {
    let (title, text, yes) = print_words(a, tr);
    texts(view, title, text)?;
    if a.connection == Connection::Open {
        let open = InfoBar::new(Tone::Warning, Label::key("dialog.print.open_title"))
            .message(Label::key("dialog.print.open_text"));
        view.ui.add(root, open)?;
    }
    let row = view
        .ui
        .add(root, Flex::row().gap(Space::S8).main(MainAlign::End))?;
    let cancel = button(
        view,
        row,
        "dialog.cancel",
        ButtonVariant::Plain,
        Target::Deny,
    )?;
    let variant = match a.connection {
        Connection::NewKey => ButtonVariant::Danger,
        _ => ButtonVariant::Primary,
    };
    button(view, row, yes, variant, Target::AllowOnce)?;
    Ok(cancel)
}

/// The tree of the current question (`None` when nothing is asked); `now_ms` for the
/// countdown and the wait after a wrong password.
pub fn build(
    d: &Dialogs,
    now_ms: u64,
    look: Look,
    tr: &Translator,
) -> Result<Option<View>, UiError> {
    let Some(entry) = d.current() else {
        return Ok(None);
    };
    let mut ui = new_ui(look, Size::new(WIDTH, 600.0), tr)?;
    ui.set_background(ColorRole::Raised);
    ui.set_root_flex(
        Flex::column()
            .padding(Padding::all(Space::S24))
            .gap(Space::S16),
    );
    let mut view = View::new(ui);
    let root = view.ui.root();
    let focus = match &entry.question {
        Question::Permission(p) => permission(&mut view, root, p, tr)?,
        Question::BtPair(p) => bt_pair(&mut view, root, p)?,
        Question::DocSign(a) => doc_sign(&mut view, root, a, tr)?,
        Question::Print(a) => print(&mut view, root, a, tr)?,
        Question::Forget(a) => forget(&mut view, root, a)?,
        Question::Handoff(p) => super::handoff::handoff(&mut view, root, p, tr)?,
        Question::Authenticate(a) => auth(&mut view, d, a, now_ms, tr)?,
        Question::DrivePassword(a) => super::drive::ask(&mut view, d, a, tr)?,
        Question::Keep { value, .. } => keep(
            &mut view,
            value,
            entry.deadline_ms.saturating_sub(now_ms),
            tr,
        )?,
    };
    view.ui.focus(focus)?;
    let height = view.ui.content_size().h;
    view.ui.set_size(Size::new(WIDTH, height))?;
    Ok(Some(view))
}

fn auth(
    view: &mut View,
    d: &Dialogs,
    a: &ultar_bus::messages::sysdialog::Authenticate,
    now_ms: u64,
    tr: &Translator,
) -> Result<NodeId, UiError> {
    let root = view.ui.root();
    let action = label_of(&a.shown(), tr).resolve(tr).into_owned();
    let app = asker_name(&a.app_name, tr);
    let text = Label::key_with("dialog.auth.text", &[("app", &app), ("action", &action)]);
    texts(view, Label::key("dialog.auth.title"), text)?;
    let name = d
        .admin
        .as_ref()
        .map_or(String::new(), |u| u.display_name.clone());
    let field = TextField::password(Label::key_with("dialog.auth.password", &[("user", &name)]))
        .max_len(ultar_bus::messages::auth::MAX_SECRET)
        .labelled();
    let field = view.ui.add(root, field)?;
    view.mark(field, Target::Password);
    let waiting = d.wrong_until.map_or(0, |t| t.saturating_sub(now_ms));
    let error = match (d.admin.is_none(), d.wrong_until) {
        (true, _) => Some(Label::key("dialog.auth.no_admin")),
        (false, Some(_)) if waiting > 0 => Some(Label::key_with(
            "lock.error.wait",
            &[("seconds", &waiting.div_ceil(1000).to_string())],
        )),
        (false, Some(_)) => Some(Label::key("lock.error.wrong")),
        _ => None,
    };
    view.ui.set_error(field, error)?;
    let blocked = d.checking || waiting > 0 || d.admin.is_none();
    view.ui.set_disabled(field, blocked)?;
    let row = view
        .ui
        .add(root, Flex::row().gap(Space::S8).main(MainAlign::End))?;
    let cancel = button(
        view,
        row,
        "dialog.cancel",
        ButtonVariant::Plain,
        Target::Deny,
    )?;
    let ok = button(
        view,
        row,
        "dialog.auth.confirm",
        ButtonVariant::Primary,
        Target::Confirm,
    )?;
    view.ui.set_disabled(ok, blocked)?;
    view.ui.set_loading(ok, d.checking)?;
    Ok(if blocked { cancel } else { field })
}

fn keep(
    view: &mut View,
    value: &SettingValue,
    remaining_ms: u64,
    tr: &Translator,
) -> Result<NodeId, UiError> {
    let root = view.ui.root();
    let mode = match value {
        SettingValue::Text(t) => format!("dialog.keep.mode.{t}"),
        _ => "dialog.keep.mode.other".to_owned(),
    };
    let mode = tr.t(&mode).into_owned();
    let text = Label::key_with("dialog.keep.text", &[("mode", &mode)]);
    texts(view, Label::key("dialog.keep.title"), text)?;
    let seconds = remaining_ms.div_ceil(1000).min(u64::from(KEEP_SECONDS) * 4);
    let timer = Text::new(Label::key_with(
        "dialog.keep.timer",
        &[("seconds", &seconds.to_string())],
    ))
    .spec(TextSpec::new(TypeSize::S15).weight(Weight::Semibold));
    view.ui.add(root, timer)?;
    let share = (remaining_ms as f32 / (KEEP_SECONDS as f32 * 1000.0)).clamp(0.0, 1.0);
    view.ui.add_sized(
        root,
        Progress::new(Label::key("dialog.keep.left")).value(share),
        Sizing::AUTO,
    )?;
    let row = view
        .ui
        .add(root, Flex::row().gap(Space::S8).main(MainAlign::End))?;
    button(
        view,
        row,
        "dialog.keep.more",
        ButtonVariant::Quiet,
        Target::MoreTime,
    )?;
    let revert = button(
        view,
        row,
        "dialog.keep.revert",
        ButtonVariant::Plain,
        Target::Deny,
    )?;
    button(
        view,
        row,
        "dialog.keep.keep",
        ButtonVariant::Primary,
        Target::Confirm,
    )?;
    Ok(revert)
}

#[cfg(test)]
mod asker_tests {
    use super::asker_name;

    #[test]
    fn a_caller_is_named_never_shown_raw() {
        let tr = crate::i18n::translator(ultar_i18n::Lang::Ar).unwrap();
        let callers = [
            "helper",
            "system.power",
            "system.accountd",
            "app.settings",
            "org.ultar.camera",
        ];
        for raw in callers {
            let name = asker_name(raw, &tr);
            assert!(!name.contains('.') && name != "helper", "{raw} -> {name}");
        }
        assert_eq!(asker_name("WhatsApp", &tr), "WhatsApp");
    }
}
