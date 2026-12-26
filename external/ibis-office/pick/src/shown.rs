//! "Continue on another device" for Ultar Office (OFFEN-PLAN 6.4): the document the person opens or
//! saves in this window is what the office shows next. The office itself – a program from another
//! system – says nothing of it, so this program tells the device mesh and offers the file for
//! handing over, as the system's own apps do of themselves (`docs/archiv/integration/mesh-handoff.md`).
//! Nobody hears when the office closes it again: the mesh believes the word only of a window whose
//! title names the file.

use crate::args::{Mode, Request, Title};
use crate::bridge::address;
use crate::output::{Answer, EXIT_CHOSEN};
use crate::place::Roots;
use std::fs::File;
use std::path::{Path, PathBuf};
use ultar_bus::Client;

/// A document the office opens or saves next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// Its address (`files://documents/a.docx`).
    pub address: String,
    /// Its name, as the title of the office's window has it.
    pub name: String,
    /// The file that is opened; `None`: the office makes it itself ("Save as").
    pub file: Option<PathBuf>,
}

/// The document `answer` is about; `None` for a folder, a picture to insert, data to import, a
/// working copy of a file from elsewhere, and when nothing was chosen.
pub fn document(request: &Request, roots: &Roots, answer: &Answer) -> Option<Document> {
    let mut paths = answer.stdout.lines().map(Path::new);
    let (path, new) = match &request.mode {
        Mode::Open(open) if open.title == Title::Open && !open.folders => {
            (paths.next_back()?, false)
        }
        Mode::Open(_) => return None,
        Mode::Save(_) => (paths.next()?, true),
    };
    let mut loc = (roots.locate(path)).filter(|_| answer.code == EXIT_CHOSEN)?;
    let name = loc.parts.pop()?;
    Some(Document {
        address: address(roots, path.parent(), &name),
        name,
        file: (!new).then(|| path.to_owned()),
    })
}

/// Says over `bus` that the app `app` shows `document` from now on, and offers its file. `false`:
/// there is no mesh, or the file is none the office may hand over.
pub fn tell(bus: &Client, app: &str, document: &Document) -> bool {
    let file = document.file.as_ref().map(File::open);
    let Ok(file) = file.transpose() else {
        return false;
    };
    let said = (document.address.as_str(), document.name.as_str());
    ultar_pick::opened(bus, app, said, file.as_ref())
}
