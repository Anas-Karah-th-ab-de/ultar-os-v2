//! The question "take what another device offers?" (`sysdialog.handoff`, board MeshIncoming,
//! docs/archiv/ui/mesh.md §2.4): who offers, what it is, that it comes from a paired device over an
//! encrypted channel, and that nothing is stored or opened before the person accepts.
//! Names and titles are data from another device.

use super::view::{button, texts};
use super::{Share, ShareWindow};
use crate::model::apps::{base_apps, installed};
use crate::view::{Target, View};
use ultar_bus::messages::mesh::Stage;
use ultar_bus::messages::mesh_dialog::AskHandoff;
use ultar_i18n::Translator;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{Flex, MainAlign, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{plain_name, Overflow, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Badge, Button, ButtonVariant, Card, Icon, Label, RadioGroup, RadioLayout, Text, Tone,
};

const SMALL: TextSpec = TextSpec::new(TypeSize::S13);
/// A line on the card that names what is offered: a long one goes on below.
const ON_CARD: TextSpec = SMALL.overflow(Overflow::Wrap);
/// Longest title of a window shown (characters).
const MAX_TITLE: usize = 40;
/// Most windows that stand on cards beside the whole screen.
const MAX_CARDS: usize = 3;

/// A size as people read it: `1.2 MB`, digits 0-9, the unit as data.
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let (mut unit, mut divisor) = (0, 1u64);
    while bytes >= divisor.saturating_mul(1024) && unit < UNITS.len() - 1 {
        divisor = divisor.saturating_mul(1024);
        unit += 1;
    }
    if unit == 0 {
        return format!("{bytes} B");
    }
    // Rounded to one place: 1 258 291 bytes are 1.2 MB.
    let (bytes, divisor) = (u128::from(bytes), u128::from(divisor));
    let tenths = (bytes * 10 + divisor / 2) / divisor;
    format!("{}.{} {}", tenths / 10, tenths % 10, UNITS[unit])
}

/// "App · size · opens at the same place", as far as each part is known.
fn detail(p: &AskHandoff, tr: &Translator) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !p.app.is_empty() {
        // The app's name as the shell shows it everywhere else.
        let known = base_apps().into_iter().find(|a| a.id == p.app);
        let app = known.unwrap_or_else(|| installed(&p.app));
        parts.push(app.display_name(tr).chars().take(64).collect());
    }
    parts.extend(p.size.map(size_text));
    if p.stage == Stage::State {
        parts.push(tr.t("dialog.handoff.same_place").into_owned());
    }
    parts.join(" · ")
}

/// The box that names what is offered.
fn offered(view: &mut View, root: NodeId, p: &AskHandoff, tr: &Translator) -> Result<(), UiError> {
    let what = p.title.chars().take(96).collect::<String>();
    let row = Flex::row()
        .padding(Padding::all(Space::S12))
        .gap(Space::S12);
    let card = view.ui.add(root, Card::new().flex(row))?;
    let icon = Icon::new(IconId::KindText).color(ColorRole::TextMuted);
    view.ui.add(card, icon)?;
    let column = view.ui.add_sized(card, Flex::column(), Sizing::grow(1))?;
    let strong = TextSpec::new(TypeSize::S15)
        .weight(Weight::Semibold)
        .overflow(Overflow::Wrap);
    view.ui
        .add(column, Text::new(Label::name(&what)).spec(strong))?;
    let line = Text::new(Label::data(&detail(p, tr))).spec(ON_CARD);
    view.ui.add(column, line.color(ColorRole::TextMuted))?;
    if p.draft {
        let who: String = plain_name(&p.from_name).chars().take(64).collect();
        let unsaved = Label::key_with("dialog.handoff.draft", &[("name", &who)]);
        view.ui.add(column, Text::new(unsaved).spec(ON_CARD))?;
    }
    Ok(())
}

/// The name of an app as the shell shows it everywhere else.
fn app_name(id: &str, tr: &Translator) -> String {
    let name = installed(id).display_name(tr);
    name.chars().take(64).collect()
}

/// `text` cut to `most` characters, a longer one ends with "…".
fn cut(text: &str, most: usize) -> String {
    let mut line: String = text.chars().take(most).collect();
    if line.len() < text.len() {
        line.truncate(line.trim_end().len());
        line.push('…');
    }
    line
}

/// A window by its title and its app (`None`: it has no title and goes by its app).
fn names(w: &ShareWindow, tr: &Translator) -> (Option<String>, String) {
    let title = Some(w.title.trim()).filter(|t| !t.is_empty());
    (title.map(|t| cut(t, MAX_TITLE)), app_name(&w.app, tr))
}

/// What the other device may see: the whole screen, or one of the windows, by its title and
/// its app. A few stand on cards; more of them one line each, so that the buttons stay on a
/// low screen.
fn what_it_sees(
    view: &mut View,
    root: NodeId,
    share: &Share,
    tr: &Translator,
) -> Result<(), UiError> {
    let cards = share.windows.len() <= MAX_CARDS;
    let line = |w: &ShareWindow| match names(w, tr) {
        (None, app) => app,
        (Some(title), _) if cards => title,
        (Some(title), app) => format!("{} · {}", cut(&title, 26), cut(&app, 18)),
    };
    let mut options = vec![Label::key("dialog.view.screen")];
    options.extend(share.windows.iter().map(|w| Label::data(&line(w))));
    let mut group = RadioGroup::new(Label::key("dialog.view.what"), options);
    group = group.selected(share.index());
    if cards {
        group = group.layout(RadioLayout::Cards);
        group = group.detail(0, Label::key("dialog.view.screen.detail"));
        for (i, w) in share.windows.iter().enumerate() {
            group = group.detail(i + 1, Label::data(&app_name(&w.app, tr)));
        }
    }
    let id = view.ui.add(root, group)?;
    view.mark(id, Target::ShareWhat);
    Ok(())
}

/// Paired, encrypted, and the line that this is a question of the system.
fn assurances(view: &mut View, root: NodeId) -> Result<(), UiError> {
    let badges = view.ui.add(root, Flex::row().gap(Space::S8))?;
    let paired = Badge::new(Label::key("dialog.handoff.paired")).tone(Tone::Success);
    view.ui.add(badges, paired.with_icon())?;
    let encrypted = Badge::new(Label::key("dialog.handoff.encrypted")).tone(Tone::Success);
    view.ui.add(badges, encrypted.with(IconId::Secure))?;
    let line = view.ui.add(root, Flex::row().gap(Space::S8))?;
    let lock = Icon::new(IconId::Lock).small().color(ColorRole::TextMuted);
    view.ui.add(line, lock)?;
    let system = Text::new(Label::key("dialog.handoff.system")).spec(SMALL);
    view.ui.add(line, system.color(ColorRole::TextMuted))?;
    Ok(())
}

/// Builds the question below `root`; the node that gets the focus.
pub(super) fn handoff(
    view: &mut View,
    root: NodeId,
    (p, share): (&AskHandoff, &Share),
    tr: &Translator,
) -> Result<NodeId, UiError> {
    let name: String = plain_name(&p.from_name).chars().take(64).collect();
    // A device that wants to see and operate this screen has its own words (remote view).
    let seeing = p.stage == Stage::RemoteView;
    let (title, text) = if seeing {
        ("dialog.view.title", "dialog.view.text")
    } else if p.app.is_empty() {
        ("dialog.handoff.file", "dialog.handoff.file.text")
    } else {
        ("dialog.handoff.title", "dialog.handoff.text")
    };
    let who = [("name", name.as_str())];
    texts(
        view,
        Label::key_with(title, &who),
        Label::key_with(text, &who),
    )?;
    if seeing {
        what_it_sees(view, root, share, tr)?;
    } else {
        offered(view, root, p, tr)?;
    }
    assurances(view, root)?;
    let row = Flex::row().gap(Space::S8).main(MainAlign::End);
    let row = view.ui.add(root, row)?;
    let decline = if seeing {
        "dialog.view.decline"
    } else {
        "dialog.handoff.decline"
    };
    let decline = button(view, row, decline, ButtonVariant::Plain, Target::Deny)?;
    let accept = if seeing {
        "dialog.view.accept"
    } else {
        "dialog.handoff.accept"
    };
    let accept = Button::new(Label::key(accept))
        .variant(ButtonVariant::Primary)
        .icon(IconId::Check);
    let accept = view.ui.add(row, accept)?;
    view.mark(accept, Target::AllowOnce);
    // The safe answer has the focus: Enter by habit declines.
    Ok(decline)
}

#[cfg(test)]
mod tests {
    use super::size_text;
    use crate::dialog::{Answer, DialogEffect, Dialogs, Question};
    use ultar_bus::messages::mesh_dialog::{AskHandoff, HandoffDecision};
    use ultar_bus::messages::sysdialog::ANSWER_WITHIN_MS;

    #[test]
    fn sizes_read_as_people_expect() {
        assert_eq!(size_text(0), "0 B");
        assert_eq!(size_text(1023), "1023 B");
        assert_eq!(size_text(1024), "1.0 KB");
        assert_eq!(size_text(1_258_291), "1.2 MB");
        assert_eq!(size_text(300_000), "293.0 KB");
        assert_eq!(size_text(5 * 1024 * 1024 * 1024), "5.0 GB");
        assert_eq!(size_text(u64::MAX), "17179869184.0 GB");
    }

    fn offer() -> Question {
        Question::Handoff(AskHandoff {
            from_name: "KM One".into(),
            from_kind: ultar_bus::messages::mesh::DeviceKind::Phone,
            title: "notes.txt".into(),
            app: "editor".into(),
            size: Some(1_200_000),
            stage: ultar_bus::messages::mesh::Stage::State,
            draft: false,
        })
    }

    fn offer_answer(accept: bool) -> Answer {
        Answer::Handoff(HandoffDecision::plain(accept))
    }

    #[test]
    fn an_offer_of_another_device_is_declined_unless_the_person_accepts() {
        let mut d = Dialogs::default();
        d.ask(1, offer(), 0);
        assert_eq!(
            d.answer(offer_answer(true)),
            vec![DialogEffect::Reply(1, offer_answer(true))]
        );
        d.ask(2, offer(), 0);
        assert_eq!(
            d.dismiss(),
            vec![DialogEffect::Reply(2, offer_answer(false))]
        );
        d.ask(3, offer(), 0);
        assert_eq!(
            d.tick(ANSWER_WITHIN_MS),
            vec![DialogEffect::Reply(3, offer_answer(false))],
            "nobody answered: nothing is taken"
        );
    }
}
