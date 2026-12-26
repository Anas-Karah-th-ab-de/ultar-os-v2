//! The pictures of a page. They are fetched like the page itself (the same client: guard,
//! persona, route; no cookie, no referrer), a few at a time on worker threads, decoded in
//! pure Rust within hard bounds and in a process apart ([`read`]: a picture that breaks its reader
//! is not shown, the tabs stay), scaled down to the column and kept per tab as opaque pixels
//! until the tab shows another page. An animated picture shows its first picture; vector
//! drawings (SVG) and AVIF are not shown. All tabs together keep a bounded amount of pixels:
//! a tab in the background gives its pictures up for the one being looked at and fetches
//! them again when it is shown.

use super::fetch::Client;
use super::html::Document;
use super::page::{self, Known};
use super::{Arrival, ReaderEngine};
use crate::engine::TabId;
use crate::media::Picture;
use std::collections::{BTreeMap, VecDeque};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_apart::{picture, Limits, Lost, Origin, Warm};

/// Largest picture file fetched.
pub const MAX_FILE: u64 = 6 * 1024 * 1024;
/// Longest side of a picture that is decoded.
const MAX_SIDE: u32 = 8192;
/// Most memory decoding one picture may take (one picture is decoded at a time).
const MAX_DECODE: u64 = 64 * 1024 * 1024;
/// Longest work on one picture: the others wait for it.
const MOST: Duration = Duration::from_secs(10);
/// Address space of the helper: a file, what decoding takes, the pixels, the program.
const SPACE: u64 = 384 * 1024 * 1024;
/// Widest and highest picture kept, in pixels (larger ones are scaled down).
const MAX_KEPT: (u32, u32) = (1024, 2048);
/// A picture smaller than this on a side is decoration (a counting pixel, a spacer).
const TINY: u32 = 24;
/// Pictures fetched at once.
const WORKERS: usize = 3;
/// Most bytes of pixels one tab keeps.
pub const TAB_BUDGET: usize = 48 * 1024 * 1024;
/// Most bytes of pixels all tabs keep together.
pub const ENGINE_BUDGET: usize = 96 * 1024 * 1024;

/// The program's helpers that read the pictures of pages.
pub static HELPER: Origin = Origin::new("--read-picture");

/// A picture that came: its own size and its pixels, scaled down for the page.
pub(super) struct Loaded {
    natural: (u32, u32),
    picture: Picture,
}

/// The answer for one picture file of the page load `load` of `tab`.
pub(super) struct Came {
    pub tab: TabId,
    pub load: u64,
    pub src: String,
    pub loaded: Option<Loaded>,
}

enum Entry {
    /// On its way.
    Pending,
    /// Here.
    Ready(u32, u32, Arc<Picture>),
    /// Its pixels were given up (the budget); its own size is still known.
    Dropped(u32, u32),
    /// It did not come or cannot be shown.
    Gone,
}

/// The pictures of the page one tab shows, by file.
#[derive(Default)]
pub(super) struct Pictures {
    entries: BTreeMap<String, Entry>,
    /// Bytes of pixels kept.
    bytes: usize,
    /// The page load they belong to (answers for another one are dropped).
    load: u64,
    /// Set when the tab shows another page: the workers stop.
    stop: Arc<AtomicBool>,
}

impl Drop for Pictures {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Pictures {
    /// No pictures yet, for the page load `load`.
    pub(super) fn for_load(load: u64) -> Pictures {
        Pictures {
            entries: BTreeMap::new(),
            bytes: 0,
            load,
            stop: Arc::default(),
        }
    }

    /// What is known of the file `src`.
    pub(super) fn known(&self, src: &str) -> Known {
        match self.entries.get(src) {
            Some(Entry::Ready(w, h, _) | Entry::Dropped(w, h)) => Known::Size(*w, *h),
            Some(Entry::Gone) => Known::Gone,
            Some(Entry::Pending) | None => Known::Pending,
        }
    }

    /// The pixels of `src`, when they are here.
    pub(super) fn get(&self, src: &str) -> Option<Arc<Picture>> {
        match self.entries.get(src) {
            Some(Entry::Ready(_, _, picture)) => Some(picture.clone()),
            _ => None,
        }
    }

    /// The still picture of the video `media` of `doc`, when it is here.
    pub(super) fn poster(&self, doc: &Document, media: &str) -> Option<Arc<Picture>> {
        let block = doc.blocks.iter().find(|b| b.media_src() == Some(media))?;
        self.get(block.poster()?)
    }

    /// The files of `doc` that have to be fetched (pictures and the still pictures of
    /// videos); they count as on their way from now on.
    fn wanted(&mut self, doc: &Document) -> Vec<String> {
        let mut files = Vec::new();
        for block in &doc.blocks {
            let Some(src) = block.image_src().or_else(|| block.poster()) else {
                continue;
            };
            let fetch = matches!(self.entries.get(src), None | Some(Entry::Dropped(..)));
            if fetch {
                self.entries.insert(src.to_owned(), Entry::Pending);
                files.push(src.to_owned());
            }
        }
        files
    }

    /// Keeps what came for `src`; its pixels only when `keep`.
    fn store(&mut self, src: String, loaded: Option<Loaded>, keep: bool) {
        let entry = match loaded {
            Some(l) if keep => {
                self.bytes += l.picture.xrgb.len();
                Entry::Ready(l.natural.0, l.natural.1, Arc::new(l.picture))
            }
            Some(l) => Entry::Dropped(l.natural.0, l.natural.1),
            None => Entry::Gone,
        };
        self.entries.insert(src, entry);
    }

    /// Gives all pixels up (the boxes stay).
    fn forget(&mut self) {
        for entry in self.entries.values_mut() {
            if let Entry::Ready(w, h, _) = entry {
                *entry = Entry::Dropped(*w, *h);
            }
        }
        self.bytes = 0;
    }
}

/// Fetches and decodes `files` on a few threads, for a column `max_w` pixels wide; every
/// result goes to `tell`. The threads end with the list or when `stop` is set.
fn fetch_all(
    client: &Client,
    files: Vec<String>,
    max_w: u32,
    stop: &Arc<AtomicBool>,
    tell: impl Fn(String, Option<Loaded>) + Send + Clone + 'static,
) {
    let workers = WORKERS.min(files.len());
    let queue = Arc::new(Mutex::new(VecDeque::from(files)));
    for _ in 0..workers {
        let (client, queue, stop, tell) =
            (client.clone(), queue.clone(), stop.clone(), tell.clone());
        std::thread::spawn(move || loop {
            let next = queue.lock().ok().and_then(|mut q| q.pop_front());
            let Some(src) = next.filter(|_| !stop.load(Ordering::Relaxed)) else {
                break;
            };
            let bytes = client.get_image(&src, MAX_FILE, &stop).ok();
            let loaded = bytes.and_then(|b| read(&b, max_w, &stop));
            tell(src, loaded);
        });
    }
}

/// The helper: what the program does when it was started as one. A question is the width of the
/// column (four bytes) and a file, an answer the picture's own size (two times four bytes) and
/// the picture as it is kept.
pub fn serve() -> ExitCode {
    let limits = Limits {
        question: 4 + MAX_FILE as usize,
        space: SPACE,
        time: MOST * 2,
    };
    ultar_apart::serve(&limits, |question| answer(question).unwrap_or_default())
}

fn answer(question: &[u8]) -> Option<Vec<u8>> {
    let (max_w, file) = question.split_first_chunk()?;
    let l = decode(file, u32::from_le_bytes(*max_w))?;
    let natural = [l.natural.0.to_le_bytes(), l.natural.1.to_le_bytes()].concat();
    let kept = (l.picture.width, l.picture.height, l.picture.xrgb);
    Some([natural, picture::put(Some(kept))].concat())
}

/// What the helper answered.
fn loaded(mut answer: Vec<u8>) -> Option<Loaded> {
    let side = |at: usize| Some(u32::from_le_bytes(answer.get(at..at + 4)?.try_into().ok()?));
    let natural = (side(0)?, side(4)?);
    let (width, height, xrgb) = picture::take(answer.split_off(8), 4)?;
    let picture = Picture {
        width,
        height,
        shape: (width, height),
        xrgb,
    };
    Some(Loaded { natural, picture })
}

/// As [`decode`], in a process apart, one after the other for all tabs; given up when `stop` is
/// set.
fn read(bytes: &[u8], max_w: u32, stop: &AtomicBool) -> Option<Loaded> {
    static READER: Mutex<Option<Warm>> = Mutex::new(None);
    let mut reader = READER.lock().unwrap_or_else(|e| e.into_inner());
    let reader = reader.get_or_insert_with(|| HELPER.warm());
    let question = [&max_w.to_le_bytes()[..], bytes].concat();
    let most = 8 + picture::longest(MAX_KEPT.0 as usize * MAX_KEPT.1 as usize, 4);
    match reader.ask(&question, most, MOST, &|| stop.load(Ordering::Relaxed)) {
        Ok(answer) => loaded(answer),
        // (a system that starts no second process shows the pictures all the same)
        Err(Lost::Start) => decode(bytes, max_w),
        Err(_) => None,
    }
}

/// Decodes a picture file and scales it down for a column `max_w` pixels wide. `None` for
/// what is no picture this browser shows, is too large to decode within the bounds, or is
/// decoration ([`TINY`]). Input is hostile: sizes and memory are bounded by the decoder.
fn decode(bytes: &[u8], max_w: u32) -> Option<Loaded> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODE);
    reader.limits(limits);
    let full = reader.decode().ok()?;
    let natural = (full.width(), full.height());
    if natural.0 < TINY || natural.1 < TINY {
        return None;
    }
    let kept = kept_size(natural, max_w);
    let scaled = if kept == natural {
        full
    } else {
        full.thumbnail_exact(kept.0, kept.1)
    };
    Some(Loaded {
        natural,
        picture: on_white(&scaled.into_rgba8()),
    })
}

/// The size a picture of `natural` size is kept in: no wider than the column and within
/// [`MAX_KEPT`], its shape kept.
fn kept_size((w, h): (u32, u32), max_w: u32) -> (u32, u32) {
    let max_w = max_w.clamp(1, MAX_KEPT.0);
    let k = (f64::from(max_w) / f64::from(w))
        .min(f64::from(MAX_KEPT.1) / f64::from(h))
        .min(1.0);
    let side = |v: u32| ((f64::from(v) * k).round() as u32).max(1);
    (side(w), side(h))
}

/// The pixels for the canvas: see-through parts over white (the ground of a page).
fn on_white(rgba: &image::RgbaImage) -> Picture {
    let mut xrgb = Vec::with_capacity(rgba.as_raw().len());
    for px in rgba.pixels() {
        let [r, g, b, a] = px.0;
        let a = u32::from(a);
        let over = |c: u8| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
        xrgb.extend_from_slice(&[over(b), over(g), over(r), u8::MAX]);
    }
    Picture {
        width: rgba.width(),
        height: rgba.height(),
        shape: rgba.dimensions(),
        xrgb,
    }
}

impl ReaderEngine {
    /// Starts fetching the pictures of the page `tab` shows that are not here.
    pub(super) fn start_pictures(&mut self, tab: TabId) {
        let Some(t) = self.tabs.get_mut(&tab) else {
            return;
        };
        let files = match &t.doc {
            Some(doc) => t.pictures.wanted(doc),
            None => Vec::new(),
        };
        let Some(wake) = self
            .wake_write
            .try_clone()
            .ok()
            .filter(|_| !files.is_empty())
        else {
            return;
        };
        let (w, _, s) = t.size;
        let max_w = match w {
            0 => MAX_KEPT.0,
            w => page::column_width(w, s.max(0.5)).ceil() as u32,
        };
        let (load, tx, wake) = (t.pictures.load, self.done_tx.clone(), Arc::new(wake));
        let tell = move |src, loaded| {
            let came = Came {
                tab,
                load,
                src,
                loaded,
            };
            let _ = tx.send(Arrival::Picture(came));
            let _ = rustix::io::write(&*wake, &[1]);
        };
        fetch_all(&self.client, files, max_w, &t.pictures.stop, tell);
    }

    /// A picture came (or did not). Gives the tab whose page changes with it.
    pub(super) fn picture_came(&mut self, came: Came) -> Option<TabId> {
        let mine = self.tabs.get(&came.tab)?;
        if mine.pictures.load != came.load {
            return None;
        }
        let size = came.loaded.as_ref().map_or(0, |l| l.picture.xrgb.len());
        let (shown, own) = (mine.visible, mine.pictures.bytes);
        let kept = |e: &ReaderEngine| e.tabs.values().map(|t| t.pictures.bytes).sum::<usize>();
        if shown && kept(self) + size > ENGINE_BUDGET {
            // the tab being looked at comes first: the ones in the background give up theirs
            for t in self.tabs.values_mut().filter(|t| !t.visible) {
                t.pictures.forget();
            }
        }
        let keep = own + size <= TAB_BUDGET && kept(self) + size <= ENGINE_BUDGET;
        let t = self.tabs.get_mut(&came.tab)?;
        t.pictures.store(came.src, came.loaded, keep);
        Some(came.tab)
    }

    /// The boxes of the pictures that came are fitted (the text stays as laid out, the part
    /// in view stays in place) and the tab is drawn again.
    pub(super) fn settle(&mut self, tab: TabId) {
        let Some(t) = self.tabs.get_mut(&tab) else {
            return;
        };
        let pictures = &t.pictures;
        let known = |src: &str| pictures.known(src);
        let moved = t.laid.as_mut().and_then(|l| l.settle(&known, t.scroll));
        if let (Some(scroll), Some(laid)) = (moved, &t.laid) {
            t.scroll = scroll;
            let was = t.focus.and_then(|i| t.stops.get(i)).cloned();
            t.stops = page::link_stops(laid);
            // the D-pad stays on its link: the same address, in the same box when there is one
            t.focus = was.and_then(|w| {
                let same = |s: &page::LinkStop| s.href == w.href && s.plays == w.plays;
                let exact = |s: &page::LinkStop| same(s) && s.rect.2 == w.rect.2;
                let stops = &t.stops;
                stops
                    .iter()
                    .position(exact)
                    .or_else(|| stops.iter().position(same))
            });
        }
        self.render(tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbaImage::from_pixel(w, h, image::Rgba(px))
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn a_picture_is_decoded_scaled_to_the_column_and_laid_over_white() {
        // red, half see-through: over white it is light red; blue, green, red, opaque
        let l = decode(&png(400, 200, [255, 0, 0, 128]), 100).unwrap();
        assert_eq!(l.natural, (400, 200));
        assert_eq!((l.picture.width, l.picture.height), (100, 50));
        assert_eq!(l.picture.xrgb.len(), 100 * 50 * 4);
        assert_eq!(l.picture.xrgb[..4], [127, 127, 255, 255]);
        // a small picture stays as it is
        let s = decode(&png(40, 30, [0, 0, 255, 255]), 760).unwrap();
        assert_eq!((s.picture.width, s.picture.height), (40, 30));
        assert_eq!(s.picture.xrgb[..4], [255, 0, 0, 255]);
    }

    #[test]
    fn a_picture_comes_over_from_the_helper_as_it_was_read() {
        let file = png(400, 200, [0, 0, 255, 255]);
        let question = [&100u32.to_le_bytes()[..], &file].concat();
        let l = loaded(answer(&question).unwrap()).unwrap();
        assert_eq!(l.natural, (400, 200));
        assert_eq!((l.picture.width, l.picture.height), (100, 50));
        assert_eq!(l.picture.xrgb, decode(&file, 100).unwrap().picture.xrgb);
        assert!(answer(b"abc").is_none() && answer(&question[..40]).is_none());
        assert!(loaded(Vec::new()).is_none() && loaded(vec![1; 15]).is_none());
    }

    #[test]
    fn what_is_no_picture_or_too_small_is_not_shown() {
        assert!(decode(b"<html>not a picture</html>", 760).is_none());
        assert!(decode(&[], 760).is_none());
        assert!(decode(&png(1, 1, [0, 0, 0, 0]), 760).is_none(), "a pixel");
        let cut = png(64, 64, [1, 2, 3, 255]);
        assert!(decode(&cut[..cut.len() / 2], 760).is_none(), "half a file");
        assert_eq!(kept_size((4000, 3000), 760), (760, 570));
        assert_eq!(kept_size((1000, 20000), 760), (102, 2048), "a long strip");
        assert_eq!(kept_size((3000, 2000), 5000), (1024, 683), "never wider");
    }

    #[test]
    fn pixels_are_given_up_and_asked_for_again() {
        let doc = super::super::html::read(
            "<img src='/a.png'><video src='/v.mp4' poster='/p.jpg'></video>",
            "https://h.org/",
        );
        let mut p = Pictures::for_load(1);
        let files = p.wanted(&doc);
        assert_eq!(files, ["https://h.org/a.png", "https://h.org/p.jpg"]);
        assert!(p.wanted(&doc).is_empty(), "on their way already");
        assert_eq!(p.known(&files[0]), Known::Pending);
        let a = decode(&png(64, 32, [9, 9, 9, 255]), 760);
        p.store(files[0].clone(), a, true);
        p.store(files[1].clone(), None, true);
        assert_eq!(p.known(&files[0]), Known::Size(64, 32));
        assert_eq!(p.known(&files[1]), Known::Gone);
        assert_eq!(p.bytes, 64 * 32 * 4);
        assert!(p.poster(&doc, "https://h.org/v.mp4").is_none());
        p.forget();
        assert_eq!(p.bytes, 0);
        assert!(p.get(&files[0]).is_none());
        assert_eq!(p.known(&files[0]), Known::Size(64, 32), "the box stays");
        assert_eq!(p.wanted(&doc), [files[0].clone()], "fetched again");
    }
}
