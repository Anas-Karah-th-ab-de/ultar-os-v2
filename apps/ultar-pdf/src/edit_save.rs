//! Saving the changes of [`crate::edit`]: whole or not at all, into the file the document
//! came from (a copy beside it, moved onto it once complete; a copy of its own when another
//! program changed the file meanwhile), or – for a file the system picker handed over for
//! reading only – into a new file the person chooses ("save as"), which later saves use too.

use crate::app::{App, Out};
use crate::edit::{EditAsk, Leaving};
use crate::worker::Source;
use std::path::{Path, PathBuf};
use ultar_office::stamp::{self, Stamp};
use ultar_pick::{Kept, Next};
use ultar_ui::ui::UiError;

/// Where "save" writes.
pub(crate) enum Origin {
    /// The file at this path, and how it looked when the document was read.
    Path(PathBuf, Option<Stamp>),
    /// The new file the person chose with "save as" (saved whole through the launcher); later
    /// saves go there too.
    Kept(ultar_pick::Kept),
    /// Read only (a file the picker handed over for reading, bytes): "save" asks where.
    Ask(Source),
}

impl Origin {
    /// Where the document's bytes are read from before the first change.
    pub(crate) fn source(&self) -> Option<Source> {
        match self {
            Origin::Path(p, _) => Some(Source::Path(p.clone())),
            Origin::Ask(s) => Some(s.clone()),
            Origin::Kept(_) => None,
        }
    }

    /// Names the file the document came from ([`Source::key`]).
    pub(crate) fn key(&self) -> Option<String> {
        match self {
            Origin::Kept(kept) => kept.key(),
            other => other.source()?.key(),
        }
    }
}

impl App {
    /// Saves the changes (Ctrl+S).
    pub(crate) fn save(&mut self) -> Result<(), UiError> {
        if self.edit.writing.saves.again(self.edit.steps.now, ()) {
            return Ok(());
        }
        // a wish to leave from an earlier, cancelled "save as" does not count any more
        self.edit.leave = Leaving::Stay;
        self.save_now()
    }

    /// Saves the changes, then goes where the person wanted ([`crate::edit::Edit::leave`]).
    pub(crate) fn save_now(&mut self) -> Result<(), UiError> {
        let Some(bytes) = self.edit.bytes.clone().filter(|_| self.edit.dirty()) else {
            return self.rebuild();
        };
        if self.edit.writing.saves.again(self.edit.steps.now, ()) {
            return self.rebuild();
        }
        match self.edit.origin.take() {
            Some(Origin::Path(path, known)) => match save_path(&path, &bytes, known) {
                Ok((target, copy)) => {
                    let now = Stamp::of_path(&target);
                    self.edit.origin = Some(Origin::Path(target, now));
                    let status = if copy {
                        "pdf.edit.saved_copy"
                    } else {
                        "pdf.edit.saved"
                    };
                    return self.saved_state(self.edit.steps.now, status);
                }
                Err(_) => {
                    self.edit.origin = Some(Origin::Path(path, known));
                    self.not_saved();
                }
            },
            Some(Origin::Kept(kept)) => {
                let twin = kept.twin();
                self.edit.origin = Some(Origin::Kept(kept));
                match twin {
                    Ok(kept) => return self.start_save(kept, "", &bytes, false),
                    Err(_) => self.not_saved(),
                }
            }
            other => {
                self.edit.origin = other;
                if self.system.picker {
                    let name = self.title_name().unwrap_or_else(|| "Dokument.pdf".into());
                    self.out.push(Out::PickSave(name));
                    self.edit.status = Some("pdf.edit.save_as");
                } else {
                    self.not_saved();
                }
            }
        }
        self.rebuild()
    }

    /// The person has to see that nothing was saved: the window stays.
    fn not_saved(&mut self) {
        self.edit.status = Some("pdf.edit.error.save");
        self.edit.leave = Leaving::Stay;
    }

    /// The state number `state` is in the file now; goes where the person wanted.
    fn saved_state(&mut self, state: u64, status: &'static str) -> Result<(), UiError> {
        self.edit.steps.saved = state;
        self.edit.status = Some(status);
        self.save_shown()?;
        match std::mem::take(&mut self.edit.leave) {
            Leaving::Stay => Ok(()),
            // (changed since: the question comes)
            to => {
                if self.edit.ask == Some(EditAsk::Leave) && !self.edit.dirty() {
                    self.edit.ask = None;
                    self.rebuild()?;
                }
                self.leave_doc(to)
            }
        }
    }

    /// Shows how the save ended; a question that is open keeps what was typed into it.
    pub(crate) fn save_shown(&mut self) -> Result<(), UiError> {
        match self.edit.ask {
            None | Some(EditAsk::Leave) => self.rebuild(),
            Some(_) => Ok(()),
        }
    }

    /// The picker handed over the new file the person chose for "save as"; later saves go
    /// into it as well.
    pub fn picked_save(&mut self, kept: Kept, name: &str) -> Result<(), UiError> {
        let Some(bytes) = self.edit.bytes.clone() else {
            kept.discard_apart();
            return Ok(());
        };
        self.start_save(kept, name, &bytes, true)
    }

    /// Saves on a thread of its own ([`ultar_pick::Saves`]): the launcher and the storage may
    /// take their time, the window stays live.
    fn start_save(
        &mut self,
        kept: Kept,
        name: &str,
        bytes: &[u8],
        new: bool,
    ) -> Result<(), UiError> {
        let name = name.to_owned();
        let to = Next {
            kept,
            name,
            then: (),
        };
        let saves = &mut self.edit.writing.saves;
        if saves.running() {
            saves.wait(to);
            return Ok(());
        }
        saves.start(to, bytes.to_vec(), self.edit.steps.now, new);
        // without a launcher it is done already
        self.save_poll()
    }

    /// What the edit bar says while a save takes its time or the person waits for it.
    pub(crate) fn saving_said(&self) -> Option<&'static str> {
        self.edit.writing.saves.telling()?;
        Some(match self.edit.leave {
            Leaving::Close => "pdf.edit.saving.close",
            _ => "pdf.edit.saving",
        })
    }

    /// Takes the end of the save under way, if it has ended.
    pub(crate) fn save_poll(&mut self) -> Result<(), UiError> {
        if self.edit.writing.saves.told() {
            self.save_shown()?;
        }
        let Some(ended) = self.edit.writing.saves.ended() else {
            return Ok(());
        };
        let saved = ended.result.is_ok();
        match ended.kept {
            Some(kept) if saved || !ended.new => self.edit.origin = Some(Origin::Kept(kept)),
            // the new file stays empty: the launcher removes it again
            Some(kept) => kept.discard_apart(),
            None => {}
        }
        if saved && ended.new {
            self.doc.label = Some(ended.name);
        }
        if saved {
            self.saved_state(ended.revision, "pdf.edit.saved")?;
        } else {
            self.not_saved();
            self.save_shown()?;
        }
        let title = self.title();
        self.out.push(Out::Title(title));
        if let Some(next) = self.edit.writing.saves.waited() {
            return self.picked_save(next.kept, &next.name);
        }
        if saved && ended.again && self.edit.dirty() {
            return self.save_now();
        }
        Ok(())
    }
}

/// Writes `bytes` onto `path` whole: into a new file beside it, synced, then moved onto it.
/// When another program changed the file since it was opened (`known`), it stays and the
/// bytes go into a copy beside it (`true`). Returns where they went.
fn save_path(path: &Path, bytes: &[u8], known: Option<Stamp>) -> std::io::Result<(PathBuf, bool)> {
    use std::io::Write as _;
    let changed = known.is_some() && stamp::changed(known, Stamp::of_path(path));
    let target: PathBuf = if changed {
        stamp::copy_path(path).ok_or(std::io::ErrorKind::AlreadyExists)?
    } else {
        path.to_path_buf()
    };
    let dir = target.parent().ok_or(std::io::ErrorKind::NotFound)?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = dir.join(format!(".{name}.ultar-pdf"));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()));
    if let Err(e) = written.and_then(|()| std::fs::rename(&temp, &target)) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    Ok((target, changed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_replaces_the_file_whole_or_writes_a_copy_when_it_changed() {
        let dir = std::env::temp_dir().join(format!("ultar-pdf-save-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("a.pdf");
        let _ = std::fs::write(&path, b"old");
        let known = Stamp::of_path(&path);
        assert!(matches!(
            save_path(&path, b"new bytes", known),
            Ok((_, false))
        ));
        assert_eq!(
            std::fs::read(&path).unwrap_or_default(),
            b"new bytes".to_vec()
        );
        // another program wrote the file in between: a copy, the file stays
        let _ = std::fs::write(&path, b"theirs, longer");
        assert!(matches!(save_path(&path, b"mine", known), Ok((_, true))));
        assert_eq!(
            std::fs::read(&path).unwrap_or_default(),
            b"theirs, longer".to_vec()
        );
        let names: Vec<String> = std::fs::read_dir(&dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(
            names.iter().all(|n| !n.starts_with('.')),
            "no temporary file left: {names:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
