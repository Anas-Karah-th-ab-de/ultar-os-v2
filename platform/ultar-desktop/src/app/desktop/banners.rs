//! The banners' surface: a popup of the bar that never takes the keyboard, rebuilt when the
//! banners change; closing one removes the notification (CLICKS `note.dismiss`).

use super::{screen, DesktopApp};
use crate::app::AppError;
use crate::shell::{Effect, Outcome};
use crate::view::{banners, Target};
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::Role;
use ultar_ui::event::ActionKind;

impl DesktopApp {
    /// Shows, updates or removes the banners.
    pub(super) fn sync_banners(&mut self) -> Result<(), AppError> {
        let now = (self.shell.clock.now_ms(), i64::from(self.shell.offset_s()));
        let built = banners::build(
            &self.shell.d,
            now,
            self.look,
            screen(&self.host),
            &self.shell.tr,
        )?;
        // The banners' parent is the first panel; with a top panel they go below it.
        let shift = self.banner_shift();
        let built = built.map(|(view, mut place)| {
            place.offset.1 += shift;
            (view, place)
        });
        match (built, self.banners.surface) {
            (None, Some((id, _))) => {
                self.banners.surface = None;
                self.host.close(id)?;
            }
            (None, None) => {}
            (Some((view, place)), Some((id, offset))) if offset == place.offset => {
                self.host.replace(id, view, Some(place.surface));
            }
            (Some((view, place)), old) => {
                if let Some((id, _)) = old {
                    self.host.close(id)?;
                }
                let role = Role::Popup {
                    parent: self.bar,
                    x: place.offset.0,
                    y: place.offset.1,
                };
                let id = self.host.open(
                    &WindowConfig::with_role(role, "", true),
                    view,
                    Some(place.surface),
                )?;
                self.banners.surface = Some((id, place.offset));
            }
        }
        Ok(())
    }

    /// Lets the banners' time pass – not while the pointer is on them (they never take the
    /// keyboard focus, so there is no focus to wait for) – and removes those whose time is over.
    pub(super) fn tick_banners(&mut self) -> Result<(), AppError> {
        let now = self.shell.clock.now_ms();
        let elapsed = now
            .saturating_sub(std::mem::replace(&mut self.banners.tick, now))
            .min(1_000);
        let held = self
            .banners
            .surface
            .and_then(|(id, _)| self.host.surface(id))
            .is_some_and(|s| s.pointer_inside());
        if held {
            self.shell.d.notes.hold(elapsed);
        }
        if self.shell.d.notes.expire(now) {
            self.sync_banners()?;
        }
        Ok(())
    }

    /// A click on a banner.
    pub(super) fn on_banner(&mut self, target: &Target, kind: &ActionKind) -> Outcome {
        match (target, kind) {
            (Target::Dismiss(id), ActionKind::Activated) => {
                let call = self.shell.note_closed(*id);
                // (the notification service hears only of what is closed in the sheet)
                let told = *id == crate::model::suggest::NOTE;
                Outcome {
                    effects: told.then_some(Effect::Service(call)).into_iter().collect(),
                    ..Outcome::surfaces()
                }
            }
            (Target::NoteAction(id, index), ActionKind::Activated) => {
                self.shell.note_action(*id, *index)
            }
            _ => Outcome::none(),
        }
    }
}
