//! The render worker: one thread asks the opened document ([`crate::apart`]) for page pictures,
//! thumbnails, page text and search. The window never waits for it: it sends what it wants
//! ([`Want`], newest wins, visible pages first) and takes the answers with `try_recv`.

use crate::apart::{patience, Pdf};
use crate::place::ReadError;
use crate::search::{find_in_text, Hit};
use crate::text::PageText;
use crate::tiles::Tile;
pub use crate::wire::Bytes;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::Instant;
use ultar_apart::{Kept, Lost, Room};
use ultar_office::pdf::{OpenError, OutlineItem, PageImage, PdfInfo};
use ultar_office::pdfedit::PageMarks;

/// Most pixels of one page picture (a larger zoom is drawn from a smaller picture, with sharp
/// tiles over it).
pub const MAX_PAGE_PIXELS: f32 = 4_000_000.0;
/// Most pixels of one thumbnail.
pub const MAX_THUMB_PIXELS: f32 = 120_000.0;
/// Largest file the reader opens.
pub const MAX_FILE: u64 = 512 * 1024 * 1024;
/// Page texts the worker keeps.
const TEXT_CAP: usize = 128;
/// Bytes of a file read at once.
const PART: usize = 256 << 10;

/// Where the bytes of the document come from.
#[derive(Clone, Debug)]
pub enum Source {
    Path(PathBuf),
    Bytes(Bytes),
    /// A file that was handed over open by the system picker (there is no path to it).
    File(Arc<std::fs::File>),
}

impl Source {
    /// Names the file (`None`: bytes in memory); another text for every file.
    pub(crate) fn key(&self) -> Option<String> {
        match self {
            Source::Path(path) => Some(path.to_string_lossy().into_owned()),
            Source::File(file) => ultar_pick::file_key(file),
            Source::Bytes(_) => None,
        }
    }
}

/// Why the document did not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Read(ReadError),
    Pdf(OpenError),
}

/// What the worker found out while opening.
#[derive(Debug, Clone)]
pub struct Opened {
    pub info: PdfInfo,
    pub sizes: Vec<(f32, f32)>,
    pub outline: Vec<OutlineItem>,
    /// The form fields and notes.
    pub marks: PageMarks,
}

/// What the window wants, most important first. A new `Want` replaces the old one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Want {
    /// (page, scale) pictures.
    pub renders: Vec<(usize, f32)>,
    /// Sharp parts of pages (`tiles.rs`).
    pub tiles: Vec<Tile>,
    /// Pages whose text layer is needed (selection, highlights).
    pub texts: Vec<usize>,
    /// (page, scale) thumbnails.
    pub thumbs: Vec<(usize, f32)>,
}

/// One kind of work for a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Render,
    Text,
    Tile,
    Thumb,
}

impl Want {
    /// What comes first of all this, and for which page.
    fn first(&self) -> Option<(Kind, usize)> {
        let render = self.renders.first().map(|r| (Kind::Render, r.0));
        let text = || self.texts.first().map(|page| (Kind::Text, *page));
        let tile = || self.tiles.first().map(|t| (Kind::Tile, t.page));
        let thumb = || self.thumbs.first().map(|t| (Kind::Thumb, t.0));
        render.or_else(text).or_else(tile).or_else(thumb)
    }
}

pub enum Cmd {
    Want(Want),
    /// Search `tokens` over all pages, beginning at page `start` and wrapping around.
    Search {
        id: u32,
        tokens: Vec<String>,
        start: usize,
    },
    Shutdown,
}

pub enum Evt {
    Opened(Result<Box<Opened>, Failure>),
    /// The fields and notes of a document that was open before it was changed.
    Marks(PageMarks),
    Rendered {
        page: usize,
        scale: f32,
        img: Arc<PageImage>,
    },
    Tile {
        tile: Tile,
        img: Arc<PageImage>,
    },
    Thumb {
        page: usize,
        scale: f32,
        img: Arc<PageImage>,
    },
    /// The page could not be drawn (damaged content).
    Failed {
        page: usize,
    },
    Text {
        page: usize,
        text: Arc<PageText>,
    },
    /// The hits on one page of search `id` (empty when the page has none).
    Found {
        id: u32,
        page: usize,
        hits: Vec<Hit>,
    },
}

struct Scan {
    id: u32,
    tokens: Vec<String>,
    order: Vec<usize>,
    next: usize,
}

/// What the window sent. It is looked at also while the document takes its time: when the window
/// is gone, nobody waits for the answer.
struct Inbox {
    rx: Receiver<Cmd>,
    waiting: RefCell<VecDeque<Cmd>>,
    gone: Cell<bool>,
}

impl Inbox {
    /// Takes what has come; whether the window is gone.
    fn look(&self) -> bool {
        while !self.gone.get() {
            match self.rx.try_recv() {
                Err(TryRecvError::Empty) => break,
                Ok(cmd) => self.put(Some(cmd)),
                Err(TryRecvError::Disconnected) => self.put(None),
            }
        }
        self.gone.get()
    }

    /// Whether `work`, begun at `since`, is worked on no longer: the window is gone, or it has gone
    /// on to another page ([`patience`]). So a page that never ends does not keep the person from
    /// the others.
    fn given_up(&self, since: Instant, work: (Kind, usize)) -> bool {
        if self.look() {
            return true;
        }
        let waiting = self.waiting.borrow();
        let newest = waiting.iter().rev().find_map(|cmd| match cmd {
            Cmd::Want(want) => Some(want),
            _ => None,
        });
        since.elapsed() > patience() && newest.is_some_and(|want| want.first() != Some(work))
    }

    /// Keeps `cmd`; the last one (or none at all) says that the window is gone.
    fn put(&self, cmd: Option<Cmd>) {
        match cmd {
            None | Some(Cmd::Shutdown) => self.gone.set(true),
            Some(cmd) => self.waiting.borrow_mut().push_back(cmd),
        }
    }

    /// The next command: one that is there, or – when there is nothing else to do – the one that
    /// comes.
    fn next(&self, idle: bool) -> Option<Cmd> {
        self.look();
        if idle && !self.gone.get() && self.waiting.borrow().is_empty() {
            self.put(self.rx.recv().ok());
        }
        self.waiting.borrow_mut().pop_front()
    }
}

struct Worker {
    doc: Pdf,
    inbox: Inbox,
    tx: Sender<Evt>,
    want: Want,
    scan: Option<Scan>,
    texts: HashMap<usize, Arc<PageText>>,
    text_order: VecDeque<usize>,
}

/// The document's bytes (also read when the person starts changing it, `edit.rs`), in memory a
/// helper can read too.
pub(crate) fn load(source: Source) -> Result<Bytes, Failure> {
    let read = match source {
        Source::Bytes(bytes) => return Ok(bytes),
        Source::Path(path) => File::open(path).and_then(|file| whole(&file)),
        // from its start: the same open file is read again with a password
        Source::File(file) => whole(&file),
    };
    let read = read.map_err(|e| Failure::Read(ReadError::of(&e)))?;
    read.map(Arc::new).ok_or(Failure::Read(ReadError::Io))
}

/// The whole `file`; `None`: it is larger than [`MAX_FILE`].
fn whole(mut file: &File) -> io::Result<Option<Kept>> {
    let long = file.metadata()?.len();
    if long > MAX_FILE {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(0))?;
    let Ok(room) = Room::new(long) else {
        let read = ultar_pick::read_bounded(&mut file, MAX_FILE)?;
        return Ok(read.map(|bytes| Kept::whole(&[&bytes])));
    };
    let (mut part, mut all) = (vec![0; PART], 0);
    // (what is added to it meanwhile does not count)
    let mut rest = file.take(long);
    loop {
        match rest.read(&mut part) {
            Ok(0) => return room.keep(all).map(Some),
            Ok(n) => {
                room.file().write_all(&part[..n])?;
                all += n;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// How a document is opened.
pub enum How {
    /// With a password, if it needs one.
    New(Option<String>),
    /// It was open before it was changed, and the window shows it: only its marks are news.
    Known(PdfInfo, Vec<(f32, f32)>),
}

/// The worker thread: opens the document, then serves requests until the window drops it.
pub fn run(source: Source, how: How, rx: Receiver<Cmd>, tx: Sender<Evt>) {
    let inbox = Inbox {
        rx,
        waiting: RefCell::default(),
        gone: Cell::new(false),
    };
    let stop = || inbox.look();
    let opened = load(source).and_then(|bytes| match how {
        How::New(password) => {
            let doc = Pdf::open(bytes, password.as_deref().unwrap_or(""), &stop);
            let mut doc = doc.map_err(Failure::Pdf)?;
            // (a document stays readable when only its bookmarks or its annotations are not)
            let opened = Opened {
                info: doc.info.clone(),
                sizes: doc.sizes.clone(),
                outline: doc.outline(&stop),
                marks: doc.marks(&stop).unwrap_or_default(),
            };
            Ok((doc, Some(Evt::Opened(Ok(Box::new(opened))))))
        }
        How::Known(info, sizes) => {
            let mut doc = Pdf::known(bytes, info, sizes);
            let marks = doc.marks(&stop).map(Evt::Marks);
            Ok((doc, marks))
        }
    });
    let (doc, news) = match opened {
        Ok((doc, news)) => (doc, news),
        Err(e) => {
            let _ = tx.send(Evt::Opened(Err(e)));
            return;
        }
    };
    if news.is_some_and(|news| tx.send(news).is_err()) {
        return;
    }
    Worker {
        doc,
        inbox,
        tx,
        want: Want::default(),
        scan: None,
        texts: HashMap::new(),
        text_order: VecDeque::new(),
    }
    .serve();
}

impl Worker {
    fn idle(&self) -> bool {
        self.want.renders.is_empty()
            && self.want.tiles.is_empty()
            && self.want.texts.is_empty()
            && self.want.thumbs.is_empty()
            && self.scan.is_none()
    }

    fn serve(mut self) {
        loop {
            // Commands first, so a new `Want` cancels work nobody waits for any more.
            match self.inbox.next(self.idle()) {
                Some(Cmd::Want(w)) => self.want = w,
                Some(Cmd::Search { id, tokens, start }) => self.begin_scan(id, tokens, start),
                Some(Cmd::Shutdown) => return,
                None if self.inbox.gone.get() || !self.step() => return,
                None => {}
            }
        }
    }

    fn begin_scan(&mut self, id: u32, tokens: Vec<String>, start: usize) {
        let n = self.doc.sizes.len();
        self.scan = (!tokens.is_empty() && n > 0).then(|| {
            let start = start.min(n - 1);
            Scan {
                id,
                tokens,
                order: (start..n).chain(0..start).collect(),
                next: 0,
            }
        });
    }

    /// One unit of work (a picture, a text, a thumbnail or a page of the search); `false`
    /// when the window is gone.
    fn step(&mut self) -> bool {
        if !self.want.renders.is_empty() {
            let (page, scale) = self.want.renders.remove(0);
            return self.draw(page, scale, MAX_PAGE_PIXELS, false);
        }
        if !self.want.texts.is_empty() {
            let page = self.want.texts.remove(0);
            let text = self.text_of(page);
            return self.tx.send(Evt::Text { page, text }).is_ok();
        }
        if !self.want.tiles.is_empty() {
            let tile = self.want.tiles.remove(0);
            return self.draw_tile(tile);
        }
        if !self.want.thumbs.is_empty() {
            let (page, scale) = self.want.thumbs.remove(0);
            return self.draw(page, scale, MAX_THUMB_PIXELS, true);
        }
        self.scan_page()
    }

    /// A tile that cannot be drawn is left out: the page's picture stays under it. One that ends
    /// the library is not asked for again.
    fn draw_tile(&mut self, tile: Tile) -> bool {
        let page = tile.page;
        let Some(size) = self.doc.sizes.get(page).copied() else {
            return true;
        };
        let began = Instant::now();
        let stop = || self.inbox.given_up(began, (Kind::Tile, page));
        let at = (page, tile.scale());
        let evt = match self.doc.part(at, tile.area(size), &stop) {
            Ok(Some(img)) => Evt::Tile {
                tile,
                img: Arc::new(img),
            },
            Ok(None) | Err(Lost::Stopped) => return true,
            Err(_) => Evt::Failed { page },
        };
        self.tx.send(evt).is_ok()
    }

    fn draw(&mut self, page: usize, scale: f32, max_pixels: f32, thumb: bool) -> bool {
        let began = Instant::now();
        let kind = if thumb { Kind::Thumb } else { Kind::Render };
        let stop = || self.inbox.given_up(began, (kind, page));
        let evt = match self.doc.draw((page, scale), max_pixels, &stop) {
            Ok(Some(img)) if thumb => Evt::Thumb {
                page,
                scale,
                img: Arc::new(img),
            },
            Ok(Some(img)) => Evt::Rendered {
                page,
                scale,
                img: Arc::new(img),
            },
            // (it can be asked for again)
            Err(Lost::Stopped) => return true,
            Ok(None) | Err(_) => Evt::Failed { page },
        };
        self.tx.send(evt).is_ok()
    }

    /// The text layer of a page (cached; an unreadable page has none).
    fn text_of(&mut self, page: usize) -> Arc<PageText> {
        if let Some(t) = self.texts.get(&page) {
            return t.clone();
        }
        let words = self.doc.words(page, &|| self.inbox.look());
        let text = Arc::new(words);
        self.texts.insert(page, text.clone());
        self.text_order.push_back(page);
        while self.text_order.len() > TEXT_CAP {
            if let Some(old) = self.text_order.pop_front() {
                self.texts.remove(&old);
            }
        }
        text
    }

    fn scan_page(&mut self) -> bool {
        let Some(scan) = self.scan.as_mut() else {
            return true;
        };
        let Some(&page) = scan.order.get(scan.next) else {
            self.scan = None;
            return true;
        };
        scan.next += 1;
        let (id, tokens, finished) = (scan.id, scan.tokens.clone(), scan.next >= scan.order.len());
        let text = self.text_of(page);
        let hits = find_in_text(page, &text, &tokens);
        if finished {
            self.scan = None;
        }
        self.tx.send(Evt::Found { id, page, hits }).is_ok()
    }
}
