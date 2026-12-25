//! The bar hides itself (`bar.autohide`, `model/autohide.rs`): the shell decides, the
//! compositor hides the panel in place (`Request::SetPanelHidden`). In the shape "top bar
//! and dock" it is the top bar that hides; the dock stays.

use super::DesktopApp;
use crate::app::AppError;
use crate::model::autohide::keeps_bar;
use std::time::Duration;
use ultar_surface::proto::Request;

impl DesktopApp {
    /// Hides or shows the bar as the setting, the pointer and what is open say. Called
    /// every turn and before a popup of the bar is opened: the compositor hides a hidden
    /// panel's popups and gives them no keyboard, so the bar is shown first.
    pub(super) fn sync_autohide(&mut self) -> Result<(), AppError> {
        let on = self.shell.d.prefs.autohide;
        self.sync_others_autohide()?;
        let pointer = (self.host.surface(self.bar)).is_some_and(|s| s.pointer_inside());
        let open = (self.popup.is_some() && self.side.at.is_none())
            || self.banners.surface.is_some()
            || keeps_bar(&self.shell.d, self.shell.clock.now_ms());
        let now = self.now_ms();
        if let Some(hidden) = self.side.hide.step(on, pointer || open, now) {
            let surface = self.bar;
            (self.host.client).send(&Request::SetPanelHidden { surface, hidden })?;
        }
        Ok(())
    }

    /// The loop's wait, cut short when the bar is due to hide before it ends.
    pub(super) fn wait_for_autohide(&self, wait: Duration) -> Duration {
        let now = self.now_ms();
        let waits = [self.side.hide.wait(now), self.others_wait(now)];
        match waits.into_iter().flatten().min() {
            Some(ms) => wait.min(Duration::from_millis(ms.max(1))),
            None => wait,
        }
    }
}
