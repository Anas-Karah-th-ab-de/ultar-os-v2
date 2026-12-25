//! What is typed into a question of the system dialogs: taken out of its fields, which are empty
//! afterwards, and handed on – a password only as a [`Secret`].

use super::DialogApp;
use crate::dialog::DialogEffect;
use crate::view::Target;
use ultar_bus::messages::auth::Secret;
use ultar_surface::proto::SurfaceId;

impl DialogApp {
    /// What stands in the field `target` of the question on `id`.
    fn take(&mut self, id: SurfaceId, target: &Target) -> Option<String> {
        let view = self.host.view_mut(id)?;
        let field = view.node(target)?;
        let text = view.ui.text(field).unwrap_or_default().to_owned();
        let _ = view.ui.set_text(field, "");
        Some(text)
    }

    /// The number typed for a Bluetooth device: six digits answer; anything else empties the
    /// field and the question stays.
    pub(super) fn submit_passkey(&mut self, id: SurfaceId) -> Vec<DialogEffect> {
        let Some(text) = self.take(id, &Target::Password) else {
            return Vec::new();
        };
        self.dialogs.submit_passkey(&text).unwrap_or_default()
    }

    /// The password for a drive; a new one is typed twice.
    pub(super) fn submit_drive_password(&mut self, id: SurfaceId) -> Vec<DialogEffect> {
        let mut take = |target| self.take(id, &target).map(Secret::new).unwrap_or_default();
        let (first, second) = (take(Target::Password), take(Target::PasswordAgain));
        self.dialogs.submit_drive_password(first, &second)
    }

    /// The password for `auth.verify`.
    pub(super) fn submit(&mut self, id: SurfaceId, now: u64) -> Vec<DialogEffect> {
        let Some(text) = self.take(id, &Target::Password) else {
            return Vec::new();
        };
        self.dialogs.submit_password(Secret::new(text), now)
    }
}
