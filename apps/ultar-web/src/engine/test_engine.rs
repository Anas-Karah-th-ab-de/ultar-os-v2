//! A deterministic engine for headless tests: every page is one solid colour derived from
//! its address; history, loading, downloads, permission requests, blocked trackers, new-tab
//! requests and crashes are scripted by the address path:
//!
//! | Path part | Effect |
//! |---|---|
//! | `/download/<name>` | a download of `<name>` (no navigation) |
//! | `/ask/<camera\|microphone\|location\|notifications>` | a permission request after loading |
//! | `/trackers/<n>` | `n` blocked requests (0 with protection off) |
//! | `/popup` | the page asks for a new tab with `https://popup.example/` |
//! | `/slow` | loading does not end until `stop` |
//! | `/crash` | the page process ends |
//! | `/title/<t>` | the page title is `<t>` (else "Page <host>") |
//! | `/field/<kind>` | the page puts the keyboard into a text field of kind `<kind>` (0 to 9) |
//! | `/certificate/<faults>` | no page: the site's certificate is not taken ([`BadCertificate`]) |
//!
//! Ctrl+C on a page copies `copied from <address>`, as WebKit reports what a page copied.

use super::certificate::BadCertificate;
use super::{
    DownloadId, EngineError, EngineEvent, Filter, FrameDamage, FrameView, KeyInput, PermissionKind,
    PointerInput, RequestId, TabId, WebEngine, MAX_TABS,
};
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

/// Most entries of a tab's history.
const MAX_HISTORY: usize = 50;

#[derive(Debug, Default)]
struct TestTab {
    private: bool,
    history: Vec<String>,
    index: usize,
    size: (u32, u32),
    pixels: Vec<u8>,
    protection: bool,
    /// Zoom of the page in percent (0 until the browser sets one).
    zoom: u16,
    visible: bool,
    /// Kind of the text field the shown page keeps the keyboard in.
    field: Option<u8>,
}

/// Everything the browser sent that is not navigation (for assertions).
#[derive(Debug, Clone, PartialEq)]
pub enum Recorded {
    /// Pointer input.
    Pointer(TabId, PointerInput),
    /// Key input.
    Key(TabId, KeyInput),
    /// A permission answer.
    Answer(RequestId, bool),
    /// A cancelled download.
    Cancel(DownloadId),
    /// A resize (device pixels, scale).
    Resize(TabId, u32, u32, f32),
    /// The answer to a page's question.
    PageAnswer(RequestId, super::page_ui::PageAnswer),
    /// An editing command.
    Edit(TabId, super::page_ui::EditCommand),
    /// Text put into a page's field.
    Insert(TabId, String),
    /// A download asked for by the browser.
    Download(TabId, String),
    /// A tab for one address in the home network, with the port of its gate.
    HomeTab(TabId, u16),
}

/// The headless test engine.
#[derive(Debug, Default)]
pub struct TestEngine {
    tabs: BTreeMap<TabId, TestTab>,
    next_tab: u32,
    next_request: u32,
    next_download: u32,
    events: VecDeque<EngineEvent>,
    recorded: Vec<Recorded>,
    /// It cannot put a text into a field ([`TestEngine::without_insert`]).
    old_host: bool,
    /// Its list against ads and trackers.
    filter: Filter,
    /// It can show pages of the home network ([`TestEngine::with_homes`]).
    homes: bool,
}

/// The days a certificate of the tests counts from and until (seconds since 1970): 1 January 2024
/// and 1 January 2100. One that has expired ends on the first, one that does not count yet begins
/// on the second.
pub const CERTIFICATE_DAYS: (i64, i64) = (1_704_067_200, 4_102_444_800);

/// The colour a test page of `url` shows (BGRX bytes): a hash of the address.
pub fn page_colour(url: &str) -> [u8; 4] {
    let mut h: u32 = 0x811c_9dc5;
    for b in url.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    let [b, g, r, _] = h.to_le_bytes();
    [b, g, r, 255]
}

/// The path of an address (after scheme and host).
fn path(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.find('/').map_or("", |i| &rest[i..])
}

fn segment<'a>(url: &'a str, name: &str) -> Option<&'a str> {
    let url = path(url);
    let marker = format!("/{name}");
    let at = url.find(&marker)?;
    let rest = &url[at + marker.len()..];
    Some(
        rest.strip_prefix('/')
            .unwrap_or(rest)
            .split(['/', '?', '#'])
            .next()
            .unwrap_or(""),
    )
}

impl TestEngine {
    /// A test engine without tabs, with a list against ads and trackers.
    pub fn new() -> TestEngine {
        TestEngine::with_filter(Filter::Active)
    }

    /// One whose list is in this state.
    pub fn with_filter(filter: Filter) -> TestEngine {
        TestEngine {
            filter,
            ..TestEngine::default()
        }
    }

    /// One that can show pages of the home network, as the full engine.
    pub fn with_homes() -> TestEngine {
        TestEngine {
            homes: true,
            ..TestEngine::new()
        }
    }

    /// The state of its list changes: it says so, as the engine host does.
    pub fn filter_becomes(&mut self, filter: Filter) {
        self.filter = filter;
        self.events.push_back(EngineEvent::Filter(filter));
    }

    /// From now on like the host of an older bundle: no text is put into a field at once.
    pub fn without_insert(&mut self) {
        self.old_host = true;
    }

    /// What the browser sent besides navigation, oldest first.
    pub fn recorded(&self) -> &[Recorded] {
        &self.recorded
    }

    /// The address a tab shows.
    pub fn url(&self, tab: TabId) -> Option<&str> {
        let t = self.tabs.get(&tab)?;
        t.history.get(t.index).map(String::as_str)
    }

    /// `true` when the tab is private.
    pub fn is_private(&self, tab: TabId) -> Option<bool> {
        self.tabs.get(&tab).map(|t| t.private)
    }

    /// The zoom the browser set for the tab's page (0: none set).
    pub fn zoom(&self, tab: TabId) -> Option<u16> {
        self.tabs.get(&tab).map(|t| t.zoom)
    }

    /// `true` when the tab is shown.
    pub fn is_visible(&self, tab: TabId) -> Option<bool> {
        self.tabs.get(&tab).map(|t| t.visible)
    }

    /// Number of open tabs.
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// Reports `event` at the next poll, as a page would (its dialogs, lists, context menu).
    pub fn report(&mut self, event: EngineEvent) {
        self.events.push_back(event);
    }

    fn tab(&mut self, tab: TabId) -> Result<&mut TestTab, EngineError> {
        self.tabs.get_mut(&tab).ok_or(EngineError::UnknownTab(tab))
    }

    fn paint(&mut self, tab: TabId) {
        let Some(t) = self.tabs.get_mut(&tab) else {
            return;
        };
        let (w, h) = t.size;
        let Some(url) = t.history.get(t.index) else {
            return;
        };
        if w == 0 || h == 0 {
            return;
        }
        t.pixels = page_colour(url).repeat(w as usize * h as usize);
        self.events.push_back(EngineEvent::Frame {
            tab,
            damage: FrameDamage {
                x0: 0,
                y0: 0,
                x1: w,
                y1: h,
            },
        });
    }

    fn show_current(&mut self, tab: TabId) {
        let Some(t) = self.tabs.get(&tab) else {
            return;
        };
        let Some(url) = t.history.get(t.index).cloned() else {
            return;
        };
        let (can_back, can_forward) = (t.index > 0, t.index + 1 < t.history.len());
        let protection = t.protection;
        let host = crate::url::host_of(&url).unwrap_or_default();
        let title = segment(&url, "title").map_or_else(|| format!("Page {host}"), str::to_string);
        self.events.push_back(EngineEvent::Progress {
            tab,
            loading: true,
            progress: 0.1,
        });
        self.events.push_back(EngineEvent::Navigated {
            tab,
            url: url.clone(),
            can_back,
            can_forward,
        });
        self.events.push_back(EngineEvent::Title { tab, title });
        self.events.push_back(EngineEvent::Security {
            tab,
            secure: crate::url::is_secure(&url),
        });
        let trackers = segment(&url, "trackers").and_then(|n| n.parse::<u32>().ok());
        let blocks = protection && self.filter == Filter::Active;
        let count = if blocks { trackers.unwrap_or(0) } else { 0 };
        self.events.push_back(EngineEvent::Blocked { tab, count });
        if path(&url).contains("/crash") {
            self.events.push_back(EngineEvent::Crashed { tab });
            return;
        }
        if !path(&url).contains("/slow") {
            self.events.push_back(EngineEvent::Progress {
                tab,
                loading: false,
                progress: 1.0,
            });
        }
        self.paint(tab);
        self.scripted_field(tab, &url);
        self.scripted_requests(tab, &url, host);
    }

    /// The tab is on its way to `url`, and then stays where it was: these `faults` are wrong with
    /// the certificate of its site.
    fn refuse(&mut self, tab: TabId, url: &str, faults: u8) {
        let (from, until) = CERTIFICATE_DAYS;
        let certificate = BadCertificate {
            faults,
            from: if faults & 4 == 0 { from } else { until },
            until: if faults & 8 == 0 { until } else { from },
        };
        let can_back = self.tabs.get(&tab).is_some_and(|t| !t.history.is_empty());
        let url = url.to_owned();
        self.events.push_back(EngineEvent::Navigated {
            tab,
            url: url.clone(),
            can_back,
            can_forward: false,
        });
        let secure = false;
        self.events.push_back(EngineEvent::Security { tab, secure });
        self.events.push_back(EngineEvent::BadCertificate {
            tab,
            url,
            certificate,
        });
    }

    /// A page with `/field/<kind>` focuses a text field after loading; the next page without
    /// one has none.
    fn scripted_field(&mut self, tab: TabId, url: &str) {
        let field = segment(url, "field")
            .and_then(|kind| kind.parse::<u8>().ok())
            .filter(|kind| *kind < super::TEXT_FIELD_KINDS);
        let Some(t) = self.tabs.get_mut(&tab) else {
            return;
        };
        if t.field != field {
            t.field = field;
            self.events.push_back(EngineEvent::TextField { tab, field });
        }
    }

    fn scripted_requests(&mut self, tab: TabId, url: &str, host: String) {
        if let Some(kind) = segment(url, "ask").and_then(|k| {
            PermissionKind::ALL
                .into_iter()
                .find(|p| p.key().ends_with(k) && !k.is_empty())
        }) {
            self.next_request += 1;
            let request = RequestId(self.next_request);
            self.events.push_back(EngineEvent::Permission {
                tab,
                request,
                host,
                kind,
            });
        }
        if path(url).contains("/popup") {
            self.events.push_back(EngineEvent::NewTab {
                opener: tab,
                url: "https://popup.example/".into(),
            });
        }
    }

    fn download(&mut self, url: &str, name: &str) {
        self.next_download += 1;
        let download = DownloadId(self.next_download);
        self.events.push_back(EngineEvent::DownloadStarted {
            download,
            url: url.into(),
            name: name.into(),
        });
        self.events.push_back(EngineEvent::DownloadProgress {
            download,
            received: 512,
            total: 1024,
        });
        self.events
            .push_back(EngineEvent::DownloadFinished { download, ok: true });
    }
}

impl WebEngine for TestEngine {
    fn create_tab(&mut self, private: bool) -> Result<TabId, EngineError> {
        if self.tabs.len() >= MAX_TABS {
            return Err(EngineError::Limit);
        }
        self.next_tab += 1;
        let id = TabId(self.next_tab);
        self.tabs.insert(
            id,
            TestTab {
                private,
                protection: true,
                ..TestTab::default()
            },
        );
        Ok(id)
    }

    fn homes(&self) -> bool {
        self.homes
    }

    fn create_home_tab(&mut self, gate: u16) -> Result<Option<TabId>, EngineError> {
        if !self.homes {
            return Ok(None);
        }
        let tab = self.create_tab(false)?;
        self.recorded.push(Recorded::HomeTab(tab, gate));
        Ok(Some(tab))
    }

    fn close_tab(&mut self, tab: TabId) -> Result<(), EngineError> {
        self.tabs
            .remove(&tab)
            .map(|_| ())
            .ok_or(EngineError::UnknownTab(tab))
    }

    fn load(&mut self, tab: TabId, url: &str) -> Result<(), EngineError> {
        if let Some(name) = segment(url, "download") {
            self.tab(tab)?;
            self.download(url, name);
            return Ok(());
        }
        if let Some(faults) = segment(url, "certificate").and_then(|f| f.parse().ok()) {
            self.tab(tab)?;
            self.refuse(tab, url, faults);
            return Ok(());
        }
        let t = self.tab(tab)?;
        t.history
            .truncate(if t.history.is_empty() { 0 } else { t.index + 1 });
        t.history.push(url.to_string());
        if t.history.len() > MAX_HISTORY {
            t.history.remove(0);
        }
        t.index = t.history.len() - 1;
        self.show_current(tab);
        Ok(())
    }

    fn back(&mut self, tab: TabId) -> Result<(), EngineError> {
        let t = self.tab(tab)?;
        if t.index > 0 {
            t.index -= 1;
            self.show_current(tab);
        }
        Ok(())
    }

    fn forward(&mut self, tab: TabId) -> Result<(), EngineError> {
        let t = self.tab(tab)?;
        if t.index + 1 < t.history.len() {
            t.index += 1;
            self.show_current(tab);
        }
        Ok(())
    }

    fn reload(&mut self, tab: TabId) -> Result<(), EngineError> {
        self.tab(tab)?;
        self.show_current(tab);
        Ok(())
    }

    fn stop(&mut self, tab: TabId) -> Result<(), EngineError> {
        self.tab(tab)?;
        self.events.push_back(EngineEvent::Progress {
            tab,
            loading: false,
            progress: 1.0,
        });
        Ok(())
    }

    fn resize(
        &mut self,
        tab: TabId,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Result<(), EngineError> {
        let t = self.tab(tab)?;
        let changed = t.size != (width, height);
        t.size = (width, height);
        self.recorded
            .push(Recorded::Resize(tab, width, height, scale));
        if changed {
            self.paint(tab);
        }
        Ok(())
    }

    fn set_visible(&mut self, tab: TabId, visible: bool) -> Result<(), EngineError> {
        self.tab(tab)?.visible = visible;
        Ok(())
    }

    fn pointer(&mut self, tab: TabId, input: PointerInput) -> Result<(), EngineError> {
        self.tab(tab)?;
        self.recorded.push(Recorded::Pointer(tab, input));
        Ok(())
    }

    fn key(&mut self, tab: TabId, input: KeyInput) -> Result<(), EngineError> {
        self.tab(tab)?;
        self.recorded.push(Recorded::Key(tab, input));
        // Ctrl+C (key code 46 with the Ctrl bit): the page copies, as with WebKit
        if input.pressed && input.code == 46 && input.modifiers & 2 != 0 {
            let text = format!("copied from {}", self.url(tab).unwrap_or_default());
            self.events.push_back(EngineEvent::Copied { text });
        }
        Ok(())
    }

    fn filter(&self) -> Filter {
        self.filter
    }

    fn set_protection(&mut self, tab: TabId, on: bool) -> Result<(), EngineError> {
        self.tab(tab)?.protection = on;
        Ok(())
    }

    fn set_zoom(&mut self, tab: TabId, percent: u16) -> Result<(), EngineError> {
        self.tab(tab)?.zoom = percent;
        Ok(())
    }

    fn answer_permission(&mut self, request: RequestId, allow: bool) -> Result<(), EngineError> {
        self.recorded.push(Recorded::Answer(request, allow));
        Ok(())
    }

    fn answer_page(
        &mut self,
        request: RequestId,
        answer: super::page_ui::PageAnswer,
    ) -> Result<(), EngineError> {
        self.recorded.push(Recorded::PageAnswer(request, answer));
        Ok(())
    }

    fn edit(
        &mut self,
        tab: TabId,
        command: super::page_ui::EditCommand,
    ) -> Result<(), EngineError> {
        self.tab(tab)?;
        self.recorded.push(Recorded::Edit(tab, command));
        Ok(())
    }

    fn insert_text(&mut self, tab: TabId, text: &str) -> Result<bool, EngineError> {
        self.tab(tab)?;
        if self.old_host {
            return Ok(false);
        }
        self.recorded.push(Recorded::Insert(tab, text.to_owned()));
        Ok(true)
    }

    fn download(&mut self, tab: TabId, url: &str) -> Result<bool, EngineError> {
        self.tab(tab)?;
        self.recorded.push(Recorded::Download(tab, url.to_owned()));
        Ok(true)
    }

    fn cancel_download(&mut self, download: DownloadId) -> Result<(), EngineError> {
        self.recorded.push(Recorded::Cancel(download));
        Ok(())
    }

    fn poll(&mut self, _timeout: Option<Duration>) -> Result<Vec<EngineEvent>, EngineError> {
        Ok(self.events.drain(..).collect())
    }

    fn frame(&self, tab: TabId) -> Option<FrameView<'_>> {
        let t = self.tabs.get(&tab)?;
        let (width, height) = t.size;
        (!t.pixels.is_empty()).then_some(FrameView {
            width,
            height,
            stride: width as usize * 4,
            pixels: &t.pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_frames_and_scripts() {
        let mut e = TestEngine::new();
        let t = e.create_tab(false).unwrap();
        e.resize(t, 4, 2, 1.0).unwrap();
        e.load(t, "https://a.example/").unwrap();
        e.load(t, "https://b.example/title/Hi/trackers/3/ask/camera")
            .unwrap();
        let ev = e.poll(None).unwrap();
        assert!(ev.contains(&EngineEvent::Title {
            tab: t,
            title: "Hi".into()
        }));
        assert!(ev.contains(&EngineEvent::Blocked { tab: t, count: 3 }));
        assert!(ev.iter().any(|e| matches!(
            e,
            EngineEvent::Permission {
                kind: PermissionKind::Camera,
                ..
            }
        )));
        assert_eq!(e.frame(t).unwrap().pixels.len(), 32);
        e.back(t).unwrap();
        assert_eq!(e.url(t), Some("https://a.example/"));
        e.forward(t).unwrap();
        e.forward(t).unwrap();
        assert!(e.url(t).unwrap().starts_with("https://b.example/"));
        e.load(t, "https://x.example/download/a.pdf").unwrap();
        let ev = e.poll(None).unwrap();
        assert!(ev
            .iter()
            .any(|e| matches!(e, EngineEvent::DownloadFinished { ok: true, .. })));
        assert!(matches!(
            e.load(TabId(99), "https://a/"),
            Err(EngineError::UnknownTab(_))
        ));
        e.close_tab(t).unwrap();
        assert!(e.close_tab(t).is_err());
        for _ in 0..MAX_TABS {
            e.create_tab(true).unwrap();
        }
        assert!(matches!(e.create_tab(false), Err(EngineError::Limit)));
    }
}
