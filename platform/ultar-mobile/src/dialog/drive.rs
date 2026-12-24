//! The password of an encrypted drive as a sheet of the phone (OFFEN-PLAN 9.9b): one field to
//! open a drive, two for a new password; the same texts as the desktop's dialog. Draft of
//! wave 4 (`design/entwuerfe`, CompactDriveUnlock and CompactDrivePassword); the owner's
//! approval is outstanding.

use super::sheet::Sheet;
use super::DialogClick;
use ultar_bus::messages::auth::MAX_SECRET;
use ultar_bus::messages::volumes::DriveKind;
use ultar_bus::messages::volumes_crypt::{
    AskDrivePassword, DriveSecret, MAX_DRIVE_NAME, MIN_PASSWORD,
};
use ultar_dialog_core::{Dialogs, DriveProblem};
use ultar_i18n::units::format_size;
use ultar_i18n::{Arg, Translator};
use ultar_ui::layout::Sizing;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{ButtonVariant, Label, TextField};

/// The sheet; the first field has the focus.
pub fn ask(b: &mut Sheet<'_>, d: &Dialogs, a: &AskDrivePassword) -> Result<(), UiError> {
    let drive = drive_name(a, b.ui.translator());
    let new = a.purpose == DriveSecret::New;
    let (title, text, field, yes) = match new {
        false => (
            "mobile.dialog.drive.open",
            "mobile.dialog.drive.open.text",
            "mobile.dialog.drive.password",
            "mobile.dialog.drive.unlock",
        ),
        true => (
            "mobile.dialog.drive.new",
            "mobile.dialog.drive.new.text",
            "mobile.dialog.drive.new_password",
            "mobile.dialog.drive.encrypt",
        ),
    };
    let title = Label::key_with(title, &[("drive", drive.as_str())]);
    b.texts(title, Label::key(text))?;
    let first = secret(b, field)?;
    b.built.password = Some(first);
    if new {
        let again = secret(b, "mobile.dialog.drive.repeat")?;
        b.built.again = Some(again);
        let least = MIN_PASSWORD.to_string();
        let error = d.drive_problem.map(|(problem, _)| match problem {
            DriveProblem::Short => {
                let count = [("count", least.as_str())];
                (first, Label::key_with("mobile.dialog.drive.short", &count))
            }
            DriveProblem::Different => (again, Label::key("mobile.dialog.drive.different")),
        });
        if let Some((field, error)) = error {
            b.ui.set_error(field, Some(error))?;
        }
    } else if a.purpose == DriveSecret::Again {
        let wrong = Label::key("mobile.dialog.auth.wrong");
        b.ui.set_error(first, Some(wrong))?;
    }
    let primary = ButtonVariant::Primary;
    b.button(yes, primary, None, DialogClick::Authenticate)?;
    b.yes_no(None, "mobile.dialog.cancel")?;
    b.built.focus = Some(first);
    Ok(())
}

/// The drive's name; without one what it is and how big ("USB drive 32.0 GB").
fn drive_name(a: &AskDrivePassword, tr: &Translator) -> String {
    let name: String = a.drive.trim().chars().take(MAX_DRIVE_NAME).collect();
    if !name.is_empty() {
        return name;
    }
    let key = match a.kind {
        DriveKind::Usb => "mobile.dialog.drive.usb",
        DriveKind::Card => "mobile.dialog.drive.card",
        DriveKind::Disk => "mobile.dialog.drive.disk",
    };
    let size = format_size(a.size_bytes, tr);
    tr.t_args(key, &[("size", Arg::Str(&size))])
}

fn secret(b: &mut Sheet<'_>, label: &str) -> Result<NodeId, UiError> {
    let body = b.body;
    let field = TextField::password(Label::key(label)).max_len(MAX_SECRET);
    b.add(body, field, Sizing::AUTO)
}
