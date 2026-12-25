//! What the compositor tells the shell beside input: the shell's keys, the windows and workspaces,
//! the displays, the keyboard layouts, the window menu, a copy that was made.

use super::DesktopApp;
use crate::app::AppError;
use crate::model::beside::Half;
use crate::shell::Outcome;
use ultar_surface::proto::Event;

impl DesktopApp {
    /// Something the compositor tells the shell.
    pub(super) fn heard(&mut self, event: Event) -> Result<Outcome, AppError> {
        let d = &mut self.shell.d;
        Ok(match event {
            Event::ShellKey {
                code, modifiers, ..
            } => {
                let shift = modifiers.has(ultar_surface::proto::Modifiers::SHIFT);
                self.shell.on_shell_key_with(code, shift)
            }
            Event::WindowsChanged { windows } => {
                self.link.iter_mut().for_each(|l| l.show(&windows));
                let out = self.shell.on_windows(windows);
                self.follow_new_apps();
                out
            }
            Event::Places(places) => {
                self.link
                    .iter_mut()
                    .for_each(|l| l.door.answer(places.clone()));
                Outcome::none()
            }
            Event::Workspaces { current, count } => {
                d.overview.workspaces = Some((current, count));
                Outcome::surfaces()
            }
            Event::WindowThumbnail {
                window,
                width,
                height,
                data,
            } => self.picture_of(window, (width.into(), height.into()), data),
            Event::KeyboardLayouts { names, active } => {
                let save = self.layouts.announced(&names, active);
                d.layouts = crate::model::state::Layouts { names, active };
                self.save_layout(save);
                Outcome::surfaces()
            }
            Event::ShellFocusLost { .. } | Event::SessionLocked { locked: true } => {
                self.shell.close()
            }
            Event::Output(_) | Event::OutputRemoved { .. } => {
                d.outputs = self.host.client.outputs().to_vec();
                self.follow_displays();
                self.sync_others(false)?;
                Outcome::surfaces()
            }
            Event::ActivationToken { token } => {
                self.launch_due(Some(token))?;
                Outcome::none()
            }
            Event::WindowMenu { window, x, y } => self.shell.on_window_menu(window, (x, y)),
            Event::FreeHalf { window, half } => self.shell.on_free_half(Half::of(window, half)),
            Event::SelectionChange {
                mimes,
                confidential,
            } => self.copy_made(&mimes, confidential)?,
            _ => Outcome::none(),
        })
    }

    /// The small picture of a window for the overview.
    fn picture_of(&mut self, window: u32, size: (u32, u32), data: Vec<u8>) -> Outcome {
        match ultar_ui::widgets::Thumbnail::new(size.0, size.1, data) {
            Some(thumb) => {
                self.shell.d.overview.keep_thumb(window, thumb);
                Outcome::surfaces()
            }
            None => Outcome::none(),
        }
    }
}
