//! Which text field of the tree has the keyboard focus, as the compositor's input method
//! needs to know it (`Request::TextInput`): an on-screen keyboard appears for it and types
//! into it. The kind codes are the ones of `ultar-ime` (`Purpose::code`).

use ultar_ui::ui::Ui;
use ultar_ui::widgets::Widget;

/// Kind code of a plain text field.
pub const TEXT: u8 = 0;
/// Kind code of a password field (no suggestions, no learning).
pub const PASSWORD: u8 = 2;

/// The kind of the focused text field, `None` when the focus is not in one – or when a
/// remote control only passes it (`Ui::text_parked`: no on-screen keyboard until OK).
pub fn focused(ui: &Ui) -> Option<u8> {
    let id = ui.focused().filter(|_| !ui.text_parked())?;
    match ui.widget(id)? {
        Widget::TextField(field) if field.is_password() => Some(PASSWORD),
        Widget::TextField(_) => Some(TEXT),
        _ => None,
    }
}

/// The focus is in a text field (typed text goes there, also while [`focused`] says `None`
/// because a remote control only passes the field).
pub(super) fn in_field(ui: &Ui) -> bool {
    let widget = ui.focused().and_then(|id| ui.widget(id));
    matches!(widget, Some(Widget::TextField(_)))
}
