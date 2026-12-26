//! The window, from `ultar-ui` widgets only: project field, the three actions, the status
//! line, the findings and the developer key.

use crate::error::AppError;
use crate::package::OUT;
use crate::state::{Phase, State, Target};
use std::collections::HashMap;
use std::path::Path;
use ultar_ui::layout::{Flex, Padding};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Card, Label, Text, TextField};

/// What each operable node means.
#[derive(Debug, Default)]
pub struct Built {
    /// Node → target.
    pub targets: HashMap<NodeId, Target>,
    /// The project field.
    pub project: Option<NodeId>,
    /// What the person operates: it has the keyboard again after the window was built anew,
    /// also when its button was disabled in between.
    pub focus: Option<Target>,
}

impl Built {
    /// The node of `target`.
    pub fn node(&self, target: Target) -> Option<NodeId> {
        let mut nodes = self.targets.iter();
        nodes.find(|(_, t)| **t == target).map(|(id, _)| *id)
    }
}

fn status_label(s: &State) -> Label {
    match &s.phase {
        Phase::Idle => Label::key("appbuilder.state.idle"),
        Phase::Busy => Label::key("appbuilder.state.busy"),
        Phase::Checked { id, version } => Label::key_with(
            "appbuilder.state.checked",
            &[("id", id), ("version", version)],
        ),
        Phase::Built(path) => {
            // where in the project it lies: the way there is the cell's (`/areas/…`)
            let name = Path::new(OUT).join(path.file_name().unwrap_or_default());
            Label::key_with(
                "appbuilder.state.built",
                &[("path", &name.display().to_string())],
            )
        }
        Phase::Installed(id) => Label::key_with("appbuilder.state.installed", &[("id", id)]),
        Phase::Failed(e @ AppError::NameTaken { name, .. }) => {
            Label::key_with(e.message_key(), &[("name", name)])
        }
        Phase::Failed(e) => Label::key(e.message_key()),
    }
}

/// Builds the window anew for `s`; the keyboard stays where the person had it in `before`.
pub fn rebuild(ui: &mut Ui, s: &State, before: &Built) -> Result<Built, UiError> {
    let held = ui.focused().and_then(|id| before.targets.get(&id).copied());
    let mut built = fill(ui, s)?;
    built.focus = held.or(before.focus);
    if let Some(node) = built.focus.and_then(|t| built.node(t)) {
        // a disabled button cannot have it: nothing has it until the next building
        let _ = ui.focus(node);
    }
    Ok(built)
}

/// Builds the whole window for `s`, the keyboard in the project field.
pub fn build(ui: &mut Ui, s: &State) -> Result<Built, UiError> {
    let mut built = fill(ui, s)?;
    if let Some(project) = built.project {
        ui.focus(project)?;
        built.focus = Some(Target::Project);
    }
    Ok(built)
}

fn fill(ui: &mut Ui, s: &State) -> Result<Built, UiError> {
    ui.clear();
    ui.set_root_flex(
        Flex::column()
            .gap(Space::S16)
            .padding(Padding::all(Space::S24)),
    );
    let root = ui.root();
    let mut b = Built::default();
    let field = TextField::new(Label::key("appbuilder.project"))
        .text(&s.project)
        .labelled();
    let field = ui.add(root, field)?;
    b.targets.insert(field, Target::Project);
    b.project = Some(field);

    let bar = ui.add(root, Card::new().flex(Flex::row().gap(Space::S8)))?;
    for (key, target, variant) in [
        ("appbuilder.check", Target::Check, ButtonVariant::Plain),
        ("appbuilder.build", Target::Build, ButtonVariant::Primary),
        ("appbuilder.install", Target::Install, ButtonVariant::Plain),
    ] {
        let id = ui.add(bar, Button::new(Label::key(key)).variant(variant))?;
        let disabled = s.busy() || (target == Target::Install && s.package.is_none());
        ui.set_disabled(id, disabled)?;
        b.targets.insert(id, target);
    }

    let tone = if matches!(s.phase, Phase::Failed(_)) {
        ColorRole::Danger
    } else {
        ColorRole::Text
    };
    let said = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
    ui.add(root, Text::new(status_label(s)).spec(said).color(tone))?;
    another_name(ui, root, s, &mut b)?;
    for issue in &s.issues {
        let label = match issue {
            crate::Issue::MissingSection(section) => {
                Label::key_with(issue.message_key(), &[("section", section)])
            }
            _ => Label::key(issue.message_key()),
        };
        ui.add(root, Text::new(label).color(ColorRole::TextMuted))?;
    }
    key_card(ui, root, s)?;
    Ok(b)
}

/// The way out of a name that is somebody else's here: the app under the name offered, or, for
/// a project that is not from the kit, where its maker changes it.
fn another_name(ui: &mut Ui, root: NodeId, s: &State, b: &mut Built) -> Result<(), UiError> {
    if let Some(offer) = s.offer() {
        let label = Label::key_with("appbuilder.rename", &[("name", offer)]);
        let row = ui.add(root, Flex::row())?;
        let button = Button::new(label).variant(ButtonVariant::Primary);
        let button = ui.add(row, button)?;
        b.targets.insert(button, Target::Rename);
    } else if matches!(s.phase, Phase::Failed(AppError::NameTaken { .. })) {
        let where_to = Label::key("appbuilder.error.name-taken.id");
        ui.add(root, Text::new(where_to).color(ColorRole::TextMuted))?;
    }
    Ok(())
}

/// The developer key card (after the first build).
fn key_card(ui: &mut Ui, root: NodeId, s: &State) -> Result<(), UiError> {
    let Some(key) = &s.key else {
        return Ok(());
    };
    {
        let card = ui.add(root, Card::padded().flex(Flex::column().gap(Space::S8)))?;
        ui.add(card, Text::new(Label::key("appbuilder.key.title")))?;
        ui.add(
            card,
            Text::new(Label::key_with("appbuilder.key.id", &[("id", &key.id)])),
        )?;
        ui.add(
            card,
            Text::new(Label::key_with(
                "appbuilder.key.public",
                &[("key", &key.public_hex)],
            ))
            .color(ColorRole::TextMuted),
        )?;
        let file = publisher_file(s);
        // an app of this device's own publisher installs here after an administrator's yes
        let what = match file.as_str() {
            "local.ed25519" => "appbuilder.key.here",
            _ => "appbuilder.key.trust",
        };
        ui.add(
            card,
            Text::new(Label::key_with(what, &[("file", &file)])).color(ColorRole::TextMuted),
        )?;
    }
    Ok(())
}

/// `<publisher>.ed25519` from the built package's id (`publisher.app-version.uap`).
fn publisher_file(s: &State) -> String {
    let publisher = s
        .package
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .and_then(|n| n.split('.').next())
        .unwrap_or("developer");
    format!("{publisher}.ed25519")
}
