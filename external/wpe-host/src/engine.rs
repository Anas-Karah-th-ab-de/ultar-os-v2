//! What the host needs from a page engine. WebKit is behind it in the real host ([`crate::wpe`]);
//! the tests put a stand-in there, so the whole host runs against the browser without WebKit.

use crate::input::Key;
use std::path::Path;
use ultar_web::engine::page_ui::{EditCommand, PageAnswer};
use ultar_web::engine::{Filter, PointerInput, TabId};

/// What the engine reports (read with [`Engine::next`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Happened {
    /// The browser socket can be read (or was closed).
    Socket,
    /// The list against ads and trackers is at work now, or it is not ([`Engine::filter`]).
    Filter(Filter),
    /// The tab shows another address.
    Navigated {
        /// Tab.
        tab: TabId,
        /// The address.
        url: String,
        /// History behind.
        can_back: bool,
        /// History ahead.
        can_forward: bool,
    },
    /// The page title changed.
    Title {
        /// Tab.
        tab: TabId,
        /// The title.
        title: String,
    },
    /// Loading started, went on or ended.
    Progress {
        /// Tab.
        tab: TabId,
        /// Still loading.
        loading: bool,
        /// Share loaded.
        progress: f32,
    },
    /// Whether the page came over a verified encrypted connection.
    Security {
        /// Tab.
        tab: TabId,
        /// Verified.
        secure: bool,
    },
    /// A rendered picture waits ([`Engine::picture`]); the engine renders no further one for
    /// the tab until [`Engine::picture_done`].
    Frame {
        /// Tab.
        tab: TabId,
    },
    /// A page asks for a right (kind: wire code of `PermissionKind`).
    Permission {
        /// Tab.
        tab: TabId,
        /// The engine's number of the request.
        request: u32,
        /// What it asks for.
        kind: u8,
        /// Host of the page.
        host: String,
    },
    /// A download waits for its file name ([`Engine::download_to`]).
    DownloadAsked {
        /// The engine's number of the download.
        id: u32,
        /// Where it comes from.
        url: String,
        /// The name the page suggests (not trusted).
        name: String,
    },
    /// A download went on.
    DownloadProgress {
        /// Download.
        id: u32,
        /// Bytes so far.
        received: u64,
        /// Bytes expected, 0 when unknown.
        total: u64,
    },
    /// A download ended.
    DownloadFinished {
        /// Download.
        id: u32,
        /// Complete.
        ok: bool,
    },
    /// A page wants another tab.
    NewTab {
        /// The tab that asks.
        opener: TabId,
        /// The address.
        url: String,
    },
    /// The page process of a tab ended on its own.
    Crashed {
        /// Tab.
        tab: TabId,
    },
    /// A text field of the page got or lost the keyboard.
    TextField {
        /// Tab.
        tab: TabId,
        /// The kind of the field that has it (a code the browser knows), `None` for none.
        field: Option<u8>,
    },
    /// What a page asks the person, or its context menu (`EngineEvent::PageAsk`,
    /// `EngineEvent::PageContext`, OFFEN-PLAN 2.10b): passed to the browser as it is.
    Page(ultar_web::engine::EngineEvent),
}

/// A rendered picture: BGRA rows (what the browser shows). The pixels may lie in memory another
/// process can still write (WebKit's page process), so they are only ever copied out, row by
/// row – never borrowed.
pub trait Picture {
    /// Width in pixels.
    fn width(&self) -> u32;
    /// Height in pixels.
    fn height(&self) -> u32;
    /// Copies the first `row.len()` bytes of row `y` out; `false` when the picture has no such
    /// row or its rows are shorter.
    fn copy_row(&self, y: u32, row: &mut [u8]) -> bool;
}

/// A page engine with tabs.
pub trait Engine {
    /// The waiting picture of a tab; it may keep the engine borrowed while it is read.
    type Picture<'a>: Picture
    where
        Self: 'a;
    /// Lets the engine work; waits for something to do when `may_block`.
    fn iterate(&mut self, may_block: bool);
    /// The next thing that happened.
    fn next(&mut self) -> Option<Happened>;
    /// Makes a tab; `false` when the engine refused.
    fn create_tab(&mut self, tab: TabId, private: bool) -> bool;
    /// Makes a tab for one address in the home network, with a session of its own and the gate
    /// on 127.0.0.1:`gate` as its only way out; `false` when the engine refused.
    fn create_home_tab(&mut self, tab: TabId, gate: u16) -> bool;
    /// Closes a tab.
    fn close_tab(&mut self, tab: TabId);
    /// Loads an address.
    fn load(&mut self, tab: TabId, address: &str);
    /// History back.
    fn back(&mut self, tab: TabId);
    /// History forward.
    fn forward(&mut self, tab: TabId);
    /// Loads the page again.
    fn reload(&mut self, tab: TabId);
    /// Stops loading.
    fn stop(&mut self, tab: TabId);
    /// Page size in device pixels and the scale of the screen.
    fn resize(&mut self, tab: TabId, width: u32, height: u32, scale: f32);
    /// Shows or hides the tab.
    fn visible(&mut self, tab: TabId, visible: bool);
    /// Pointer input.
    fn pointer(&mut self, tab: TabId, input: PointerInput);
    /// Key input.
    fn key(&mut self, tab: TabId, key: Key);
    /// Whether the list against ads and trackers is at work.
    fn filter(&self) -> Filter;
    /// Content filter on or off.
    fn protection(&mut self, tab: TabId, on: bool);
    /// The zoom of the tab's page in percent.
    fn zoom(&mut self, tab: TabId, percent: u16);
    /// The waiting picture of the tab.
    fn picture(&mut self, tab: TabId) -> Option<Self::Picture<'_>>;
    /// The browser has the picture (or does not want it): the engine may render the next.
    fn picture_done(&mut self, tab: TabId);
    /// Answers a permission request.
    fn answer_permission(&mut self, request: u32, allow: bool);
    /// Names the file of a download; `None` refuses it.
    fn download_to(&mut self, id: u32, path: Option<&Path>);
    /// Cancels a download.
    fn cancel_download(&mut self, id: u32);
    /// Answers a page's question (dialog, `<select>`, file field).
    fn answer_page(&mut self, request: u32, answer: &PageAnswer);
    /// An editing command for the tab's focused field or selection.
    fn edit(&mut self, tab: TabId, command: EditCommand);
    /// Puts a text into the tab's focused field as a paste does.
    fn insert(&mut self, tab: TabId, text: &str);
    /// Downloads an address of the tab's page (the context menu's "save picture"); it is
    /// reported like every download.
    fn download(&mut self, tab: TabId, url: &str);
}
