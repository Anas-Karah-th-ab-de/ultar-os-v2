//! Passes the recording marks on to the compositor, which draws them over everything – a
//! fullscreen window too (rule R8: the shell has the right `ui.shell`, no app has) – and
//! the badge "Helper" on the windows of the app the helper operates (`agent.operating`).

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
        let d = &mut self.shell.d;
        for (window, helper) in d.svc.signs.helper_changes(&d.windows) {
            if self
                .host
                .client
                .send(&Request::MarkWindow { window, helper })
                .is_err()
            {
                // not told: asked again on the next turn
                let marked = &mut d.svc.signs.helper_marked;
                if helper {
                    marked.remove(&window);
                } else {
                    marked.insert(window);
                }
            }
        }
    }
}
