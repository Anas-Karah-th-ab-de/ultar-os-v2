//! What the engine reports.

use super::actions::NOTHING;
use super::{AppError, Browser, Pending, MAX_PENDING_PROMPTS};
use crate::engine::{
    DownloadId, EngineError, EngineEvent, PermissionKind, RequestId, TabId, WebEngine,
};
use crate::model::permissions::Decision;
use crate::model::tabs::By;
use crate::privacy::gate::sites::Why;
use crate::privacy::guard::{self, Blocked};
use std::time::Duration;

impl<E: WebEngine> Browser<E> {
    /// Takes the engine's events (waiting up to `timeout`) and applies them. A button that is held
    /// keeps what it stands for – a tab at its place, "Stop" while the page loads –: only the
    /// pictures of the page go on. While a menu is open the window stays as it is.
    pub fn pump(&mut self, timeout: Option<Duration>) -> Result<(), AppError> {
        let mut events = std::mem::take(&mut self.outside.told);
        events.extend(self.engine.poll(timeout)?);
        let (held, busy) = (self.ui.is_held(), self.ui.is_busy());
        let (events, told) = events.into_iter().partition(|e| match e {
            EngineEvent::Frame { .. } => true,
            EngineEvent::NewTab { .. } => !busy,
            _ => !held,
        });
        self.outside.told = told;
        let events: Vec<EngineEvent> = events;
        self.outside.late.want_if(!events.is_empty());
        // (one that fails takes none of the others with it)
        let mut done = Ok(());
        for event in events {
            done = done.and(self.engine_event(event));
        }
        if !self.closed && self.outside.late.take(&self.ui) {
            self.refresh()?;
        }
        self.take_file()?;
        if let Some(e) = self.handoff.failed() {
            self.notify(e.key());
        }
        done.and(self.answers())
    }

    /// Something went wrong: the window goes on, for all tabs would go with it. An engine host
    /// that is gone, or that sends what no host may, is said once ([`Browser::engine_lost`]);
    /// that something could not be kept is said, too; the rest stands in the log.
    pub fn goes_on(&mut self, error: &AppError) {
        use EngineError::{Disconnected, Io, Protocol};
        if matches!(error, AppError::Engine(Disconnected | Io(_) | Protocol(_))) {
            return self.engine_lost();
        }
        let line = format!("ultar-web: {error}\n");
        let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
        if matches!(error, AppError::Store(_)) {
            self.notify("web.unsaved");
        }
    }

    /// Applies one engine event.
    pub fn engine_event(&mut self, event: EngineEvent) -> Result<(), AppError> {
        match event {
            EngineEvent::Navigated {
                tab,
                url,
                can_back,
                can_forward,
            } => self.navigated(tab, url, can_back, can_forward)?,
            event @ (EngineEvent::Title { .. }
            | EngineEvent::Progress { .. }
            | EngineEvent::Security { .. }
            | EngineEvent::Blocked { .. }) => self.tab_state(event)?,
            EngineEvent::Frame { tab, damage } => self.frame_arrived(tab, damage)?,
            EngineEvent::BadCertificate {
                tab,
                url,
                certificate,
            } => self.bad_certificate(tab, url, certificate)?,
            EngineEvent::FormFault { tab, fault } => self.form_fault(tab, &fault),
            EngineEvent::Permission {
                tab,
                request,
                host,
                kind,
            } => self.permission(tab, request, host, kind)?,
            event @ (EngineEvent::DownloadStarted { .. }
            | EngineEvent::DownloadProgress { .. }
            | EngineEvent::DownloadFinished { .. }) => self.download_event(event),
            EngineEvent::NewTab { opener, url } => self.open_from(opener, &url)?,
            EngineEvent::TextField { tab, field } => self.page_text_field(tab, field),
            EngineEvent::PageAsk { tab, request, ask } => self.page_ask(tab, request, ask)?,
            EngineEvent::PageContext(c) => self.page_context(c)?,
            EngineEvent::Copied { text } => self.copied(text),
            EngineEvent::Filter(_) => self.filter_changed()?,
            EngineEvent::Crashed { tab } => {
                self.page_text_field(tab, None);
                if let Some(t) = self.state.tabs.by_engine(tab) {
                    t.crashed = true;
                    t.loading = false;
                    // an engine that loads no page at all says why; a reload would not help
                    let key = self.engine.unable().unwrap_or("web.crashed");
                    self.notify(key);
                }
            }
        }
        Ok(())
    }

    fn download_event(&mut self, event: EngineEvent) {
        match event {
            EngineEvent::DownloadStarted {
                download,
                url,
                name,
            } => {
                self.state.downloads.start(download, &url, &name);
                self.save_started(download, &url);
            }
            EngineEvent::DownloadProgress {
                download,
                received,
                total,
            } => self.state.downloads.progress(download, received, total),
            EngineEvent::DownloadFinished { download, ok } => {
                self.state.downloads.finish(download, ok);
                if !self.save_finished(download, ok) && ok {
                    self.readable_download(download);
                }
            }
            _ => {}
        }
    }

    /// A finished download readable for the system services that open it (the service for
    /// programs of other systems installs a `.deb` from the downloads area): the engine writes
    /// under the cell's umask, which left „cannot install this file from here“ (G1, 18.12.2026);
    /// the files group writes too: Files renames, moves and trashes it.
    fn readable_download(&self, download: DownloadId) {
        use std::os::unix::fs::PermissionsExt;
        let Some(paths) = self.paths.as_ref() else {
            return;
        };
        if let Some(path) = self.state.downloads.path(&paths.downloads, download) {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o664));
        }
    }

    /// Title, progress, connection state and blocked count of a tab.
    fn tab_state(&mut self, event: EngineEvent) -> Result<(), AppError> {
        let (EngineEvent::Title { tab, .. }
        | EngineEvent::Progress { tab, .. }
        | EngineEvent::Security { tab, .. }
        | EngineEvent::Blocked { tab, .. }) = event
        else {
            return Ok(());
        };
        // (of the empty page behind a refused address)
        if self.is_refused(tab) {
            return Ok(());
        }
        match event {
            EngineEvent::Title { tab, title } => {
                if let Some(t) = self.state.tabs.by_engine(tab) {
                    t.title = title.chars().take(512).collect();
                    if !t.private {
                        let (url, title) = (t.url.clone(), t.title.clone());
                        self.state.history.set_title(&url, &title);
                    }
                }
            }
            EngineEvent::Progress {
                tab,
                loading,
                progress,
            } => {
                if let Some(t) = self.state.tabs.by_engine(tab) {
                    t.loading = loading;
                    t.progress = progress;
                    // reloaded, and the site was not reached: the engine still shows the page
                    // of before
                    if !loading {
                        let anew = std::mem::take(&mut t.asked.anew);
                        return self.not_reached(tab, anew);
                    }
                }
            }
            EngineEvent::Security { tab, secure } => {
                if let Some(t) = self.state.tabs.by_engine(tab) {
                    t.secure = secure;
                }
            }
            EngineEvent::Blocked { tab, count } => {
                if let Some(t) = self.state.tabs.by_engine(tab) {
                    t.blocked = Some(count);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn navigated(
        &mut self,
        tab: TabId,
        url: String,
        can_back: bool,
        can_forward: bool,
    ) -> Result<(), AppError> {
        let Some(t) = self.state.tabs.by_engine(tab) else {
            self.behind_moved(tab, can_back);
            return Ok(());
        };
        if t.refused.is_some() {
            (t.can_back, t.can_forward) = (can_back, can_forward);
            // back at the page before without being told to: the engine gave the address up. That
            // page ends, as with every other address; "Back" leads to it
            if ![NOTHING, "", t.url.as_str()].contains(&url.as_str()) {
                self.engine.load(tab, NOTHING)?;
            }
            return Ok(());
        }
        // (late word of the empty page behind an address the person has left for the start page)
        if t.on_start_page() && url == NOTHING {
            return Ok(());
        }
        // the same with a site that the gate did not reach. (Over TLS: a plain request gets a
        // page of the gate that says so)
        if (t.loading || url.is_empty()) && url != t.url {
            self.not_reached(tab, true)?;
        }
        let refused = self.is_refused(tab);
        let Some(t) = self.state.tabs.by_engine(tab).filter(|_| !refused) else {
            return Ok(());
        };
        // (an address the window did not ask for is one a page wants)
        let by = if url == t.url { t.asked.by } else { By::Page };
        if !t.loading {
            t.asked = t.asked.told(url == t.url);
        }
        t.asked.by = by;
        // the engine gave the address up (its page process did not start or ended at once): keep
        // the address the person asked for and say why, with the engine's last line – an empty
        // address showed the start page again as if nothing had been asked (G1, 15.12.2026)
        if url.is_empty() && !t.url.is_empty() {
            self.given_up(tab);
            return Ok(());
        }
        t.url = url.clone();
        t.can_back = can_back;
        t.can_forward = can_forward;
        t.blocked = None;
        let (private, title) = (t.private, t.title.clone());
        if self.led_home(tab, &url) {
            return Ok(());
        }
        if !private && crate::url::host_of(&url).is_some() {
            self.state.history.visit(&url, &title);
            self.note_visit()?;
        }
        Ok(())
    }

    /// A link of a page, or a site that sends the browser on into the home network: the gate
    /// refuses it (over TLS without a word), here stands why. (The gate of a device opened there
    /// refuses whatever is not this device, and says so itself.)
    fn led_home(&mut self, tab: TabId, url: &str) -> bool {
        let shown = self.state.tabs.by_engine(tab).cloned();
        let home = shown.is_some_and(|t| self.at_home(&t).is_some());
        let led = guard::check(url) == Err(Blocked::Local) && !home;
        let why = self.why_local(url);
        if let Some(t) = self.state.tabs.by_engine(tab).filter(|_| led) {
            t.refuse(why);
        }
        led
    }

    fn is_refused(&mut self, tab: TabId) -> bool {
        let tab = self.state.tabs.by_engine(tab);
        tab.is_some_and(|t| t.refused.is_some())
    }

    /// The engine is done with the page of `tab`. If the gate did not get to its site, the window
    /// says so in place of what the engine shows: an empty page, or the one of before. Without
    /// `all` only what was refused counts, not what did not answer: what the engine shows then
    /// can come out of its store, or it is the gate's page that says so.
    fn not_reached(&mut self, tab: TabId, all: bool) -> Result<(), AppError> {
        let shown = self.state.tabs.by_engine(tab).cloned();
        let why = shown.and_then(|t| self.why_not_reached(&t));
        let why = why.filter(|why| all || *why != Why::Unreachable);
        if let (Some(why), Some(t)) = (why, self.state.tabs.by_engine(tab)) {
            t.refuse(why);
            self.engine.load(tab, NOTHING)?;
            self.refused_home(tab)?;
        }
        Ok(())
    }

    /// Says that the engine gave the address of `tab` up, with its last line.
    fn given_up(&mut self, tab: TabId) {
        if let Some(t) = self.state.tabs.by_engine(tab) {
            (t.loading, t.crashed) = (false, true);
        }
        let why = self.engine.last_words();
        let _ = std::io::Write::write_fmt(
            &mut std::io::stderr(),
            format_args!(
                "ultar-web: the engine gave the address up: {}\n",
                why.as_deref().unwrap_or("-")
            ),
        );
        self.toast_id = self.toast_id.wrapping_add(1);
        let text = format!(
            "{}{}",
            self.ui.translator().t("web.crashed"),
            why.map(|w| format!(" – {w}")).unwrap_or_default()
        );
        let toast = ultar_ui::widgets::Toast::new(
            self.toast_id,
            ultar_ui::widgets::Tone::Danger,
            ultar_ui::widgets::Label::data(&text),
        );
        let _ = self.ui.show_toast(toast);
    }

    fn permission(
        &mut self,
        tab: TabId,
        request: RequestId,
        host: String,
        kind: PermissionKind,
    ) -> Result<(), AppError> {
        let private = self
            .state
            .tabs
            .list()
            .iter()
            .any(|t| t.engine == tab && t.private);
        let store = if private {
            &self.state.private_permissions
        } else {
            &self.state.permissions
        };
        match store.get(&host, kind) {
            Decision::Allow => self.engine.answer_permission(request, true)?,
            Decision::Block => self.engine.answer_permission(request, false)?,
            Decision::Ask if self.state.prompts.len() >= MAX_PENDING_PROMPTS => {
                self.engine.answer_permission(request, false)?
            }
            Decision::Ask => self.state.prompts.push_back(Pending {
                tab,
                request,
                host,
                kind,
            }),
        }
        Ok(())
    }

    /// A page asked for a new tab: opens it after its opener, with the opener's privacy. Another
    /// page of the same device in the home network is one the person has allowed.
    fn open_from(&mut self, opener: TabId, url: &str) -> Result<(), AppError> {
        let Ok(target) = crate::url::resolve(url, self.state.settings.search) else {
            return Ok(());
        };
        if target.searched {
            return Ok(());
        }
        let private = self
            .state
            .tabs
            .list()
            .iter()
            .any(|t| t.engine == opener && t.private);
        let by = match self.same_device(opener, &target.url) {
            true => By::Person,
            false => By::Page,
        };
        if let Some(i) = self.state.tabs.index_of(opener) {
            self.state.tabs.select(i);
        }
        match self.opens_tab(private)? {
            true => self.load_for(&target.url, by),
            false => self.refresh(),
        }
    }
}
