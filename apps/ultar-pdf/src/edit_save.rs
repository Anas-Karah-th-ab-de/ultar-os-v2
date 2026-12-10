//! Saving the changes of [`crate::edit`]: whole or not at all, into the file the document
//! came from (a copy beside it, moved onto it once complete; a copy of its own when another
//! program changed the file meanwhile), or – for a file the system picker handed over for
//! reading only – into a new file the person chooses ("save as"), which later saves use too.

use crate::app::{App, Out};
use crate::worker::Source;
use std::path::{Path, PathBuf};
use ultar_office::stamp::{self, Stamp};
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
}

impl App {
    /// Saves the changes (Ctrl+S).
    pub(crate) fn save(&mut self) -> Result<(), UiError> {
        let Some(bytes) = self.edit.bytes.clone().filter(|_| self.edit.dirty()) else {
            return Ok(());
        };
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
                    self.saved_up_to(bytes.len(), status);
                }
                Err(_) => {
                    self.edit.origin = Some(Origin::Path(path, known));
                    self.edit.status = Some("pdf.edit.error.save");
                }
            },
            Some(Origin::Kept(mut kept)) => {
                let saved = kept.save(&bytes).is_ok();
                self.edit.origin = Some(Origin::Kept(kept));
                if saved {
                    self.saved_up_to(bytes.len(), "pdf.edit.saved");
                } else {
                    self.edit.status = Some("pdf.edit.error.save");
                }
            }
            other => {
                self.edit.origin = other;
                if self.system.picker {
                    let name = self.title_name().unwrap_or_else(|| "Dokument.pdf".into());
                    self.out.push(Out::PickSave(name));
                    self.edit.status = Some("pdf.edit.save_as");
                } else {
                    self.edit.status = Some("pdf.edit.error.save");
                }
            }
        }
        self.rebuild()
    }

    /// The bytes up to `len` are in the file now.
    fn saved_up_to(&mut self, len: usize, status: &'static str) {
        self.edit.saved = len;
        self.edit.status = Some(status);
        if self.edit.close_after_save {
            self.out.push(Out::Close);
        }
    }

    /// The picker handed over the new file the person chose for "save as"; later saves go
    /// into it as well.
    pub fn picked_save(&mut self, mut kept: ultar_pick::Kept, name: &str) -> Result<(), UiError> {
        let Some(bytes) = self.edit.bytes.clone() else {
            kept.discard();
            return Ok(());
        };
        if kept.save(&bytes).is_ok() {
            self.edit.origin = Some(Origin::Kept(kept));
            self.doc.label = Some(name.to_owned());
            self.saved_up_to(bytes.len(), "pdf.edit.saved");
        } else {
            // the new file stays empty: the launcher removes it again
            kept.discard();
            self.edit.status = Some("pdf.edit.error.save");
        }
        let title = self.title();
        self.out.push(Out::Title(title));
        self.rebuild()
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
