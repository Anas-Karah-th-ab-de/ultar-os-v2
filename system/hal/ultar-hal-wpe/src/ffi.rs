//! The calls into the C layer (`shim/uw.h`). The only module with `unsafe`. What makes every
//! call sound: the layer is started exactly once ([`Wpe::start`]) and used only from the thread
//! that started it ([`Wpe`] is neither `Send` nor `Sync`); tab, request and download numbers it
//! does not know are ignored there; every string passed in is NUL-terminated, lives until the
//! call returns and is copied by the layer if it keeps it.

use crate::event::Event;
use std::ffi::{c_char, CStr, CString};
use std::marker::PhantomData;
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// `UwEvent` of `shim/uw.h`.
#[repr(C)]
struct UwEvent {
    kind: u32,
    tab: u32,
    id: u32,
    a: u32,
    b: u32,
    value: f64,
    n0: u64,
    n1: u64,
    text: *mut c_char,
    text2: *mut c_char,
}

/// `UwConfig` of `shim/uw.h`.
#[repr(C)]
struct UwConfig {
    profile: *const c_char,
    filter: *const c_char,
    proxy: *const c_char,
    direct: i32,
    spatial: i32,
    socket_fd: i32,
    memory_limit_mb: u32,
}

/// `UwFrame` of `shim/uw.h`.
#[repr(C)]
struct UwFrame {
    pixels: *const u8,
    len: usize,
    width: u32,
    height: u32,
    stride: u32,
}

extern "C" {
    fn uw_init(config: *const UwConfig, error: *mut *mut c_char) -> i32;
    fn uw_string_free(text: *mut c_char);
    fn uw_filter() -> u32;
    fn uw_iterate(may_block: i32);
    fn uw_next_event(event: *mut UwEvent) -> i32;
    fn uw_event_clear(event: *mut UwEvent);
    fn uw_tab_create(tab: u32, is_private: i32) -> i32;
    fn uw_tab_create_home(tab: u32, gate: u32) -> i32;
    fn uw_tab_close(tab: u32);
    fn uw_tab_load(tab: u32, address: *const c_char);
    fn uw_tab_back(tab: u32);
    fn uw_tab_forward(tab: u32);
    fn uw_tab_reload(tab: u32);
    fn uw_tab_stop(tab: u32);
    fn uw_tab_resize(tab: u32, width: u32, height: u32, scale: f64);
    fn uw_tab_visible(tab: u32, visible: i32);
    #[allow(clippy::too_many_arguments)]
    fn uw_tab_pointer(
        tab: u32,
        kind: i32,
        button: u32,
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
        modifiers: u32,
    );
    fn uw_tab_key(tab: u32, pressed: i32, keycode: u32, keyval: u32, modifiers: u32);
    fn uw_tab_protection(tab: u32, on: i32);
    fn uw_tab_zoom(tab: u32, percent: u32);
    fn uw_tab_frame(tab: u32, frame: *mut UwFrame) -> i32;
    fn uw_tab_frame_done(tab: u32);
    fn uw_permission_answer(request: u32, allow: i32);
    fn uw_dialog_answer(request: u32, ok: i32, text: *const c_char);
    fn uw_options_answer(request: u32, index: i32);
    fn uw_files_answer(request: u32, paths: *const c_char);
    fn uw_tab_edit(tab: u32, command: u32);
    fn uw_tab_insert(tab: u32, text: *const c_char);
    fn uw_tab_download(tab: u32, address: *const c_char);
    fn uw_download_destination(id: u32, path: *const c_char);
    fn uw_download_cancel(id: u32);
    fn uw_shutdown();
}

/// One engine per process.
static STARTED: AtomicBool = AtomicBool::new(false);

/// How the engine starts.
#[derive(Debug, Clone, Copy)]
pub struct Config<'a> {
    /// Folder for cookies, storage and cache; `None` keeps nothing.
    pub profile: Option<&'a Path>,
    /// Content-blocker list (WebKit's JSON format).
    pub filter: Option<&'a Path>,
    /// The only way out (`http://user:password@host:port`); `None` only with `direct`.
    pub proxy: Option<&'a str>,
    /// Straight to the internet, no proxy. An engine told neither a proxy nor this does not
    /// start.
    pub direct: bool,
    /// Arrow keys move the focus from link to link (a remote control).
    pub spatial: bool,
    /// A socket to watch: when it can be read (or was closed) the engine reports
    /// `kind::SOCKET`. The engine watches its own copy of the descriptor.
    pub socket: Option<BorrowedFd<'a>>,
    /// A page process above this many MiB is ended by WebKit; 0 for no limit.
    pub memory_limit_mb: u32,
}

/// A pointer input (`uw_tab_pointer`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pointer {
    /// 0 move, 1 button down, 2 button up, 3 scroll.
    pub kind: i32,
    /// The button (1 left, 2 middle, 3 right).
    pub button: u32,
    /// Position in device pixels of the page.
    pub x: f64,
    /// Position in device pixels of the page.
    pub y: f64,
    /// Scroll amount.
    pub dx: f64,
    /// Scroll amount.
    pub dy: f64,
    /// WPE modifier bits.
    pub modifiers: u32,
}

/// A key input (`uw_tab_key`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// Press or release.
    pub pressed: bool,
    /// Hardware code (evdev code plus 8).
    pub keycode: u32,
    /// Key symbol (`WPE_KEY_*`).
    pub keyval: u32,
    /// WPE modifier bits.
    pub modifiers: u32,
}

/// WebKit, started.
pub struct Wpe {
    /// The engine's own copy of the watched socket; closed after the layer has shut down.
    _socket: Option<OwnedFd>,
    /// The C layer and GLib's main loop belong to the thread that started them.
    one_thread: PhantomData<*mut ()>,
}

fn c_path(path: &Path) -> Result<CString, String> {
    CString::new(path.as_os_str().as_bytes())
        .map_err(|_| format!("path with a NUL byte: {}", path.display()))
}

fn c_pointer(text: &Option<CString>) -> *const c_char {
    text.as_ref().map_or(std::ptr::null(), |t| t.as_ptr())
}

/// The text of an event field (empty for none).
fn text(pointer: *const c_char) -> String {
    if pointer.is_null() {
        return String::new();
    }
    // SAFETY: a non-null text of an event is a NUL-terminated string the event owns until
    // `uw_event_clear`, which `Wpe::next_event` runs after this.
    unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned()
}

impl Wpe {
    /// Starts WebKit. Fails when it is already running in this process, when the configuration
    /// names no way out, or when WebKit itself does not start.
    pub fn start(config: &Config<'_>) -> Result<Wpe, String> {
        if STARTED.swap(true, Ordering::SeqCst) {
            return Err("WebKit was started twice".into());
        }
        let started = Self::init(config);
        if started.is_err() {
            STARTED.store(false, Ordering::SeqCst);
        }
        started
    }

    fn init(config: &Config<'_>) -> Result<Wpe, String> {
        let profile = config.profile.map(c_path).transpose()?;
        let filter = config.filter.map(c_path).transpose()?;
        let proxy = config.proxy.map(CString::new).transpose();
        let proxy = proxy.map_err(|_| "proxy with a NUL byte".to_string())?;
        let socket = config.socket.map(|s| s.try_clone_to_owned()).transpose();
        let socket = socket.map_err(|e| format!("socket: {e}"))?;
        let raw = UwConfig {
            profile: c_pointer(&profile),
            filter: c_pointer(&filter),
            proxy: c_pointer(&proxy),
            direct: i32::from(config.direct),
            spatial: i32::from(config.spatial),
            socket_fd: socket.as_ref().map_or(-1, |s| s.as_raw_fd()),
            memory_limit_mb: config.memory_limit_mb,
        };
        let mut error: *mut c_char = std::ptr::null_mut();
        // SAFETY: `raw` and the strings it points to live until the call returns (the layer
        // copies what it keeps); `error` is a valid place for one pointer; the descriptor
        // stays open as long as the layer runs (it is closed after `uw_shutdown`).
        if unsafe { uw_init(&raw, &mut error) } == 0 {
            return Ok(Wpe {
                _socket: socket,
                one_thread: PhantomData,
            });
        }
        if error.is_null() {
            return Err("WebKit did not start".into());
        }
        let reason = text(error);
        // SAFETY: on failure `error` is a string of the layer, freed exactly once here.
        unsafe { uw_string_free(error) };
        Err(reason)
    }

    /// The content filter: 0 none (no list, or one WebKit cannot use), 1 being compiled, 2 at
    /// work (`kind::FILTER` says when that changes).
    pub fn filter(&self) -> u32 {
        // SAFETY: started, on its thread (see the module); reads one number.
        unsafe { uw_filter() }
    }

    /// Lets WebKit work; waits for something to do when `may_block`.
    pub fn iterate(&mut self, may_block: bool) {
        // SAFETY: started, on its thread (see the module).
        unsafe { uw_iterate(i32::from(may_block)) }
    }

    /// The next thing that happened.
    pub fn next_event(&mut self) -> Option<Event> {
        let mut raw = UwEvent {
            kind: 0,
            tab: 0,
            id: 0,
            a: 0,
            b: 0,
            value: 0.0,
            n0: 0,
            n1: 0,
            text: std::ptr::null_mut(),
            text2: std::ptr::null_mut(),
        };
        // SAFETY: `raw` is a valid event to fill; started, on its thread.
        if unsafe { uw_next_event(&mut raw) } == 0 {
            return None;
        }
        let event = Event {
            kind: raw.kind,
            tab: raw.tab,
            id: raw.id,
            a: raw.a,
            b: raw.b,
            value: raw.value,
            n0: raw.n0,
            n1: raw.n1,
            text: text(raw.text),
            text2: text(raw.text2),
        };
        // SAFETY: `raw` was filled by `uw_next_event`; its texts are freed exactly once here.
        unsafe { uw_event_clear(&mut raw) };
        Some(event)
    }

    /// Makes a tab under the caller's number; `false` when WebKit refused.
    pub fn tab_create(&mut self, tab: u32, private: bool) -> bool {
        // SAFETY: started, on its thread; a number in use is refused by the layer.
        unsafe { uw_tab_create(tab, i32::from(private)) == 0 }
    }

    /// Makes a tab for one address in the home network under the caller's number, with the
    /// proxy on 127.0.0.1:`gate` as its only way out and a session of its own, which keeps
    /// nothing; `false` when WebKit refused.
    pub fn tab_create_home(&mut self, tab: u32, gate: u16) -> bool {
        // SAFETY: started, on its thread; a number in use is refused by the layer.
        unsafe { uw_tab_create_home(tab, u32::from(gate)) == 0 }
    }

    /// Closes a tab; its waiting picture is released.
    pub fn tab_close(&mut self, tab: u32) {
        // SAFETY: started, on its thread; `&mut self` – no `Frame` of the tab is alive.
        unsafe { uw_tab_close(tab) }
    }

    /// Loads an address (one with a NUL byte is no address and ignored).
    pub fn tab_load(&mut self, tab: u32, address: &str) {
        if let Ok(address) = CString::new(address) {
            // SAFETY: started, on its thread; the string lives until the call returns.
            unsafe { uw_tab_load(tab, address.as_ptr()) }
        }
    }

    /// History back.
    pub fn tab_back(&mut self, tab: u32) {
        // SAFETY: started, on its thread.
        unsafe { uw_tab_back(tab) }
    }

    /// History forward.
    pub fn tab_forward(&mut self, tab: u32) {
        // SAFETY: started, on its thread.
        unsafe { uw_tab_forward(tab) }
    }

    /// Loads the page again.
    pub fn tab_reload(&mut self, tab: u32) {
        // SAFETY: started, on its thread.
        unsafe { uw_tab_reload(tab) }
    }

    /// Stops loading.
    pub fn tab_stop(&mut self, tab: u32) {
        // SAFETY: started, on its thread.
        unsafe { uw_tab_stop(tab) }
    }

    /// Page size in device pixels and the scale of the screen.
    pub fn tab_resize(&mut self, tab: u32, width: u32, height: u32, scale: f64) {
        // SAFETY: started, on its thread; the layer bounds the size.
        unsafe { uw_tab_resize(tab, width, height, scale) }
    }

    /// Shows or hides a tab (a hidden tab renders nothing).
    pub fn tab_visible(&mut self, tab: u32, visible: bool) {
        // SAFETY: started, on its thread.
        unsafe { uw_tab_visible(tab, i32::from(visible)) }
    }

    /// Pointer input.
    pub fn tab_pointer(&mut self, tab: u32, p: Pointer) {
        // SAFETY: started, on its thread; plain numbers.
        unsafe { uw_tab_pointer(tab, p.kind, p.button, p.x, p.y, p.dx, p.dy, p.modifiers) }
    }

    /// Key input.
    pub fn tab_key(&mut self, tab: u32, k: Key) {
        let pressed = i32::from(k.pressed);
        // SAFETY: started, on its thread; plain numbers.
        unsafe { uw_tab_key(tab, pressed, k.keycode, k.keyval, k.modifiers) }
    }

    /// Content filter on or off for the tab.
    pub fn tab_protection(&mut self, tab: u32, on: bool) {
        // SAFETY: started, on its thread.
        unsafe { uw_tab_protection(tab, i32::from(on)) }
    }

    /// The zoom of the tab's page in percent.
    pub fn tab_zoom(&mut self, tab: u32, percent: u16) {
        // SAFETY: started, on its thread; a plain number.
        unsafe { uw_tab_zoom(tab, u32::from(percent)) }
    }

    /// The waiting picture of the tab (after `kind::FRAME`).
    pub fn tab_frame(&mut self, tab: u32) -> Option<Frame<'_>> {
        let mut raw = UwFrame {
            pixels: std::ptr::null(),
            len: 0,
            width: 0,
            height: 0,
            stride: 0,
        };
        // SAFETY: `raw` is a valid frame to fill; started, on its thread.
        if unsafe { uw_tab_frame(tab, &mut raw) } == 0 || raw.pixels.is_null() {
            return None;
        }
        Some(Frame {
            pixels: raw.pixels,
            len: raw.len,
            width: raw.width,
            height: raw.height,
            stride: raw.stride as usize,
            engine: PhantomData,
        })
    }

    /// The picture of the tab was taken (or is not wanted): WebKit may render the next one.
    pub fn tab_frame_done(&mut self, tab: u32) {
        // SAFETY: started, on its thread; `&mut self` – no `Frame` of the tab is alive.
        unsafe { uw_tab_frame_done(tab) }
    }

    /// Answers a permission request.
    pub fn permission_answer(&mut self, request: u32, allow: bool) {
        // SAFETY: started, on its thread.
        unsafe { uw_permission_answer(request, i32::from(allow)) }
    }

    /// Answers a page's dialog: OK or not, and the prompt's text (one with a NUL byte is none).
    pub fn dialog_answer(&mut self, request: u32, ok: bool, text: &str) {
        let text = CString::new(text).ok();
        // SAFETY: started, on its thread; the string (or NULL) lives until the call returns.
        unsafe { uw_dialog_answer(request, i32::from(ok), c_pointer(&text)) }
    }

    /// Answers a `<select>` list: the chosen option, `None` for none.
    pub fn options_answer(&mut self, request: u32, index: Option<u32>) {
        let index = index.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1);
        // SAFETY: started, on its thread; the layer checks the index against the list.
        unsafe { uw_options_answer(request, index) }
    }

    /// Answers a file field with the chosen files; none (or a path with a line break or a NUL
    /// byte) cancels.
    pub fn files_answer(&mut self, request: u32, paths: &[&Path]) {
        let mut joined = Vec::new();
        for (i, p) in paths.iter().enumerate() {
            let bytes = p.as_os_str().as_bytes();
            if bytes.contains(&b'\n') {
                joined.clear();
                break;
            }
            if i > 0 {
                joined.push(b'\n');
            }
            joined.extend_from_slice(bytes);
        }
        let joined = (!joined.is_empty())
            .then(|| CString::new(joined).ok())
            .flatten();
        // SAFETY: started, on its thread; the string (or NULL) lives until the call returns.
        unsafe { uw_files_answer(request, c_pointer(&joined)) }
    }

    /// An editing command for the tab's focused field or selection: 0 cut, 1 copy, 2 paste,
    /// 3 select all (others are ignored by the layer).
    pub fn tab_edit(&mut self, tab: u32, command: u32) {
        // SAFETY: started, on its thread.
        unsafe { uw_tab_edit(tab, command) }
    }

    /// Puts `text` into the tab's focused field as a paste of plain text does (a text with a
    /// NUL byte is ignored).
    pub fn tab_insert(&mut self, tab: u32, text: &str) {
        if let Ok(text) = CString::new(text) {
            // SAFETY: started, on its thread; the string lives until the call returns.
            unsafe { uw_tab_insert(tab, text.as_ptr()) }
        }
    }

    /// Downloads `address` in the tab's session; it is reported like every download (an address
    /// with a NUL byte is ignored).
    pub fn tab_download(&mut self, tab: u32, address: &str) {
        if let Ok(address) = CString::new(address) {
            // SAFETY: started, on its thread; the string lives until the call returns.
            unsafe { uw_tab_download(tab, address.as_ptr()) }
        }
    }

    /// Names the file of a download; `None` (or a path with a NUL byte) refuses it.
    pub fn download_destination(&mut self, id: u32, path: Option<&Path>) {
        let path = path.and_then(|p| c_path(p).ok());
        // SAFETY: started, on its thread; the string (or NULL) lives until the call returns.
        unsafe { uw_download_destination(id, c_pointer(&path)) }
    }

    /// Cancels a download.
    pub fn download_cancel(&mut self, id: u32) {
        // SAFETY: started, on its thread.
        unsafe { uw_download_cancel(id) }
    }
}

impl Drop for Wpe {
    fn drop(&mut self) {
        // SAFETY: on the thread that started the layer (`Wpe` cannot leave it); the watched
        // socket is still open (the field is dropped after this body).
        unsafe { uw_shutdown() };
        STARTED.store(false, Ordering::SeqCst);
    }
}

/// A rendered picture of a tab: BGRA rows. The pixels lie in memory shared with the page
/// process, so they are only copied out ([`Frame::copy_row`]), never borrowed. The picture
/// keeps the engine borrowed: no call that could release the pixels can run while it is alive.
pub struct Frame<'a> {
    pixels: *const u8,
    len: usize,
    width: u32,
    height: u32,
    stride: usize,
    engine: PhantomData<&'a mut Wpe>,
}

impl Frame<'_> {
    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Copies the first `row.len()` bytes of row `y` out; `false` (nothing copied) when the
    /// picture has no such row or its rows are shorter.
    pub fn copy_row(&self, y: u32, row: &mut [u8]) -> bool {
        let start = (y as usize).checked_mul(self.stride);
        let end = start.and_then(|s| s.checked_add(row.len()));
        let (Some(start), Some(end)) = (start, end) else {
            return false;
        };
        if y >= self.height || row.len() > self.stride || end > self.len {
            return false;
        }
        // The layer checked that `len` bytes at `pixels` belong to the buffer the tab keeps
        // until `tab_frame_done` or `tab_close`; both need `&mut Wpe` and so cannot run while
        // this picture lives. The page process may write the buffer during the copy: only
        // pixel values can differ then – nothing is ever read from them as a length or an
        // index, and no reference to them is formed.
        // SAFETY: `start..end` lies inside that live buffer (checked above); `row` is this
        // process's own memory and cannot overlap it.
        unsafe {
            std::ptr::copy_nonoverlapping(self.pixels.add(start), row.as_mut_ptr(), row.len());
        }
        true
    }
}
