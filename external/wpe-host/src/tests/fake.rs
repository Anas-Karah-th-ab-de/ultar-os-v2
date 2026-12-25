//! The stand-in for WebKit: remembers what the host asked of it and reports what a test puts
//! in.

use crate::engine::{Engine, Happened, Picture};
use crate::input::Key;
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use ultar_web::engine::page_ui::{EditCommand, PageAnswer};
use ultar_web::engine::{Filter, PointerInput, TabId};

/// A rendered picture as WebKit hands it over: rows `stride` bytes apart.
#[derive(Debug, Clone, Default)]
pub struct Shot {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub stride: usize,
}

impl Shot {
    /// A picture with every pixel byte `value`; the bytes between the rows are `0xee`.
    pub fn plain(width: u32, height: u32, stride: usize, value: u8) -> Shot {
        let mut pixels = vec![0xee; stride * height as usize];
        for row in pixels.chunks_mut(stride.max(1)) {
            let end = (width as usize * 4).min(row.len());
            row[..end].fill(value);
        }
        Shot {
            pixels,
            width,
            height,
            stride,
        }
    }
}

impl Picture for Shot {
    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }

    fn copy_row(&self, y: u32, row: &mut [u8]) -> bool {
        let start = y as usize * self.stride;
        match self.pixels.get(start..start + row.len()) {
            Some(from) if y < self.height && row.len() <= self.stride => {
                row.copy_from_slice(from);
                true
            }
            _ => false,
        }
    }
}

/// What a test puts in and reads out; shared with the stand-in, which may run in the host's
/// thread.
#[derive(Default)]
pub struct Script {
    /// What the engine reports next.
    pub happened: VecDeque<Happened>,
    /// What the host asked of the engine, in order.
    pub calls: Vec<String>,
    /// The rendered picture of each tab.
    pub pictures: BTreeMap<u32, Shot>,
    /// The engine refuses new tabs.
    pub refuse_tabs: bool,
    /// A `load` is answered like a page: address, title, one picture.
    pub pages: bool,
    /// What the engine says of its list against ads and trackers.
    pub filter: Filter,
}

/// The stand-in engine.
pub struct Fake {
    script: Arc<Mutex<Script>>,
    /// `iterate` looks for the browser on its own (a host that runs in its own thread).
    watches: bool,
}

impl Fake {
    pub fn new(script: Arc<Mutex<Script>>, watches: bool) -> Fake {
        Fake { script, watches }
    }

    fn script(&self) -> MutexGuard<'_, Script> {
        self.script.lock().unwrap()
    }

    fn call(&self, call: String) {
        self.script().calls.push(call);
    }
}

impl Engine for Fake {
    type Picture<'a> = Shot;

    fn iterate(&mut self, may_block: bool) {
        if self.watches && may_block {
            std::thread::sleep(Duration::from_millis(1));
            self.script().happened.push_back(Happened::Socket);
        }
    }

    fn next(&mut self) -> Option<Happened> {
        self.script().happened.pop_front()
    }

    fn create_tab(&mut self, tab: TabId, private: bool) -> bool {
        self.call(format!("create {} {private}", tab.0));
        !self.script().refuse_tabs
    }

    fn create_home_tab(&mut self, tab: TabId, gate: u16) -> bool {
        self.call(format!("home {} {gate}", tab.0));
        !self.script().refuse_tabs
    }

    fn close_tab(&mut self, tab: TabId) {
        self.call(format!("close {}", tab.0));
    }

    fn load(&mut self, tab: TabId, address: &str) {
        let mut script = self.script();
        script.calls.push(format!("load {} {address}", tab.0));
        if script.pages {
            script.happened.push_back(Happened::Navigated {
                tab,
                url: address.into(),
                can_back: false,
                can_forward: false,
            });
            let title = format!("Page {address}");
            script.happened.push_back(Happened::Title { tab, title });
            script.pictures.insert(tab.0, Shot::plain(3, 2, 16, 0x5a));
            script.happened.push_back(Happened::Frame { tab });
        }
    }

    fn back(&mut self, tab: TabId) {
        self.call(format!("back {}", tab.0));
    }

    fn forward(&mut self, tab: TabId) {
        self.call(format!("forward {}", tab.0));
    }

    fn reload(&mut self, tab: TabId) {
        self.call(format!("reload {}", tab.0));
    }

    fn stop(&mut self, tab: TabId) {
        self.call(format!("stop {}", tab.0));
    }

    fn resize(&mut self, tab: TabId, width: u32, height: u32, scale: f32) {
        self.call(format!("resize {} {width}x{height} {scale}", tab.0));
    }

    fn visible(&mut self, tab: TabId, visible: bool) {
        self.call(format!("visible {} {visible}", tab.0));
    }

    fn pointer(&mut self, tab: TabId, input: PointerInput) {
        self.call(format!("pointer {} {input:?}", tab.0));
    }

    fn key(&mut self, tab: TabId, key: Key) {
        let Key {
            pressed,
            keycode,
            keyval,
            ..
        } = key;
        self.call(format!("key {} {keycode} {keyval:x} {pressed}", tab.0));
    }

    fn filter(&self) -> Filter {
        self.script().filter
    }

    fn protection(&mut self, tab: TabId, on: bool) {
        self.call(format!("protection {} {on}", tab.0));
    }

    fn zoom(&mut self, tab: TabId, percent: u16) {
        self.call(format!("zoom {} {percent}", tab.0));
    }

    fn picture(&mut self, tab: TabId) -> Option<Shot> {
        self.script().pictures.get(&tab.0).cloned()
    }

    fn picture_done(&mut self, tab: TabId) {
        self.call(format!("picture_done {}", tab.0));
    }

    fn answer_permission(&mut self, request: u32, allow: bool) {
        self.call(format!("answer {request} {allow}"));
    }

    fn download_to(&mut self, id: u32, path: Option<&Path>) {
        let path = path.map_or("-".to_string(), |p| p.display().to_string());
        self.call(format!("download {id} {path}"));
    }

    fn cancel_download(&mut self, id: u32) {
        self.call(format!("cancel {id}"));
    }

    fn answer_page(&mut self, request: u32, answer: &PageAnswer) {
        self.call(format!("page {request} {answer:?}"));
    }

    fn edit(&mut self, tab: TabId, command: EditCommand) {
        self.call(format!("edit {} {command:?}", tab.0));
    }

    fn insert(&mut self, tab: TabId, text: &str) {
        self.call(format!("insert {} {text:?}", tab.0));
    }

    fn download(&mut self, tab: TabId, url: &str) {
        self.call(format!("download {} {url}", tab.0));
    }
}
