//! The question "Pack…" (board FilesPack; `crate::packing`): the archive's name, its kind with
//! what it is good for, a password where the kind has one, the size of its parts.

use super::Built;
use crate::action::Target;
use crate::fs::archive::PackFormat;
use crate::packing::{Field, Packing, PARTS};
use ultar_i18n::units::format_size;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Label, RadioGroup, RadioLayout, Scroll, Select, Text, TextField};

/// Height of the dialog's title, buttons, padding and margins (points).
const CHROME: f32 = 224.0;
/// Least height of the choices in a low window; they scroll.
const LEAST: f32 = 160.0;
/// Height of all choices, with a password and without one.
const LOCKING: f32 = 556.0;
const OPEN: f32 = 404.0;
/// How they are laid out: the scrollbar has its own room at the end.
const BODY: Flex = Flex::column().gap(Space::S12).padding(Padding {
    end: Some(Space::S12),
    ..Padding::NONE
});

/// The title: what is packed.
pub fn title(p: &Packing) -> Label {
    match p.items.as_slice() {
        [one] => {
            let name = one.name().unwrap_or_default();
            Label::key_with("files.pack.one", &[("name", name)])
        }
        all => Label::key_count("files.pack.many", "count", all.len() as i64),
    }
}

fn muted(ui: &mut Ui, parent: NodeId, key: &'static str) -> Result<(), UiError> {
    let text = Text::new(Label::key(key)).color(ColorRole::TextMuted);
    ui.add(parent, text).map(|_| ())
}

/// Adds the choices.
pub fn body(ui: &mut Ui, b: &mut Built, dialog: NodeId, p: &Packing) -> Result<(), UiError> {
    let most = if p.format.locks() { LOCKING } else { OPEN };
    let high = (ui.size().h - CHROME).clamp(LEAST, most);
    let choices = Label::key("files.pack.choices");
    let scroll = Scroll::new().flex(BODY).name(choices);
    let body = ui.add_sized(dialog, scroll, Sizing::AUTO.with_height(high))?;
    b.sheet = Some(body);
    let field = name(ui, b, body, p)?;
    b.rename = Some(field);
    kind(ui, b, body, p.format)?;
    let again = password(ui, b, body, p)?;
    parts(ui, b, body, p.part)?;
    if let Some((wrong, why)) = p.wrong {
        let at = if wrong == Field::Name { Some(field) } else { again };
        if let Some(at) = at {
            ui.set_error(at, Some(Label::key(why)))?;
            b.rename = Some(at);
        }
    }
    Ok(())
}

/// The name, with the ending the kind gives it beside the field.
fn name(ui: &mut Ui, b: &mut Built, body: NodeId, p: &Packing) -> Result<NodeId, UiError> {
    let row = Flex::row().gap(Space::S8).cross(CrossAlign::End);
    let row = ui.add(body, row)?;
    let field = TextField::new(Label::key("files.pack.name"));
    let field = field.text(&p.name).labelled();
    let field = ui.add_sized(row, field, Sizing::grow(1))?;
    let ending = Text::new(Label::data(p.format.ending())).color(ColorRole::TextMuted);
    ui.add(row, ending)?;
    Ok(b.mark(field, Target::Pack(Field::Name)))
}

/// The kinds of archives with what each is good for.
fn kind(ui: &mut Ui, b: &mut Built, body: NodeId, chosen: PackFormat) -> Result<(), UiError> {
    let what = |format| match format {
        PackFormat::Zip => ("files.pack.zip", "files.pack.zip.what"),
        PackFormat::SevenZ => ("files.pack.seven", "files.pack.seven.what"),
        PackFormat::TarZst => ("files.pack.tar", "files.pack.tar.what"),
    };
    let titles = PackFormat::ALL.iter().map(|f| Label::key(what(*f).0));
    let mut group = RadioGroup::new(Label::key("files.pack.kind"), titles.collect());
    for (i, format) in PackFormat::ALL.iter().enumerate() {
        group = group.detail(i, Label::key(what(*format).1));
        if *format == chosen {
            group = group.selected(i);
        }
    }
    let group = ui.add(body, group.layout(RadioLayout::Cards))?;
    b.mark(group, Target::Pack(Field::Format));
    Ok(())
}

/// The password, typed twice; a kind that has none says so. The second field.
fn password(
    ui: &mut Ui,
    b: &mut Built,
    body: NodeId,
    p: &Packing,
) -> Result<Option<NodeId>, UiError> {
    let hint = match p.format {
        PackFormat::Zip => "files.pack.lock.zip",
        PackFormat::SevenZ => "files.pack.lock.seven",
        PackFormat::TarZst => {
            return muted(ui, body, "files.pack.lock.none").map(|()| None);
        }
    };
    let mut again = None;
    for (field, key, text) in [
        (Field::Password, "files.pack.password", &p.password),
        (Field::Repeat, "files.pack.repeat", &p.repeat),
    ] {
        let input = TextField::password(Label::key(key)).text(text).labelled();
        let input = ui.add(body, input)?;
        again = Some(b.mark(input, Target::Pack(field)));
    }
    muted(ui, body, hint)?;
    Ok(again)
}

/// One file, or parts of a size.
fn parts(ui: &mut Ui, b: &mut Built, body: NodeId, chosen: usize) -> Result<(), UiError> {
    muted(ui, body, "files.pack.parts")?;
    let last = PARTS.len() - 1;
    let options = PARTS.iter().enumerate().map(|(i, part)| match part {
        None => Label::key("files.pack.whole"),
        Some(_) if i == last => Label::key("files.pack.fat"),
        Some(bytes) => Label::data(&format_size(*bytes, ui.translator())),
    });
    let select = Select::new(Label::key("files.pack.parts"), options.collect());
    let select = ui.add(body, select.selected(chosen))?;
    b.mark(select, Target::Pack(Field::Part));
    if chosen > 0 {
        muted(ui, body, "files.pack.parts.what")?;
    }
    Ok(())
}
