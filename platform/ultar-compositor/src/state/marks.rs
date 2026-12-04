//! The signs the shell asks for (rule R8): the badge "Helper" on a window and the
//! recording marks. Only a client with [`Rights::SHELL`] may set them; an app's request
//! ends the app with `Permission` and changes nothing.

use super::{ClientId, State};
use ultar_surface::proto::{ErrorCode, Request, Rights, Sensors};

impl State {
    /// Applies [`Request::MarkWindow`] or [`Request::SensorMarks`].
    pub(super) fn marks_request(&mut self, client: ClientId, r: Request) -> Result<(), ErrorCode> {
        self.require(client, Rights::SHELL)?;
        match r {
            Request::MarkWindow { window, helper } => {
                // a system dialog never carries a badge
                let found = self
                    .windows
                    .iter_mut()
                    .find(|w| w.id == window && !w.secure);
                if let Some(w) = found {
                    if w.title.helper != helper {
                        w.title.helper = helper;
                        let area = w.painted_area();
                        self.damage_logical(area);
                    }
                }
                Ok(())
            }
            Request::SensorMarks { sensors } => {
                self.set_sensors(sensors);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The recording marks the shell reported.
    pub fn sensors(&self) -> Sensors {
        self.session.shell.sensors
    }

    fn set_sensors(&mut self, sensors: Sensors) {
        if self.session.shell.sensors == sensors {
            return;
        }
        self.session.shell.sensors = sensors;
        let rtl = self.rtl();
        let rects: Vec<_> = self
            .layout
            .enabled()
            .flat_map(|o| {
                crate::cursor::MARK_SLOTS.map(|slot| crate::cursor::mark_rect(o, rtl, slot))
            })
            .collect();
        for r in rects {
            self.damage_logical(r);
        }
    }
}
