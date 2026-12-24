//! The password of an encrypted drive as a system dialog (OFFEN-PLAN 9.9b): one field to open a
//! drive, two for a new password. Draft of wave 4 (`design/entwuerfe`, SysDriveUnlock and
//! SysDrivePassword); the owner's approval is outstanding.

use super::view::{button, texts};
use super::{Dialogs, DriveProblem};
use crate::model::drive_name::drive_name;
use crate::view::{Target, View};
use ultar_bus::messages::auth::MAX_SECRET;
use ultar_bus::messages::volumes::Mounted;
use ultar_bus::messages::volumes_crypt::{
    AskDrivePassword, DriveSecret, MAX_DRIVE_NAME, MIN_PASSWORD,
};
use ultar_i18n::Translator;
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{ButtonVariant, Label, TextField};

/// The question's tree; the first field has the focus.
pub(super) fn ask(
    view: &mut View,
    d: &Dialogs,
    a: &AskDrivePassword,
    tr: &Translator,
) -> Result<NodeId, UiError> {
    let root = view.ui.root();
    let drive = Mounted {
        label: a.drive.chars().take(MAX_DRIVE_NAME).collect(),
        kind: a.kind,
        size_bytes: a.size_bytes,
        ..Mounted::default()
    };
    let drive = drive_name(&drive, tr);
    let new = a.purpose == DriveSecret::New;
    let (title, text, field, yes) = match new {
        false => (
            "dialog.drive.open",
            "dialog.drive.open.text",
            "dialog.drive.password",
            "dialog.drive.unlock",
        ),
        true => (
            "dialog.drive.new",
            "dialog.drive.new.text",
            "dialog.drive.new_password",
            "dialog.drive.encrypt",
        ),
    };
    texts(
        view,
        Label::key_with(title, &[("drive", &drive)]),
        Label::key(text),
    )?;
    let first = secret(view, field, Target::Password)?;
    if new {
        let again = secret(view, "dialog.drive.repeat", Target::PasswordAgain)?;
        let least = MIN_PASSWORD.to_string();
        match d.drive_problem.map(|(p, _)| p) {
            Some(DriveProblem::Short) => {
                let short = Label::key_with("dialog.drive.short", &[("count", &least)]);
                view.ui.set_error(first, Some(short))?;
            }
            Some(DriveProblem::Different) => {
                let different = Label::key("dialog.drive.different");
                view.ui.set_error(again, Some(different))?;
            }
            None => {}
        }
    } else if a.purpose == DriveSecret::Again {
        view.ui
            .set_error(first, Some(Label::key("lock.error.wrong")))?;
    }
    let row = Flex::row().gap(Space::S8).main(MainAlign::End);
    let row = view.ui.add(root, row)?;
    let (plain, primary) = (ButtonVariant::Plain, ButtonVariant::Primary);
    button(view, row, "dialog.cancel", plain, Target::Deny)?;
    button(view, row, yes, primary, Target::Confirm)?;
    Ok(first)
}

fn secret(view: &mut View, label: &str, target: Target) -> Result<NodeId, UiError> {
    let root = view.ui.root();
    let field = TextField::password(Label::key(label))
        .max_len(MAX_SECRET)
        .labelled();
    let field = view.ui.add(root, field)?;
    Ok(view.mark(field, target))
}
