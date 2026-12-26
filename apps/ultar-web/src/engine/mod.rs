//! The engine interface: the browser core talks to a web engine only through [`WebEngine`].
//! Engines: [`remote::RemoteEngine`] (WPE WebKit in its own process, the only full engine since
//! Servo was given up on 21.12.2026),
//! [`offline::OfflineEngine`] (no engine installed: the window works, pages fail) and
//! [`test_engine::TestEngine`] (headless tests).

pub mod certificate;
pub mod choice;
pub mod offline;
pub mod page_ui;
pub mod reader;
pub mod remote;
pub mod test_engine;

use std::fmt;
use std::os::fd::BorrowedFd;
use std::time::Duration;

/// A tab of the engine (one web view).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct TabId(pub u32);

/// A pending permission request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RequestId(pub u32);

/// A download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DownloadId(pub u32);

/// What a site may ask for (DESKTOP-SPEC §8 "Apps": the rights of a page).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PermissionKind {
    /// The camera.
    Camera,
    /// The microphone.
    Microphone,
    /// The location.
    Location,
    /// Showing notifications.
    Notifications,
}

impl PermissionKind {
    /// Every kind, in the order of the page panel.
    pub const ALL: [PermissionKind; 4] = [
        PermissionKind::Camera,
        PermissionKind::Microphone,
        PermissionKind::Location,
        PermissionKind::Notifications,
    ];

    /// Wire and file code.
    pub fn code(self) -> u8 {
        match self {
            PermissionKind::Camera => 1,
            PermissionKind::Microphone => 2,
            PermissionKind::Location => 3,
            PermissionKind::Notifications => 4,
        }
    }

    /// The kind with wire code `code`.
    pub fn from_code(code: u8) -> Option<PermissionKind> {
        PermissionKind::ALL.into_iter().find(|k| k.code() == code)
    }

    /// Catalog key of its name.
    pub fn key(self) -> &'static str {
        match self {
            PermissionKind::Camera => "web.perm.camera",
            PermissionKind::Microphone => "web.perm.microphone",
            PermissionKind::Location => "web.perm.location",
            PermissionKind::Notifications => "web.perm.notifications",
        }
    }
}

/// Whether the engine blocks ads and trackers. It needs a list of them for that
/// (`share/ultar-web/filter.json` of its bundle), and a bundle can come without one: until
/// 25.12.2026 the window said "Tracking protection: on" all the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    /// No list, or one the engine cannot use: nothing is blocked.
    #[default]
    Missing,
    /// It translates the list (the first start with a new one): nothing is blocked yet.
    Preparing,
    /// The list is at work in every tab with the protection on.
    Active,
}

impl Filter {
    /// Wire code (the same as `uw_filter` of the engine's C layer).
    pub fn code(self) -> u8 {
        self as u8
    }

    /// The state with wire code `code`.
    pub fn from_code(code: u8) -> Option<Filter> {
        let all = [Filter::Missing, Filter::Preparing, Filter::Active];
        all.into_iter().find(|f| f.code() == code)
    }
}

/// Pointer input for a page, in device pixels of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerInput {
    /// The pointer moved.
    Move {
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
    },
    /// A button went down (1 primary, 2 middle, 3 secondary).
    Down {
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
        /// Button.
        button: u8,
    },
    /// A button went up.
    Up {
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
        /// Button.
        button: u8,
    },
    /// The wheel turned (pixels, positive = down / towards the end).
    Scroll {
        /// Horizontal position.
        x: f32,
        /// Vertical position.
        y: f32,
        /// Horizontal amount.
        dx: f32,
        /// Vertical amount.
        dy: f32,
    },
}

/// A key for a page: the Linux key code, the character it produces (0 for none) and the
/// modifiers (bits: 1 Shift, 2 Ctrl, 4 Alt, 8 Super).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyInput {
    /// Linux key code (evdev).
    pub code: u16,
    /// Unicode scalar the key produces, 0 for none.
    pub character: u32,
    /// Modifier bits.
    pub modifiers: u8,
    /// `true` for press, `false` for release.
    pub pressed: bool,
}

/// The newest pixels of a tab (BGRX/BGRA, `stride` bytes per row).
#[derive(Debug, Clone, Copy)]
pub struct FrameView<'a> {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Bytes per row.
    pub stride: usize,
    /// The rows.
    pub pixels: &'a [u8],
}

/// A changed part of a frame, device pixels `[x0, y0, x1, y1)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameDamage {
    /// Left edge.
    pub x0: u32,
    /// Top edge.
    pub y0: u32,
    /// Right edge (exclusive).
    pub x1: u32,
    /// Bottom edge (exclusive).
    pub y1: u32,
}

/// What an engine reports.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    /// The tab shows another address (also after back/forward).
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
        /// The title (may be empty).
        title: String,
    },
    /// Loading started, progressed or ended.
    Progress {
        /// Tab.
        tab: TabId,
        /// `true` while loading.
        loading: bool,
        /// Share loaded, 0..1.
        progress: f32,
    },
    /// The connection state of the page (TLS without errors).
    Security {
        /// Tab.
        tab: TabId,
        /// `true` for a verified encrypted connection.
        secure: bool,
    },
    /// The engine did not load an address: it does not take the certificate of its site. The tab
    /// shows what it showed before.
    BadCertificate {
        /// Tab.
        tab: TabId,
        /// The address.
        url: String,
        /// What is wrong with it.
        certificate: certificate::BadCertificate,
    },
    /// New pixels; read them with [`WebEngine::frame`].
    Frame {
        /// Tab.
        tab: TabId,
        /// What changed.
        damage: FrameDamage,
    },
    /// The page asks for a right; answer with [`WebEngine::answer_permission`].
    Permission {
        /// Tab.
        tab: TabId,
        /// Request.
        request: RequestId,
        /// Host of the page that asks.
        host: String,
        /// What it asks for.
        kind: PermissionKind,
    },
    /// The engine's list against ads and trackers is at work now, or it is not (see [`Filter`]).
    Filter(Filter),
    /// Requests and elements were blocked by tracking protection (running count of the page).
    Blocked {
        /// Tab.
        tab: TabId,
        /// Blocked on the current page so far.
        count: u32,
    },
    /// A download started (the engine writes into the downloads folder only).
    DownloadStarted {
        /// Download.
        download: DownloadId,
        /// Source address.
        url: String,
        /// File name the engine chose (already made safe by the engine host).
        name: String,
    },
    /// Download progress.
    DownloadProgress {
        /// Download.
        download: DownloadId,
        /// Bytes received.
        received: u64,
        /// Size, 0 when unknown.
        total: u64,
    },
    /// A download ended.
    DownloadFinished {
        /// Download.
        download: DownloadId,
        /// `true` when complete.
        ok: bool,
    },
    /// The page wants a new tab (link with a target, `window.open` after a click).
    NewTab {
        /// The tab that asked.
        opener: TabId,
        /// The address.
        url: String,
    },
    /// The page process of a tab ended unexpectedly.
    Crashed {
        /// Tab.
        tab: TabId,
    },
    /// A text field of the page got or lost the keyboard focus (the on-screen keyboard
    /// follows it, see `app/text.rs`).
    TextField {
        /// Tab.
        tab: TabId,
        /// Kind of the focused field (a code below [`TEXT_FIELD_KINDS`]), `None` when no
        /// field of the page has the focus.
        field: Option<u8>,
    },
    /// The page asks the person something (OFFEN-PLAN 2.10b): answer with
    /// [`WebEngine::answer_page`].
    PageAsk {
        /// Tab.
        tab: TabId,
        /// Request (counted apart from permission requests).
        request: RequestId,
        /// What.
        ask: page_ui::PageAsk,
    },
    /// The person sent a form off, and a field of it is not filled in as the page wants it: the
    /// field has the keyboard now, the window says what it lacks (OFFEN-PLAN 2.26).
    FormFault {
        /// Tab.
        tab: TabId,
        /// What.
        fault: page_ui::FormFault,
    },
    /// The page's context menu is asked for (secondary click, menu key).
    PageContext(page_ui::PageContext),
    /// What a page copied ("Copy" in its context menu, Ctrl+C): text for the system's
    /// clipboard, at most [`page_ui::MAX_COPIED`] bytes.
    Copied {
        /// The text.
        text: String,
    },
}

/// Number of kinds a text field can have: the codes of `ultar-ime` (`Purpose::code`: 0 text,
/// 1 several lines, 2 password, 3 PIN, 4 phone, 5 number, 6 e-mail, 7 address, 8 search,
/// 9 send), as the compositor's input method takes them.
pub const TEXT_FIELD_KINDS: u8 = 10;

/// Why an engine refused or failed.
#[derive(Debug)]
pub enum EngineError {
    /// No such tab (closed or never made).
    UnknownTab(TabId),
    /// As many tabs as the engine keeps are open ([`MAX_TABS`]).
    Limit,
    /// The engine host is gone, or it sends what no host may.
    Disconnected,
    /// Starting the engine host failed.
    Start(std::io::Error),
    /// Input/output with the engine host failed.
    Io(std::io::Error),
    /// The engine host sent something invalid.
    Protocol(crate::ipc::DecodeError),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EngineError::UnknownTab(t) => write!(f, "unknown tab {}", t.0),
            EngineError::Limit => f.write_str("engine limit reached"),
            EngineError::Disconnected => f.write_str("engine host disconnected"),
            EngineError::Start(e) => write!(f, "engine host could not start: {e}"),
            EngineError::Io(e) => write!(f, "engine host i/o: {e}"),
            EngineError::Protocol(e) => write!(f, "engine host protocol: {e}"),
        }
    }
}

impl std::error::Error for EngineError {}

/// Most tabs one engine keeps.
pub const MAX_TABS: usize = 64;

/// A web engine as the browser core uses it.
pub trait WebEngine {
    /// Makes a tab; a private tab keeps nothing (cookies, cache, history) after it closes.
    fn create_tab(&mut self, private: bool) -> Result<TabId, EngineError>;
    /// Whether it can show pages of the home network ([`WebEngine::create_home_tab`]).
    fn homes(&self) -> bool {
        false
    }
    /// Makes a tab for the pages of one address in the home network. Its only way out is the gate
    /// on 127.0.0.1:`gate`, which leads to that address and nowhere else
    /// (`privacy::gate::Gate::start_home`); it shares nothing with the tabs of the internet, and
    /// what its pages store goes with the last tab of that gate. `None`: this engine cannot.
    fn create_home_tab(&mut self, _gate: u16) -> Result<Option<TabId>, EngineError> {
        Ok(None)
    }
    /// Closes a tab and frees its page.
    fn close_tab(&mut self, tab: TabId) -> Result<(), EngineError>;
    /// Loads an address (already checked by [`crate::url::resolve`]).
    fn load(&mut self, tab: TabId, url: &str) -> Result<(), EngineError>;
    /// Back in the tab's history.
    fn back(&mut self, tab: TabId) -> Result<(), EngineError>;
    /// Forward in the tab's history.
    fn forward(&mut self, tab: TabId) -> Result<(), EngineError>;
    /// Loads the page again.
    fn reload(&mut self, tab: TabId) -> Result<(), EngineError>;
    /// Stops loading.
    fn stop(&mut self, tab: TabId) -> Result<(), EngineError>;
    /// Size of the page area in device pixels and the scale (device pixels per point).
    fn resize(
        &mut self,
        tab: TabId,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Result<(), EngineError>;
    /// Shows (renders) or hides a tab.
    fn set_visible(&mut self, tab: TabId, visible: bool) -> Result<(), EngineError>;
    /// Pointer input for the page.
    fn pointer(&mut self, tab: TabId, input: PointerInput) -> Result<(), EngineError>;
    /// Key input for the page.
    fn key(&mut self, tab: TabId, input: KeyInput) -> Result<(), EngineError>;
    /// Whether it blocks ads and trackers at all; [`EngineEvent::Filter`] says when that
    /// changes. An engine without a list says so: the window promises nothing then.
    fn filter(&self) -> Filter {
        Filter::Missing
    }
    /// Tracking protection on or off for the tab's current site (exception list).
    fn set_protection(&mut self, tab: TabId, on: bool) -> Result<(), EngineError>;
    /// The zoom of the tab's page in percent (100: as the page is made; `browser.zoom`).
    fn set_zoom(&mut self, tab: TabId, percent: u16) -> Result<(), EngineError>;
    /// Answers a permission request.
    fn answer_permission(&mut self, request: RequestId, allow: bool) -> Result<(), EngineError>;
    /// Answers a question of the page ([`EngineEvent::PageAsk`]). An engine that asks none
    /// has nothing to answer.
    fn answer_page(
        &mut self,
        _request: RequestId,
        _answer: page_ui::PageAnswer,
    ) -> Result<(), EngineError> {
        Ok(())
    }
    /// An editing command for the page's focused field or selection (its context menu).
    fn edit(&mut self, _tab: TabId, _command: page_ui::EditCommand) -> Result<(), EngineError> {
        Ok(())
    }
    /// Puts `text` (at most [`page_ui::MAX_COPIED`] bytes) into the page's focused field as a
    /// paste does: line breaks stay where the field has several lines and become spaces where it
    /// has one; the page gets no key press, so nothing is sent by it. `false`: this engine cannot.
    fn insert_text(&mut self, _tab: TabId, _text: &str) -> Result<bool, EngineError> {
        Ok(false)
    }
    /// Downloads an address of the tab's page (the context menu's "save picture"); it comes
    /// back as an ordinary download. `false`: this engine cannot.
    fn download(&mut self, _tab: TabId, _url: &str) -> Result<bool, EngineError> {
        Ok(false)
    }
    /// Cancels a running download (the partial file is removed).
    fn cancel_download(&mut self, download: DownloadId) -> Result<(), EngineError>;
    /// Waits up to `timeout` for events and returns them (empty on timeout).
    fn poll(&mut self, timeout: Option<Duration>) -> Result<Vec<EngineEvent>, EngineError>;
    /// The newest pixels of a tab.
    fn frame(&self, tab: TabId) -> Option<FrameView<'_>>;
    /// Why this engine loads no page at all: the catalog key of the text the browser shows
    /// when a load fails, instead of "the page stopped working" (`None`: it loads pages).
    fn unable(&self) -> Option<&'static str> {
        None
    }
    /// The last line the engine's own process wrote before it ended (why it ended), if any.
    fn last_words(&self) -> Option<String> {
        None
    }
    /// A descriptor that becomes readable when [`WebEngine::poll`] has events (the window
    /// waits on it together with the compositor); `None` for engines without one.
    fn wake_fd(&self) -> Option<BorrowedFd<'_>> {
        None
    }
}
