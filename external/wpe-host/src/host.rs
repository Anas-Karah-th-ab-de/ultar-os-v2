//! The host: carries the browser's commands to the engine and what the engine reports to the
//! browser. A picture goes out as the changed rows of the tab's shared memory; the engine
//! renders the next one while the browser shows it, and that one waits until the browser has
//! read the last (`FrameDone`): a slow browser never makes more than one picture pile up.

use crate::downloads;
use crate::engine::{Engine, Happened, Picture as _};
use crate::frames::FrameBuffer;
use crate::input;
use std::collections::BTreeMap;
use std::path::PathBuf;
use ultar_web::engine::{DownloadId, EngineEvent, PermissionKind, RequestId, TabId, MAX_TABS};
use ultar_web::ipc::{Command, HostEvent, HostLink, LinkError, PROTOCOL_VERSION};

/// What the host keeps for a tab.
#[derive(Default)]
struct Tab {
    /// The shared memory the browser reads, made with the first picture of a size.
    frame: Option<FrameBuffer>,
    /// The browser shows this tab.
    visible: bool,
    /// A picture went out and the browser has not read it yet.
    waiting: bool,
    /// A newer picture came while the browser read the last one.
    again: bool,
}

/// The running host.
pub struct Host<E: Engine> {
    engine: E,
    link: HostLink,
    downloads: Option<PathBuf>,
    tabs: BTreeMap<TabId, Tab>,
}

impl<E: Engine> Host<E> {
    /// A host over `engine`, talking to the browser on `link`; downloads go to `downloads`.
    pub fn new(engine: E, link: HostLink, downloads: Option<PathBuf>) -> Host<E> {
        Host {
            engine,
            link,
            downloads,
            tabs: BTreeMap::new(),
        }
    }

    /// Says which protocol it speaks and whether its list against ads and trackers is at work: the
    /// browser waits for both before it asks for anything, and leaves out what an older host does
    /// not know.
    pub(crate) fn greet(&mut self) -> Result<(), LinkError> {
        self.link.send(&HostEvent::Ready(PROTOCOL_VERSION))?;
        let filter = EngineEvent::Filter(self.engine.filter());
        self.link.send(&HostEvent::Engine(filter))
    }

    /// Serves the browser until it says `Quit` (`Ok`) or goes away.
    pub fn run(&mut self) -> Result<(), LinkError> {
        self.greet()?;
        loop {
            self.engine.iterate(true);
            if self.turn()? {
                return Ok(());
            }
        }
    }

    /// Handles everything that happened; `true` when the browser said `Quit`.
    pub(crate) fn turn(&mut self) -> Result<bool, LinkError> {
        while let Some(happened) = self.engine.next() {
            if happened != Happened::Socket {
                self.report(happened)?;
                continue;
            }
            for command in self.link.receive()? {
                if command == Command::Quit {
                    return Ok(true);
                }
                self.apply(command)?;
            }
        }
        Ok(false)
    }

    fn apply(&mut self, command: Command) -> Result<(), LinkError> {
        match command {
            Command::CreateTab(tab, private) => {
                self.new_tab(tab, |engine| engine.create_tab(tab, private));
            }
            Command::HomeTab(tab, gate) => {
                self.new_tab(tab, |engine| engine.create_home_tab(tab, gate));
            }
            Command::CloseTab(tab) => {
                if self.tabs.remove(&tab).is_some() {
                    self.engine.close_tab(tab);
                }
            }
            Command::Visible(tab, visible) => {
                if let Some(t) = self.tabs.get_mut(&tab) {
                    t.visible = visible;
                    self.engine.visible(tab, visible);
                }
            }
            Command::FrameDone(tab) => return self.frame_done(tab),
            Command::Permission(RequestId(request), allow) => {
                self.engine.answer_permission(request, allow);
            }
            Command::CancelDownload(DownloadId(id)) => self.engine.cancel_download(id),
            Command::PageAnswer(RequestId(request), answer) => {
                self.engine.answer_page(request, &answer);
            }
            Command::Quit => {}
            page => self.page_command(page),
        }
        Ok(())
    }

    /// The browser has read the picture of `tab`: a newer one that waited goes out now (and the
    /// engine may render the one after it). The engine was told about the last one already when
    /// it was copied (`picture`).
    fn frame_done(&mut self, tab: TabId) -> Result<(), LinkError> {
        let Some(t) = self.tabs.get_mut(&tab) else {
            return Ok(());
        };
        if !std::mem::take(&mut t.waiting) {
            return Ok(());
        }
        if std::mem::take(&mut t.again) {
            return self.picture(tab);
        }
        Ok(())
    }

    /// Commands that act on the page of a tab the host knows.
    fn page_command(&mut self, command: Command) {
        let known = |tab: &TabId| self.tabs.contains_key(tab);
        match command {
            Command::Load(tab, address) if known(&tab) => self.engine.load(tab, &address),
            Command::Back(tab) if known(&tab) => self.engine.back(tab),
            Command::Forward(tab) if known(&tab) => self.engine.forward(tab),
            Command::Reload(tab) if known(&tab) => self.engine.reload(tab),
            Command::Stop(tab) if known(&tab) => self.engine.stop(tab),
            // 0 × 0: a hidden window keeps its page as it was
            Command::Resize(tab, w, h, scale) if known(&tab) && w > 0 && h > 0 => {
                self.engine.resize(tab, w, h, scale);
            }
            Command::Pointer(tab, pointer) if known(&tab) => self.engine.pointer(tab, pointer),
            Command::Key(tab, key) if known(&tab) => self.engine.key(tab, input::key(key)),
            Command::Protection(tab, on) if known(&tab) => self.engine.protection(tab, on),
            Command::Edit(tab, command) if known(&tab) => self.engine.edit(tab, command),
            Command::Insert(tab, text) if known(&tab) => self.engine.insert(tab, &text),
            Command::Download(tab, url) if known(&tab) => self.engine.download(tab, &url),
            Command::Zoom(tab, percent) if known(&tab) => self.engine.zoom(tab, percent),
            _ => {}
        }
    }

    fn new_tab(&mut self, tab: TabId, make: impl FnOnce(&mut E) -> bool) {
        if self.tabs.len() >= MAX_TABS || self.tabs.contains_key(&tab) {
            return;
        }
        if make(&mut self.engine) {
            // hidden until the browser shows it: a tab in the background renders nothing
            self.engine.visible(tab, false);
            self.tabs.insert(tab, Tab::default());
        }
    }

    fn report(&mut self, happened: Happened) -> Result<(), LinkError> {
        let event = match happened {
            Happened::Socket => return Ok(()),
            Happened::Frame { tab } => return self.picture(tab),
            Happened::DownloadAsked { id, url, name } => return self.download(id, url, &name),
            Happened::Permission {
                tab,
                request,
                kind,
                host,
            } => self.permission(tab, request, kind, host),
            Happened::Page(event) => return self.page(event),
            plain => plain_event(plain),
        };
        match event {
            // about a tab the browser closed meanwhile
            Some(event) if tab_of(&event).is_some_and(|tab| !self.tabs.contains_key(&tab)) => {
                Ok(())
            }
            Some(event) => self.link.send(&HostEvent::Engine(event)),
            None => Ok(()),
        }
    }

    /// What a page asks (or its context menu) goes to the browser, and what the browser's window
    /// says in place of WebKit; a question of a tab the browser closed meanwhile is answered "no"
    /// here, so the page does not wait for ever.
    fn page(&mut self, event: EngineEvent) -> Result<(), LinkError> {
        let tab = match &event {
            EngineEvent::PageAsk { tab, .. }
            | EngineEvent::BadCertificate { tab, .. }
            | EngineEvent::FormFault { tab, .. } => *tab,
            EngineEvent::PageContext(c) => c.tab,
            // what a page copied belongs to no question: it goes to the browser as it is
            EngineEvent::Copied { .. } => return self.link.send(&HostEvent::Engine(event)),
            _ => return Ok(()),
        };
        if self.tabs.contains_key(&tab) {
            return self.link.send(&HostEvent::Engine(event));
        }
        if let EngineEvent::PageAsk { request, ask, .. } = event {
            use ultar_web::engine::page_ui::{PageAnswer, PageAsk};
            let no = match ask {
                PageAsk::Dialog { .. } => PageAnswer::Dialog {
                    ok: false,
                    text: String::new(),
                },
                PageAsk::Choose { .. } => PageAnswer::Choose(None),
                PageAsk::Files { .. } => PageAnswer::Files(Vec::new()),
            };
            self.engine.answer_page(request.0, &no);
        }
        Ok(())
    }

    /// A permission request as the browser is asked; with nobody to ask it is refused at once.
    fn permission(
        &mut self,
        tab: TabId,
        request: u32,
        kind: u8,
        host: String,
    ) -> Option<EngineEvent> {
        match PermissionKind::from_code(kind) {
            Some(kind) if self.tabs.contains_key(&tab) => Some(EngineEvent::Permission {
                tab,
                request: RequestId(request),
                host,
                kind,
            }),
            _ => {
                self.engine.answer_permission(request, false);
                None
            }
        }
    }

    /// A rendered picture of `tab`: the changed rows go into the shared memory and the browser
    /// is told; a picture nobody needs is acknowledged at once.
    fn picture(&mut self, tab: TabId) -> Result<(), LinkError> {
        let state = self.tabs.get_mut(&tab).map(|t| {
            // the browser still reads the last one: this one goes out with its `FrameDone`
            t.again |= t.waiting;
            (t.visible, t.waiting)
        });
        match state {
            Some((_, true)) => {}
            Some((true, false)) if self.send_picture(tab)? => {
                if let Some(t) = self.tabs.get_mut(&tab) {
                    t.waiting = true;
                }
                // the pixels are in the shared memory now: the engine renders the next picture
                // while the browser shows this one (before, painting waited for the browser's
                // FrameDone – painting, copying and showing one after another let far fewer
                // pictures through than a video has: video stuttered on G1, 17.12.2026). At most
                // one rendered picture waits for the browser.
                self.engine.picture_done(tab);
            }
            // a hidden tab, an unchanged picture, a closed tab: the engine may go on
            _ => self.engine.picture_done(tab),
        }
        Ok(())
    }

    /// Copies the waiting picture; `true` when the browser was told about new rows.
    fn send_picture(&mut self, tab: TabId) -> Result<bool, LinkError> {
        let (Some(picture), Some(t)) = (self.engine.picture(tab), self.tabs.get_mut(&tab)) else {
            return Ok(false);
        };
        let (width, height) = (picture.width(), picture.height());
        let same_size = t
            .frame
            .as_ref()
            .is_some_and(|f| f.width() == width && f.height() == height);
        if !same_size {
            let Some(frame) = FrameBuffer::new(width, height) else {
                return Ok(false);
            };
            let buffer = HostEvent::Buffer(tab, frame.width(), frame.height(), frame.stride());
            self.link.send_with_fd(&buffer, frame.fd())?;
            t.frame = Some(frame);
        }
        let Some(damage) = t
            .frame
            .as_mut()
            .and_then(|f| f.update(&picture, !same_size))
        else {
            return Ok(false);
        };
        self.link
            .send(&HostEvent::Engine(EngineEvent::Frame { tab, damage }))?;
        Ok(true)
    }

    /// A download asks for its file: a new file in the downloads folder, or refused.
    fn download(&mut self, id: u32, url: String, name: &str) -> Result<(), LinkError> {
        let path = self
            .downloads
            .as_deref()
            .and_then(|folder| downloads::free_path(folder, name));
        self.engine.download_to(id, path.as_deref());
        let Some(path) = path else { return Ok(()) };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.link
            .send(&HostEvent::Engine(EngineEvent::DownloadStarted {
                download: DownloadId(id),
                url,
                name,
            }))
    }
}

/// What the engine reports, as the browser's event, where the two are the same thing.
fn plain_event(happened: Happened) -> Option<EngineEvent> {
    Some(match happened {
        Happened::Filter(filter) => EngineEvent::Filter(filter),
        Happened::Navigated {
            tab,
            url,
            can_back,
            can_forward,
        } => EngineEvent::Navigated {
            tab,
            url,
            can_back,
            can_forward,
        },
        Happened::Title { tab, title } => EngineEvent::Title { tab, title },
        Happened::Progress {
            tab,
            loading,
            progress,
        } => EngineEvent::Progress {
            tab,
            loading,
            progress: if progress.is_finite() {
                progress.clamp(0.0, 1.0)
            } else {
                0.0
            },
        },
        Happened::Security { tab, secure } => EngineEvent::Security { tab, secure },
        Happened::DownloadProgress {
            id,
            received,
            total,
        } => EngineEvent::DownloadProgress {
            download: DownloadId(id),
            received,
            total,
        },
        Happened::DownloadFinished { id, ok } => EngineEvent::DownloadFinished {
            download: DownloadId(id),
            ok,
        },
        Happened::NewTab { opener, url } => EngineEvent::NewTab { opener, url },
        Happened::Crashed { tab } => EngineEvent::Crashed { tab },
        Happened::TextField { tab, field } => EngineEvent::TextField { tab, field },
        // these need the host's own state
        Happened::Socket
        | Happened::Frame { .. }
        | Happened::Permission { .. }
        | Happened::DownloadAsked { .. }
        | Happened::Page(_) => return None,
    })
}

/// The tab an event is about, if it is about one.
fn tab_of(event: &EngineEvent) -> Option<TabId> {
    match event {
        EngineEvent::Navigated { tab, .. }
        | EngineEvent::Title { tab, .. }
        | EngineEvent::Progress { tab, .. }
        | EngineEvent::Security { tab, .. }
        | EngineEvent::Frame { tab, .. }
        | EngineEvent::Permission { tab, .. }
        | EngineEvent::Blocked { tab, .. }
        | EngineEvent::TextField { tab, .. }
        | EngineEvent::Crashed { tab } => Some(*tab),
        EngineEvent::NewTab { opener, .. } => Some(*opener),
        _ => None,
    }
}
