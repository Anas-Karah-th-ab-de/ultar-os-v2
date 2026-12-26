//! The document away from the window (N-142, finding f2). A PDF comes from anywhere, and the
//! library that reads it may break off, take all memory or never end. In the shipped program
//! nothing can catch that, so no byte of a document is read in the window's process: the program
//! starts itself once more as a helper without rights (`ultar-apart`), and [`Pdf`] stands for the
//! document there. A question the helper does not survive has no answer; the next one
//! gets a new helper that opens the document again. What the person changed is safe in the
//! window all the time: a change is computed by a helper of its own ([`change`]) and counts only
//! once it is there whole.

use crate::library::Passage;
use crate::text::PageText;
use crate::wire::{pixels, Ask, Bytes, Head, Memory, Server, Work, Written};
use crate::worker::MAX_FILE;
use serde::de::DeserializeOwned;
use std::collections::BTreeSet;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use ultar_apart::{Helper, Kept, Limits, Lost, Room, Shared};
use ultar_office::pdf::{OpenError, OutlineItem, PageImage, PdfInfo};
use ultar_office::pdfedit::{EditError, PageMarks};

/// The argument by which the program knows that it is the helper.
pub const FLAG: &str = "--read-pdf";
/// Address space of the helper: the largest document, the same again as a new file, and pages. (In
/// the app's cell it is less: three quarters of what the app may take.)
const SPACE: u64 = 2 << 30;
/// Longest question (a change may hold the words of many scanned pages) and answer; a picture for
/// a printer has 40 million pixels at most.
const MOST_ASKED: usize = 64 << 20;
const MOST_TOLD: usize = 64 << 20;
const MOST_DRAWN: usize = 128 << 20;
/// Most bytes a change adds to the end of a document, besides eight for each of the question
/// (the words it puts there).
const MOST_ADDED: u64 = 64 << 20;

/// Longest work of the library on one question.
#[derive(Clone, Copy, Debug)]
pub struct Times {
    /// Opening a document (a large damaged one is searched through whole).
    pub opening: Duration,
    /// Its bookmarks, or one page: a picture, the words.
    pub page: Duration,
    /// A change: hundreds of pages may be blacked out at once.
    pub change: Duration,
}

impl Times {
    /// The program's.
    pub const USUAL: Times = Times {
        opening: Duration::from_secs(60),
        page: Duration::from_secs(20),
        change: Duration::from_secs(300),
    };
}

static PROGRAM: OnceLock<(PathBuf, Times)> = OnceLock::new();

/// From now on documents are read by helpers of `program`, which calls [`serve`] when it is
/// started with [`FLAG`]; without this they are read where they are asked for (tests).
pub fn read_apart(program: PathBuf, times: Times) {
    let _ = PROGRAM.set((program, times));
}

fn times() -> Times {
    PROGRAM.get().map_or(Times::USUAL, |set| set.1)
}

/// So long a page is worked on that nobody waits for any more. (To give it up at once is no gain
/// for most of them: a new library has to open the document again.)
pub(crate) fn patience() -> Duration {
    times().page / 6
}

impl Memory for Shared {
    fn whole(&self, long: u64) -> Option<Bytes> {
        self.question(long).map(Arc::new)
    }

    fn out(&mut self) -> &mut dyn Write {
        &mut self.answer
    }
}

/// The helper: what the program does when it was started with [`FLAG`].
pub fn serve() -> ExitCode {
    let limits = Limits {
        question: MOST_ASKED,
        space: SPACE,
        time: Times::USUAL.change + Duration::from_secs(5),
    };
    let mut server = Server::default();
    ultar_apart::serve_sharing(&limits, |shared, question| server.reply(shared, question))
}

/// The document and new bytes in this process.
struct Here<'a>(&'a Bytes, Vec<u8>);

impl Memory for Here<'_> {
    fn whole(&self, _: u64) -> Option<Bytes> {
        Some(Arc::clone(self.0))
    }

    fn out(&mut self) -> &mut dyn Write {
        &mut self.1
    }
}

/// Where the PDF library works.
enum Library {
    Apart(Helper),
    Here(Server),
}

impl Library {
    /// Starts one for `bytes`; new bytes go into `out`.
    fn start(bytes: &Kept, out: Option<&Room>) -> Library {
        let apart = PROGRAM.get().map(|(program, _)| {
            let file = bytes.file().ok_or(Lost::Start)?;
            Helper::sharing(program, FLAG, Some(file), out.map(Room::file))
        });
        match apart {
            Some(Ok(helper)) => return Library::Apart(helper),
            // (a system that starts no second process reads documents all the same)
            Some(Err(_)) => eprintln!("ultar-pdf: no process apart, the window reads the document"),
            None => {}
        }
        Library::Here(Server::default())
    }

    /// The answer of at most `most` bytes, and new bytes when they were written here.
    fn ask(
        &mut self,
        bytes: &Bytes,
        question: &[u8],
        (most, time): (usize, Duration),
        stop: &dyn Fn() -> bool,
    ) -> Result<(Vec<u8>, Vec<u8>), Lost> {
        match self {
            Library::Apart(helper) => {
                let answer = helper.ask(question, most, time, stop)?;
                Ok((answer, Vec::new()))
            }
            Library::Here(server) => {
                let mut here = Here(bytes, Vec::new());
                let work = AssertUnwindSafe(|| server.reply(&mut here, question));
                let answer = catch_unwind(work).map_err(|_| Lost::Broken)?;
                Ok((answer, here.1))
            }
        }
    }
}

/// An open document. Whatever happens to the library while it answers, this stays.
pub struct Pdf {
    bytes: Bytes,
    password: String,
    /// `None`: the last question ended it.
    library: Option<Library>,
    /// The pages it could not be asked to draw without ending: nothing about them is asked again.
    lost: BTreeSet<usize>,
    pub info: PdfInfo,
    /// The size of each page in points.
    pub sizes: Vec<(f32, f32)>,
}

impl Pdf {
    /// Opens the document `bytes` with `password` (empty: without one) while `stop` says no.
    pub fn open(bytes: Bytes, password: &str, stop: &dyn Fn() -> bool) -> Result<Pdf, OpenError> {
        let (library, head) = begin(&bytes, password, stop)?;
        let Head { mut info, sizes } = head;
        // (what the window counts on)
        info.pages = sizes.len();
        Ok(Pdf {
            password: password.to_owned(),
            library: Some(library),
            ..Pdf::known(bytes, info, sizes)
        })
    }

    /// The document `bytes` after a change: what it says of itself stays, and it is opened with the
    /// first question. So it is there even when the library cannot open it any more.
    pub fn known(bytes: Bytes, info: PdfInfo, sizes: Vec<(f32, f32)>) -> Pdf {
        Pdf {
            bytes,
            password: String::new(),
            library: None,
            lost: BTreeSet::new(),
            info,
            sizes,
        }
    }

    /// The answer to `ask`; an error: it ended the library.
    fn raw(
        &mut self,
        ask: &Ask,
        bounds: (usize, Duration),
        stop: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, Lost> {
        let page = ask.page();
        if page.is_some_and(|(page, _)| self.lost.contains(&page)) {
            return Err(Lost::Broken);
        }
        let mut library = match self.library.take() {
            Some(library) => library,
            None => {
                begin(&self.bytes, &self.password, stop)
                    .map_err(|_| Lost::Broken)?
                    .0
            }
        };
        let answer = library.ask(&self.bytes, &ask.sent()?, bounds, stop);
        match (&answer, page) {
            (Ok(_), _) => self.library = Some(library),
            (Err(Lost::Broken | Lost::Slow), Some((page, true))) => {
                self.lost.insert(page);
            }
            _ => {}
        }
        Ok(answer?.0)
    }

    fn told<T: DeserializeOwned>(
        &mut self,
        ask: &Ask,
        time: Duration,
        stop: &dyn Fn() -> bool,
    ) -> Option<T> {
        let answer = self.raw(ask, (MOST_TOLD, time), stop).ok()?;
        postcard::from_bytes(&answer).ok()
    }

    /// The bookmarks; none when they cannot be read.
    pub fn outline(&mut self, stop: &dyn Fn() -> bool) -> Vec<OutlineItem> {
        let all: Option<Vec<OutlineItem>> = self.told(&Ask::Outline, times().page, stop);
        let mut all = all.unwrap_or_default();
        all.retain(|o| o.page < self.sizes.len());
        all
    }

    /// The form fields, notes and other annotations; `None`: they cannot be read.
    pub fn marks(&mut self, stop: &dyn Fn() -> bool) -> Option<PageMarks> {
        let mut all: PageMarks = self.told(&Ask::Marks, times().opening, stop)?;
        let there = |page: usize| page < self.sizes.len();
        all.fields.retain(|f| there(f.page));
        all.notes.retain(|n| there(n.page));
        all.highlights.retain(|h| there(h.page));
        all.pieces.retain(|p| there(p.page));
        all.signatures.retain(|s| there(s.page));
        Some(all)
    }

    /// The picture `ask` asks for; `Ok(None)`: there is none. An error: it ended the library.
    fn picture(
        &mut self,
        ask: &Ask,
        depth: usize,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<(u32, u32, Vec<u8>)>, Lost> {
        let answer = self.raw(ask, (MOST_DRAWN, times().page), stop)?;
        Ok(pixels(answer, depth))
    }

    /// `page` at `scale`, of at most `most` pixels ([`ultar_office::pdf::PdfDoc::render_limited`]).
    pub fn draw(
        &mut self,
        (page, scale): (usize, f32),
        most: f32,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<PageImage>, Lost> {
        let ask = Ask::Draw { page, scale, most };
        let drawn = self.picture(&ask, 4, stop)?;
        Ok(drawn.map(|(w, h, rgba)| PageImage { w, h, rgba }))
    }

    /// The part `area` of it ([`ultar_office::pdf::PdfDoc::render_part`]).
    pub fn part(
        &mut self,
        (page, scale): (usize, f32),
        area: (u32, u32, u32, u32),
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<PageImage>, Lost> {
        let ask = Ask::Part { page, scale, area };
        let drawn = self.picture(&ask, 4, stop)?;
        Ok(drawn.map(|(w, h, rgba)| PageImage { w, h, rgba }))
    }

    /// `page` for a printer or the text recognition: its size in pixels and its lines
    /// ([`ultar_office::pdf::PdfDoc::render_print`]).
    pub fn print(&mut self, page: usize, dpi: u32, color: bool) -> Option<(u32, u32, Vec<u8>)> {
        let ask = Ask::Print { page, dpi, color };
        let drawn = self.picture(&ask, if color { 3 } else { 1 }, &|| false);
        drawn.ok().flatten()
    }

    /// The words of `page` with their places; none when they cannot be read.
    pub fn words(&mut self, page: usize, stop: &dyn Fn() -> bool) -> PageText {
        let words: Option<PageText> = self.told(&Ask::Words { page }, times().page, stop);
        words.filter(PageText::is_whole).unwrap_or_default()
    }

    /// The text of `page` in lines; none when it cannot be read.
    pub fn text(&mut self, page: usize) -> String {
        let text = self.told(&Ask::Text { page }, times().page, &|| false);
        text.unwrap_or_default()
    }
}

/// A library that has the document `bytes` open, and what that says of itself.
fn begin(
    bytes: &Bytes,
    password: &str,
    stop: &dyn Fn() -> bool,
) -> Result<(Library, Head), OpenError> {
    let bad = OpenError::Damaged;
    let ask = Ask::Open {
        long: bytes.len() as u64,
        password: password.to_owned(),
    };
    let ask = ask.sent().map_err(|_| bad)?;
    let mut library = Library::start(bytes, None);
    let answer = library.ask(bytes, &ask, (MOST_TOLD, times().opening), stop);
    let (answer, _) = answer.map_err(|_| bad)?;
    let head: Result<Head, OpenError> = postcard::from_bytes(&answer).map_err(|_| bad)?;
    Ok((library, head?))
}

/// The passages of a document of another kind ([`crate::library`]); none when it cannot be read.
pub(crate) fn passages(bytes: &Bytes, kind: &str) -> Vec<Passage> {
    let (long, kind) = (bytes.len() as u64, kind.to_owned());
    let bounds = (MOST_TOLD, times().opening);
    let told = || {
        let ask = Ask::Passages { long, kind }.sent().ok()?;
        let answer = Library::start(bytes, None).ask(bytes, &ask, bounds, &|| false);
        postcard::from_bytes(&answer.ok()?.0).ok()
    };
    told().unwrap_or_default()
}

/// The document after a change.
pub(crate) struct Made {
    pub bytes: Bytes,
    /// Where the empty room for a signature is.
    pub hole: Option<(usize, usize)>,
}

/// Computes `work` over the document `bytes`; a change the library does not survive is one that
/// cannot be made.
pub(crate) fn change(bytes: &Bytes, work: Work) -> Result<Made, EditError> {
    let bad = EditError::Unreadable;
    let appends = work.appends();
    let long = bytes.len() as u64;
    let ask = Ask::Change { long, work }.sent().map_err(|_| bad)?;
    // The room has its size before the library starts, and it does not grow: whatever a document
    // does to the library, it cannot write the memory full.
    let added = MOST_ADDED + 8 * ask.len() as u64;
    let most = if appends { long + added } else { MAX_FILE };
    let room = Room::new(most.min(MAX_FILE)).ok();
    let mut library = Library::start(bytes, room.as_ref());
    let answer = library.ask(bytes, &ask, (MOST_TOLD, times().change), &|| false);
    let (answer, here) = answer.map_err(|_| bad)?;
    let written: Result<Written, EditError> = postcard::from_bytes(&answer).map_err(|_| bad)?;
    let Written { long, hole } = written?;
    let new = match (library, room) {
        (Library::Apart(helper), Some(room)) => {
            drop(helper);
            let long = usize::try_from(long).map_err(|_| bad)?;
            room.keep(long).map_err(|_| bad)?
        }
        _ => Kept::whole(&[&here]),
    };
    if new.is_empty() || (appends && !new.starts_with(bytes)) {
        return Err(bad);
    }
    let bytes = Arc::new(new);
    Ok(Made { bytes, hole })
}
