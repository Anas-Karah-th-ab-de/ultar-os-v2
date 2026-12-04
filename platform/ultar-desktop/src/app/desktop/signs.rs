//! Passes the recording marks on to the compositor, which draws them over everything – a
//! fullscreen window too (rule R8: the shell has the right `ui.shell`, no app has).

use super::DesktopApp;
use ultar_surface::proto::Request;

impl DesktopApp {
    /// Sends the marks when they changed since the last time (and once at the start).
    pub(super) fn send_signs(&mut self) {
        if let Some(sensors) = self.shell.d.svc.signs.take_change() {
            if self
                .host
                .client
                .send(&Request::SensorMarks { sensors })
                .is_err()
            {
                // not told: try again on the next turn
                self.shell.d.svc.signs.sent = None;
            }
        }
    }
}
