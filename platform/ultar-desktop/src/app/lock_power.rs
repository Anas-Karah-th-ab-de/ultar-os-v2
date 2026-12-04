//! login.power: the sign-in's power menu (restart, power off, cancel).

use super::lock::LockApp;
use crate::ports::LockCall;
use crate::view::Target;

impl LockApp {
    /// login.power: the menu first, so that one tap never switches the device off.
    pub(super) fn power(&mut self, target: Target) {
        let svc = &mut self.state.svc;
        match target {
            Target::PowerMenu => {
                svc.power_menu = !svc.power_menu;
                self.state.access.open = false;
            }
            Target::PowerRestart if svc.restart => self.service(LockCall::Restart),
            _ => svc.power_menu = false,
        }
    }
}
