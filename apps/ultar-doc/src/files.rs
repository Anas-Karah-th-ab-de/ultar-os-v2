//! The three things a file question can do: save the document under a new name, write a
//! PDF of it, or insert a picture file. With a system picker ([`App::set_picker`]) the
//! person chooses the place in the Files window and the app gets the file **open** – no
//! path, no file area needed (`docs/archiv/integration/file-picker.md`). Without one a name is
//! asked and looked up in the Documents area only (see [`crate::place`]). An existing file
//! is never overwritten either way.

use crate::action::Out;
use crate::app::App;
use crate::dialogs::{Ask, Purpose, Then};
use crate::picture::{is_jpeg, is_png, jpeg_size, png_size};
use crate::state::{write_replacing, Doc, DocError};
use crate::{place, recovery};
use ultar_office::doc::Picture;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

/// Largest picture file taken (bytes).
const MAX_PICTURE: u64 = 16 * 1024 * 1024;
/// Widest a picture is first shown (point, about the text width of A4).
const FIRST_WIDTH_PT: f32 = 400.0;

impl App {
    /// The name typed into the question was confirmed.
    pub(crate) fn submit_name(&mut self, then: Then, purpose: Purpose) -> Result<(), UiError> {
        let name = self.field(self.nodes.name_field);
        let result = match purpose {
            Purpose::Save => self.save_named(&name),
            Purpose::Pdf => self.export_pdf(&name),
            Purpose::Picture => self.insert_picture_file(&name),
            Purpose::Open => Err(DocError::Denied),
        };
        self.ask = None;
        match result {
            Ok(label) => {
                self.message = Some(label);
                self.touch_title();
                if purpose == Purpose::Save {
                    return self.after_save(then);
                }
            }
            Err(e) => {
                let key = if purpose == Purpose::Save {
                    "doc.save_failed"
                } else {
                    "doc.file_failed"
                };
                self.message = Some(self.reason(key, &name, e));
            }
        }
        if purpose == Purpose::Picture {
            self.lay = None;
        }
        self.rebuild()
    }

    fn save_named(&mut self, name: &str) -> Result<Label, DocError> {
        let path = place::new_path(name, &self.areas).ok_or(DocError::BadName)?;
        let old = self.doc.path.clone();
        self.doc.save_as(&path)?;
        recovery::remove(old.as_deref(), &self.areas);
        recovery::remove(None, &self.areas);
        self.io.timer.reset();
        self.open_uri = place::uri_of(&path, &self.areas);
        let shown = self.doc.name().unwrap_or_default();
        Ok(Label::key_with("doc.saved", &[("name", &shown)]))
    }

    fn export_pdf(&mut self, name: &str) -> Result<Label, DocError> {
        let path = place::with_ext(name, "pdf", &self.areas).ok_or(DocError::BadName)?;
        if path.exists() {
            return Err(DocError::Exists);
        }
        let title = self.doc.name().unwrap_or_default();
        let bytes = crate::export::to_pdf(&self.doc, &title).map_err(|_| DocError::Io)?;
        write_replacing(&path, &bytes)?;
        let shown = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(Label::key_with("doc.pdf.done", &[("name", &shown)]))
    }

    fn insert_picture_file(&mut self, name: &str) -> Result<Label, DocError> {
        let path = place::existing(name, &self.areas).ok_or(DocError::BadName)?;
        let size = std::fs::metadata(&path)
            .map_err(|e| DocError::of(&e))?
            .len();
        if size > MAX_PICTURE {
            return Err(DocError::TooBig);
        }
        let bytes = std::fs::read(&path).map_err(|e| DocError::of(&e))?;
        self.insert_picture_bytes(bytes)
    }

    /// Inserts the PNG or JPEG picture `bytes` at the caret.
    fn insert_picture_bytes(&mut self, bytes: Vec<u8>) -> Result<Label, DocError> {
        let (ext, px) = if is_png(&bytes) {
            ("png", png_size(&bytes))
        } else if is_jpeg(&bytes) {
            ("jpg", jpeg_size(&bytes))
        } else {
            return Err(DocError::Unsupported);
        };
        let (w, h) = px.ok_or(DocError::Unsupported)?;
        // 96 pixels per inch: one pixel is 0.75 point; first shown no wider than the text.
        let k = (0.75_f32).min(FIRST_WIDTH_PT / w as f32);
        let count = self
            .doc
            .document
            .blocks
            .iter()
            .filter(|b| matches!(b, ultar_office::doc::Block::Picture(_)))
            .count();
        let pic = Picture {
            bytes,
            name: format!("image{}.{ext}", count + 1),
            width_pt: Some(w as f32 * k),
            height_pt: Some(h as f32 * k),
        };
        self.doc.burst_break();
        self.doc.insert_picture(pic);
        self.doc.burst_break();
        Ok(Label::key("doc.picture.done"))
    }

    /// The asking dialog for a picture/PDF/name when nothing else is open.
    pub fn ask_name(&mut self, purpose: Purpose) -> Result<(), UiError> {
        self.ask_file(Then::Stay, purpose)
    }
}

/// The same three things through the system picker.
impl App {
    /// Says whether the window has a system picker: with one, "save as", "export as PDF"
    /// and "insert picture" ask the person there instead of asking for a name.
    pub fn set_picker(&mut self, available: bool) {
        self.io.picker = available;
    }

    /// Asks for the file of `purpose`: in the system picker when there is one, else by
    /// the name question.
    pub(crate) fn ask_file(&mut self, then: Then, purpose: Purpose) -> Result<(), UiError> {
        if !self.io.picker {
            return self.ask_for(Ask::Name { then, purpose });
        }
        self.io.picking = Some((purpose, then));
        let asked = match purpose {
            Purpose::Open => Out::PickEdit,
            Purpose::Picture => Out::PickOpen,
            Purpose::Save => Out::PickSave(self.suggested("docx")),
            Purpose::Pdf => Out::PickSave(self.suggested("pdf")),
        };
        self.io.out.push(asked);
        self.close_ask()
    }

    /// "Open": another document in place of this one; unsaved changes are asked about first.
    pub(crate) fn open_other(&mut self) -> Result<(), UiError> {
        if self.doc.dirty() {
            return self.ask_for(Ask::Unsaved { then: Then::Open });
        }
        self.ask_open()
    }

    /// Asks for the document in the system picker; without one there is nothing to ask (no
    /// address is ever typed) and the status line says so.
    pub(crate) fn ask_open(&mut self) -> Result<(), UiError> {
        if !self.io.picker {
            self.close_ask()?;
            return self.open_failed(DocError::Denied);
        }
        self.ask_file(Then::Stay, Purpose::Open)
    }

    /// The picker handed over the document the person chose to edit, open. One that cannot be
    /// read leaves the document shown as it is, with the reason.
    pub fn picked_doc(
        &mut self,
        file: impl Into<ultar_pick::Kept>,
        name: &str,
    ) -> Result<(), UiError> {
        self.io.picking = None;
        match Doc::open_kept(file, name) {
            Ok(doc) => self.install(doc, None),
            Err(e) => self.open_failed(e),
        }
    }

    /// Whether the picker was asked for a document (and not for a picture).
    pub fn picks_document(&self) -> bool {
        matches!(self.io.picking, Some((Purpose::Open, _)))
    }

    /// The document's name with the ending `ext`: what the picker suggests.
    fn suggested(&self, ext: &str) -> String {
        let name = self
            .doc
            .name()
            .unwrap_or_else(|| self.ui.translator().t("doc.untitled").into_owned());
        let stem = name
            .rsplit_once('.')
            .map_or(name.as_str(), |(stem, _)| stem);
        format!("{stem}.{ext}")
    }

    /// The picker handed over the file the person chose, open for reading: the picture
    /// to insert.
    pub fn picked_open(
        &mut self,
        file: &mut impl std::io::Read,
        name: &str,
    ) -> Result<(), UiError> {
        let Some((Purpose::Picture, _)) = self.io.picking.take() else {
            return Ok(());
        };
        let inserted = ultar_pick::read_bounded(file, MAX_PICTURE)
            .map_err(|e| DocError::of(&e))
            .and_then(|bytes| bytes.ok_or(DocError::TooBig))
            .and_then(|bytes| self.insert_picture_bytes(bytes));
        self.message = Some(match inserted {
            Ok(label) => label,
            Err(e) => self.reason("doc.file_failed", name, e),
        });
        self.lay = None;
        self.rebuild()
    }

    /// The picker handed over the new file the launcher made where the person chose: the
    /// document is saved into it, or its PDF is written there.
    pub fn picked_save(
        &mut self,
        file: impl Into<ultar_pick::Kept>,
        name: &str,
    ) -> Result<(), UiError> {
        let (purpose, then) = match self.io.picking.take() {
            Some((Purpose::Picture | Purpose::Open, _)) | None => return Ok(()),
            Some(asked) => asked,
        };
        let saving = purpose == Purpose::Save;
        let result = if saving {
            self.save_into(file, name)
        } else {
            self.export_pdf_into(file.into(), name)
        };
        match result {
            Ok(label) => {
                self.message = Some(label);
                self.touch_title();
                if saving {
                    return self.after_save(then);
                }
            }
            Err(e) => {
                let key = if saving {
                    "doc.save_failed"
                } else {
                    "doc.file_failed"
                };
                self.message = Some(self.reason(key, name, e));
            }
        }
        self.rebuild()
    }

    /// Goes on with what the person asked for once the document is saved: nothing, closing
    /// the window, or a new document (the message about the saved file stays).
    pub(crate) fn after_save(&mut self, then: Then) -> Result<(), UiError> {
        match then {
            Then::Stay => self.rebuild(),
            Then::Close => {
                self.io.out.push(Out::Close);
                self.rebuild()
            }
            Then::Open => self.ask_open(),
            Then::New => {
                let said = self.message.take();
                self.reset_doc()?;
                match said {
                    Some(m) => self.say(m),
                    None => Ok(()),
                }
            }
        }
    }

    /// The picker handed nothing over though it was asked (no bus, no right).
    pub fn pick_failed(&mut self) -> Result<(), UiError> {
        if self.io.picking.take().is_none() {
            return Ok(());
        }
        let name = self.doc.name().unwrap_or_default();
        self.message = Some(self.reason("doc.file_failed", &name, DocError::Denied));
        self.rebuild()
    }

    fn save_into(
        &mut self,
        file: impl Into<ultar_pick::Kept>,
        name: &str,
    ) -> Result<Label, DocError> {
        let old = self.doc.path.clone();
        self.doc.save_into(file, name)?;
        recovery::remove(old.as_deref(), &self.areas);
        recovery::remove(None, &self.areas);
        self.io.timer.reset();
        // the document now lives where the person chose: the app has no address for it
        self.open_uri = None;
        Ok(Label::key_with("doc.saved", &[("name", name)]))
    }

    fn export_pdf_into(
        &mut self,
        mut file: ultar_pick::Kept,
        name: &str,
    ) -> Result<Label, DocError> {
        if !name.to_ascii_lowercase().ends_with(".pdf") {
            // not a name this is written under: the new file does not stay behind empty
            file.discard();
            return Err(DocError::Unsupported);
        }
        let title = self.doc.name().unwrap_or_default();
        let bytes = crate::export::to_pdf(&self.doc, &title).map_err(|_| DocError::Io)?;
        file.save(&bytes).map_err(|e| DocError::of(&e))?;
        Ok(Label::key_with("doc.pdf.done", &[("name", name)]))
    }
}
