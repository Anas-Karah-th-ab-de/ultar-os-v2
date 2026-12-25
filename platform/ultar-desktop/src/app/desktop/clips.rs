//! The clipboard's history on the compositor's side (OFFEN-PLAN 11.14): every copy is read as soon
//! as it is made – its program may be gone a moment later –, a chosen entry is offered again and
//! pasted where the person was typing. A confidential copy (a password) is not even asked for.

use super::DesktopApp;
use crate::app::AppError;
use crate::model::clips::{self, Content};
use crate::shell::Outcome;
use ultar_shell_host::clip::kept_type;

impl DesktopApp {
    /// Somebody copied something (`Event::SelectionChange`); no types: the program that had copied
    /// is gone, and what it copied stays on the clipboard from the history.
    pub(super) fn copy_made(
        &mut self,
        mimes: &[String],
        confidential: bool,
    ) -> Result<Outcome, AppError> {
        if mimes.is_empty() {
            if let Some(clip) = self.shell.d.overview.clips.on_clipboard() {
                let (mime, data) = clip.content.offer();
                self.host.offer(mime, data)?;
            }
            return Ok(Outcome::none());
        }
        self.shell.d.overview.clips.copied_anew();
        let kept = kept_type(mimes).filter(|_| !confidential && self.shell.d.overview.clips.on);
        if let Some(mime) = kept {
            self.host.read_copy(mime)?;
        }
        Ok(Outcome::none())
    }

    /// What was copied is there.
    pub(super) fn copy_came(&mut self, mime: &str, data: Vec<u8>) -> Outcome {
        match Content::of(mime, data) {
            Some(content) => self.shell.on_copied(content),
            None => Outcome::none(),
        }
    }

    /// The chosen entry goes onto the clipboard and, the sheet being closed, into the window
    /// that has the keys again.
    pub(super) fn paste_clip(&mut self, id: u32) -> Result<(), AppError> {
        let Some(clip) = self.shell.d.overview.clips.get(id) else {
            return Ok(());
        };
        let content = clip.content.clone();
        let (mime, data) = content.offer();
        self.host.offer(mime, data)?;
        let now = self.now_ms();
        self.shell.d.overview.clips.add(content, now);
        // the sheet goes first: then the window has the keys
        self.rebuild(Outcome::surfaces())?;
        self.host.paste_there()?;
        Ok(())
    }

    /// The pinned texts beside the shell; with the setting off nothing is kept.
    pub(super) fn keep_clips(&self) {
        let dir = self.history_dir.as_deref();
        clips::save(&self.shell.d.overview.clips, dir, &self.shell.user);
    }

    /// `privacy.clipboard_history` changed: the state has it already; off also takes back what an
    /// entry left on the clipboard.
    pub(super) fn sync_clips(&mut self, keys: &[String]) -> Result<(), AppError> {
        if keys.iter().any(|k| k == clips::SETTING) && !self.shell.d.overview.clips.on {
            self.keep_clips();
            self.host.withdraw_offer()?;
        }
        Ok(())
    }
}
