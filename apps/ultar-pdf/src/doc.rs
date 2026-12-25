//! The open document as the window sees it: its state, page sizes, outline, the caches of
//! pictures and page texts, and the channel to the render worker (`worker.rs`). Nothing here
//! waits for the worker: requests are sent, answers are taken with [`Doc::poll`].

use crate::cache::{Cache, Key};
use crate::place::ReadError;
use crate::search::Hit;
use crate::text::PageText;
use crate::tiles::{Tile, Tiles};
use crate::worker::{self, Bytes, Cmd, Evt, Failure, How, Source, Want};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use ultar_apart::Kept;
use ultar_office::pdf::{OpenError, OutlineItem, PageImage, PdfInfo};
use ultar_office::pdfedit::PageMarks;

/// Bytes of page pictures kept (the manifest allows 120 MB for the whole app).
pub const PAGE_BUDGET: usize = 40 * 1024 * 1024;
/// Bytes of thumbnails kept.
pub const THUMB_BUDGET: usize = 8 * 1024 * 1024;
/// Page texts kept in the window.
const TEXT_CAP: usize = 96;

/// The state of the reader, one of the designed states (APP-RULES §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocState {
    NoFile,
    Opening,
    Open,
    NeedsPassword,
    /// Encrypted in a way the reader cannot open.
    Unsupported,
    Damaged,
}

/// What is still missing: pictures (page, scale), page texts, thumbnails (page, scale).
pub type Missing = (Vec<(usize, f32)>, Vec<usize>, Vec<(usize, f32)>);

/// What `poll` took from the worker.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// The state changed (opened, failed, needs a password).
    State,
    /// A page picture arrived (or a page failed).
    Picture,
    /// A thumbnail arrived.
    Thumb,
    /// The text layer of a page arrived.
    Text(usize),
    /// The hits on one page for search `id`.
    Found { id: u32, hits: Vec<Hit> },
    /// The fields and notes were read again (after a change).
    Marks,
}

/// The page texts kept in the window, at most [`TEXT_CAP`]; the oldest goes first.
#[derive(Default)]
struct Texts {
    by_page: HashMap<usize, Arc<PageText>>,
    order: VecDeque<usize>,
}

impl Texts {
    fn keep(&mut self, page: usize, text: Arc<PageText>) {
        if self.by_page.insert(page, text).is_none() {
            self.order.push_back(page);
        }
        while self.order.len() > TEXT_CAP {
            if let Some(old) = self.order.pop_front() {
                self.by_page.remove(&old);
            }
        }
    }
}

/// An open document (or one that is not yet / could not be opened).
pub struct Doc {
    pub state: DocState,
    /// Why a file could not be read, when that was the reason.
    pub read_error: Option<ReadError>,
    pub info: Option<PdfInfo>,
    /// Page sizes in points (unrotated), one per page.
    pub sizes: Vec<(f32, f32)>,
    pub outline: Vec<OutlineItem>,
    /// The form fields and notes.
    pub marks: PageMarks,
    /// The URI it was opened with (for the title and the mesh).
    pub uri: Option<String>,
    /// The name of a document that was handed over open by the system picker (it has no
    /// URI).
    pub label: Option<String>,
    source: Option<Source>,
    pages: Cache,
    thumbs: Cache,
    tiles: Tiles,
    texts: Texts,
    failed: HashSet<usize>,
    link: Link,
}

/// The window's end of the render worker.
struct Link {
    /// What the worker was last asked for.
    asked: Want,
    /// The channels to and from the worker.
    chan: Option<(Sender<Cmd>, Receiver<Evt>)>,
}

impl Doc {
    fn new(
        state: DocState,
        uri: Option<String>,
        source: Option<Source>,
        channels: Option<(Sender<Cmd>, Receiver<Evt>)>,
    ) -> Doc {
        Doc {
            state,
            read_error: None,
            info: None,
            sizes: Vec::new(),
            outline: Vec::new(),
            marks: PageMarks::default(),
            uri,
            label: None,
            source,
            pages: Cache::new(PAGE_BUDGET),
            thumbs: Cache::new(THUMB_BUDGET),
            tiles: Tiles::default(),
            texts: Texts::default(),
            failed: HashSet::new(),
            link: Link {
                asked: Want::default(),
                chan: channels,
            },
        }
    }

    /// No document (the initial state).
    pub fn none() -> Doc {
        Doc::new(DocState::NoFile, None, None, None)
    }

    /// A document that could not be reached (the file is missing, the URI is wrong).
    pub fn unreadable(uri: Option<String>, why: ReadError) -> Doc {
        let mut doc = Doc::new(DocState::NoFile, uri, None, None);
        doc.read_error = Some(why);
        doc
    }

    /// Opens the file at `path`; the worker reads and parses it, the window does not wait.
    pub fn open_path(path: &Path, uri: Option<String>, password: Option<&str>) -> Doc {
        Doc::with(Source::Path(path.to_owned()), uri, password)
    }

    /// Opens from memory (tests, fixtures).
    pub fn from_bytes(bytes: Vec<u8>, uri: Option<String>, password: Option<&str>) -> Doc {
        let bytes = Arc::new(Kept::whole(&[&bytes]));
        Doc::with(Source::Bytes(bytes), uri, password)
    }

    fn with(source: Source, uri: Option<String>, password: Option<&str>) -> Doc {
        Doc::start(source, uri, How::New(password.map(str::to_owned)))
    }

    fn start(source: Source, uri: Option<String>, how: How) -> Doc {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let for_worker = source.clone();
        std::thread::spawn(move || worker::run(for_worker, how, cmd_rx, evt_tx));
        Doc::new(DocState::Opening, uri, Some(source), Some((cmd_tx, evt_rx)))
    }

    /// Opens the open `file` the person chose in the system picker; the worker reads it.
    /// The reader has no path and no URI for it, only `name` to show.
    pub fn open_file(file: std::fs::File, name: &str) -> Doc {
        let mut doc = Doc::with(Source::File(Arc::new(file)), None, None);
        doc.label = Some(name.to_owned());
        doc
    }

    /// Names the open document's file (`None`: nothing is open, or it came from memory); it
    /// changes when the reader shows another file.
    pub fn shared_key(&self) -> Option<String> {
        let open = self.state == DocState::Open;
        self.source.as_ref().filter(|_| open)?.key()
    }

    /// The open document's file, open: what is offered for handing over to another device.
    pub fn shared_file(&self) -> Option<std::fs::File> {
        match self.source.as_ref()? {
            Source::Path(path) => std::fs::File::open(path).ok(),
            Source::File(file) => file.try_clone().ok(),
            Source::Bytes(_) => None,
        }
    }

    /// Where the document's bytes come from.
    pub(crate) fn source(&self) -> Option<&Source> {
        self.source.as_ref()
    }

    /// The document again from `bytes` (after a change): it stays open meanwhile, and the
    /// pictures and texts of every page but `changed` are kept, so nothing flickers.
    pub(crate) fn reopened(&mut self, bytes: Bytes, changed: Option<usize>) -> Doc {
        let how = How::Known(self.info.clone().unwrap_or_default(), self.sizes.clone());
        let mut doc = Doc::start(Source::Bytes(bytes), self.uri.clone(), how);
        doc.label = self.label.clone();
        doc.state = DocState::Open;
        doc.info = self.info.clone();
        doc.sizes = self.sizes.clone();
        doc.outline = self.outline.clone();
        doc.marks = self.marks.clone();
        doc.pages = std::mem::replace(&mut self.pages, Cache::new(PAGE_BUDGET));
        doc.thumbs = std::mem::replace(&mut self.thumbs, Cache::new(THUMB_BUDGET));
        doc.texts = std::mem::take(&mut self.texts);
        if let Some(page) = changed {
            doc.pages.forget(page);
            doc.thumbs.forget(page);
        } else {
            doc.pages = Cache::new(PAGE_BUDGET);
            doc.thumbs = Cache::new(THUMB_BUDGET);
        }
        doc
    }

    /// The words of the pages are read again when they are wanted.
    pub(crate) fn forget_texts(&mut self) {
        self.texts = Texts::default();
    }

    /// The same file again with a password (the password dialog).
    pub fn with_password(&self, password: &str) -> Doc {
        match &self.source {
            Some(s) => {
                let mut doc = Doc::with(s.clone(), self.uri.clone(), Some(password));
                doc.label = self.label.clone();
                doc
            }
            None => Doc::none(),
        }
    }

    fn send(&self, cmd: Cmd) {
        if let Some((tx, _)) = &self.link.chan {
            let _ = tx.send(cmd);
        }
    }

    /// Takes what the worker sent since the last call and applies it.
    pub fn poll(&mut self) -> Vec<Change> {
        let mut events = Vec::new();
        if let Some((_, rx)) = &self.link.chan {
            while let Ok(evt) = rx.try_recv() {
                events.push(evt);
            }
        }
        events.into_iter().filter_map(|e| self.apply(e)).collect()
    }

    fn apply(&mut self, evt: Evt) -> Option<Change> {
        match evt {
            // the document again after a change (`reopened`): it was shown all along
            Evt::Marks(marks) => {
                self.marks = marks;
                Some(Change::Marks)
            }
            Evt::Opened(Ok(o)) => {
                self.sizes = o.sizes;
                self.outline = o.outline;
                self.marks = o.marks;
                self.info = Some(o.info);
                self.state = DocState::Open;
                Some(Change::State)
            }
            Evt::Opened(Err(Failure::Pdf(OpenError::Password))) => {
                self.fail(DocState::NeedsPassword)
            }
            Evt::Opened(Err(Failure::Pdf(OpenError::Unsupported))) => {
                self.fail(DocState::Unsupported)
            }
            Evt::Opened(Err(Failure::Pdf(OpenError::Damaged))) => self.fail(DocState::Damaged),
            Evt::Opened(Err(Failure::Read(e))) => {
                self.read_error = Some(e);
                self.fail(DocState::NoFile)
            }
            Evt::Rendered { page, scale, img } => {
                self.pages.insert(Key::new(page, scale), img);
                Some(Change::Picture)
            }
            Evt::Tile { tile, img } => {
                self.tiles.insert(tile, img);
                Some(Change::Picture)
            }
            Evt::Thumb { page, scale, img } => {
                self.thumbs.insert(Key::new(page, scale), img);
                Some(Change::Thumb)
            }
            Evt::Failed { page } => {
                self.failed.insert(page);
                Some(Change::Picture)
            }
            Evt::Text { page, text } => {
                self.keep_text(page, text);
                Some(Change::Text(page))
            }
            Evt::Found { id, hits, .. } => Some(Change::Found { id, hits }),
        }
    }

    fn fail(&mut self, state: DocState) -> Option<Change> {
        self.state = state;
        Some(Change::State)
    }

    fn keep_text(&mut self, page: usize, text: Arc<PageText>) {
        self.texts.keep(page, text);
    }

    /// Tells the worker what is wanted now, most important first; what is cached (or
    /// failed) is left out, and an unchanged wish is not sent again.
    pub fn want(
        &mut self,
        renders: Vec<(usize, f32)>,
        mut tiles: Vec<Tile>,
        texts: Vec<usize>,
        thumbs: Vec<(usize, f32)>,
    ) {
        self.tiles.touch(&tiles);
        tiles.retain(|t| !self.tiles.has(*t) && !self.failed.contains(&t.page));
        let want = Want {
            tiles,
            renders: renders
                .into_iter()
                .filter(|&(p, s)| !self.pages.has(Key::new(p, s)) && !self.failed.contains(&p))
                .collect(),
            texts: texts
                .into_iter()
                .filter(|p| !self.texts.by_page.contains_key(p))
                .collect(),
            thumbs: thumbs
                .into_iter()
                .filter(|&(p, s)| !self.thumbs.has(Key::new(p, s)) && !self.failed.contains(&p))
                .collect(),
        };
        if want != self.link.asked {
            self.link.asked = want.clone();
            self.send(Cmd::Want(want));
        }
    }

    /// Starts search `id` for `tokens`, beginning at page `start`.
    pub fn search(&self, id: u32, tokens: Vec<String>, start: usize) {
        self.send(Cmd::Search { id, tokens, start });
    }

    /// Something asked for has not arrived yet (the window polls faster meanwhile).
    pub fn pending(&self) -> bool {
        if self.state == DocState::Opening {
            return true;
        }
        let a = &self.link.asked;
        a.renders
            .iter()
            .any(|&(p, s)| !self.pages.has(Key::new(p, s)) && !self.failed.contains(&p))
            || a.tiles
                .iter()
                .any(|t| !self.tiles.has(*t) && !self.failed.contains(&t.page))
            || a.texts.iter().any(|p| !self.texts.by_page.contains_key(p))
            || a.thumbs
                .iter()
                .any(|&(p, s)| !self.thumbs.has(Key::new(p, s)) && !self.failed.contains(&p))
    }

    /// What is still missing, for the logs and the tests: (pictures, texts, thumbnails).
    pub fn missing(&self) -> Missing {
        let a = &self.link.asked;
        let pictures = a
            .renders
            .iter()
            .filter(|&&(p, s)| !self.pages.has(Key::new(p, s)) && !self.failed.contains(&p))
            .copied()
            .collect();
        let texts = a
            .texts
            .iter()
            .filter(|p| !self.texts.by_page.contains_key(p))
            .copied()
            .collect();
        let thumbs = a
            .thumbs
            .iter()
            .filter(|&&(p, s)| !self.thumbs.has(Key::new(p, s)) && !self.failed.contains(&p))
            .copied()
            .collect();
        (pictures, texts, thumbs)
    }

    /// The picture of `page` at exactly `scale`.
    pub fn image(&mut self, page: usize, scale: f32) -> Option<Arc<PageImage>> {
        self.pages.get(Key::new(page, scale))
    }

    /// The newest picture of `page` at any scale (drawn stretched until the right one arrives).
    pub fn stale_image(&self, page: usize) -> Option<Arc<PageImage>> {
        self.pages.newest_of(page)
    }

    /// The sharp parts of `page` at `scale` that have arrived.
    pub fn tiles(&self, page: usize, scale: f32) -> impl Iterator<Item = &(Tile, Arc<PageImage>)> {
        self.tiles.of(page, scale)
    }

    /// The newest thumbnail of `page`.
    pub fn thumb(&self, page: usize) -> Option<Arc<PageImage>> {
        self.thumbs.newest_of(page)
    }

    /// The page's text layer, once the worker delivered it.
    pub fn text(&self, page: usize) -> Option<Arc<PageText>> {
        self.texts.by_page.get(&page).cloned()
    }

    /// The page could not be drawn.
    pub fn page_failed(&self, page: usize) -> bool {
        self.failed.contains(&page)
    }

    /// Bytes held by page pictures and thumbnails.
    pub fn cache_bytes(&self) -> usize {
        self.pages.bytes() + self.thumbs.bytes() + self.tiles.bytes()
    }
}

impl Drop for Doc {
    fn drop(&mut self) {
        // The worker ends by itself; the window never waits for a render in progress.
        self.send(Cmd::Shutdown);
    }
}
