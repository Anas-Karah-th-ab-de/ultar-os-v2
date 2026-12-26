//! Panels, menu and dialogs of the window and what their answers do.

use super::ask::SystemAnswer;
use super::{AppError, Browser};
use crate::chrome::panels::{self, DownloadsPanel, SettingsDialog, ShieldPanel, ShieldView};
use crate::engine::{PermissionKind, WebEngine};
use crate::model::permissions::Decision;
use crate::url::SearchEngine;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::ui::NodeId;

/// What is open above the window.
#[derive(Debug, Clone, Default)]
pub enum Overlay {
    /// Nothing.
    #[default]
    None,
    /// The page panel.
    Shield(ShieldPanel),
    /// The download list.
    Downloads(DownloadsPanel),
    /// The settings.
    Settings(SettingsDialog),
    /// The password vault.
    Vault(crate::chrome::vault::VaultPanel),
    /// The bookmarks and the history.
    Library(crate::chrome::library::LibrarySheet),
    /// All tabs.
    Tabs(crate::chrome::tab_list::TabList),
}

impl Overlay {
    /// The dialog node, if one is open.
    pub fn dialog(&self) -> Option<NodeId> {
        match self {
            Overlay::None => None,
            Overlay::Shield(p) => Some(p.dialog),
            Overlay::Downloads(p) => Some(p.dialog),
            Overlay::Settings(d) => Some(d.dialog),
            Overlay::Vault(p) => Some(p.dialog),
            Overlay::Library(p) => Some(p.dialog),
            Overlay::Tabs(p) => Some(p.dialog),
        }
    }

    /// Forgets the open panel (its nodes are gone after a rebuild).
    pub(super) fn forget(&mut self) {
        *self = Overlay::None;
    }
}

impl<E: WebEngine> Browser<E> {
    /// Closes what is open above the window.
    pub fn close_overlay(&mut self) -> Result<(), AppError> {
        let overlay = std::mem::take(&mut self.overlay);
        if let Some(dialog) = overlay.dialog() {
            panels::close(&mut self.ui, dialog);
        }
        Ok(())
    }

    /// What is open stays so when the window gets another width: a panel hangs on the button it
    /// belongs to in the new bars, and the list of a sheet has its room.
    pub(super) fn fit_overlay(&mut self) -> Result<(), AppError> {
        let anchor = match &self.overlay {
            Overlay::Shield(_) | Overlay::Vault(_) => self.chrome.shield,
            Overlay::Downloads(_) => self.chrome.downloads,
            Overlay::Library(sheet) => return Ok(sheet.fit(&mut self.ui)?),
            Overlay::Tabs(list) => return Ok(list.fit(&mut self.ui)?),
            Overlay::Settings(_) | Overlay::None => return Ok(()),
        };
        if let Some(panel) = self.overlay.dialog() {
            self.ui.open_panel(panel, anchor)?;
            self.ui.invalidate_layout();
        }
        Ok(())
    }

    fn shield_view(&self) -> Option<ShieldView> {
        let tab = self.state.tabs.active()?;
        let host = crate::url::host_of(&tab.url)?;
        let store = if tab.private {
            &self.state.private_permissions
        } else {
            &self.state.permissions
        };
        let tls = crate::url::is_secure(&tab.url);
        // (WebKit gives none of these rights to a page without TLS: of a device in the home
        // network, which seldom has it, only those are listed that were decided)
        let plain = !tls && self.at_home(tab).is_some();
        let rights = PermissionKind::ALL.map(|k| (k, store.get(&host, k)));
        let listed = |(_, d): &(PermissionKind, Decision)| !plain || *d != Decision::Ask;
        let home = self.home_kept(tab);
        Some(ShieldView {
            rights: rights.into_iter().filter(listed).collect(),
            filter: self.engine.filter(),
            site_on: self.state.settings.protects(&host),
            // (the gate of the home network lets nothing of such a page out: there is no count)
            blocked: tab.blocked.filter(|_| home.is_none()),
            secure: tab.secure,
            home,
            tls,
            host,
        })
    }

    /// Opens the page panel (`browser.shield`). It switches nothing by itself. Without a site
    /// (the start page, a file) there is no page panel: the settings with the protection for
    /// every page open instead.
    pub fn open_shield(&mut self) -> Result<(), AppError> {
        self.close_overlay()?;
        self.whole_bar()?;
        match self.shield_view() {
            Some(view) => {
                let panel = panels::open_shield(&mut self.ui, self.chrome.shield, &view)?;
                self.overlay = Overlay::Shield(panel);
                Ok(())
            }
            None => self.open_settings(),
        }
    }

    /// Opens the download list (`browser.downloads`).
    pub fn open_downloads(&mut self) -> Result<(), AppError> {
        self.close_overlay()?;
        self.whole_bar()?;
        let panel = panels::open_downloads(
            &mut self.ui,
            self.chrome.downloads,
            self.state.downloads.list(),
        )?;
        self.overlay = Overlay::Downloads(panel);
        Ok(())
    }

    /// Opens the settings.
    pub fn open_settings(&mut self) -> Result<(), AppError> {
        self.close_overlay()?;
        let filter = self.engine.filter();
        let dialog = panels::open_settings(&mut self.ui, &self.state.settings, filter)?;
        self.overlay = Overlay::Settings(dialog);
        Ok(())
    }

    /// The engine's list against ads and trackers is at work now, or it cannot be used: the
    /// window says so, and an open switch of the protection is the new one.
    pub(super) fn filter_changed(&mut self) -> Result<(), AppError> {
        let open = self.overlay.clone();
        if !matches!(open, Overlay::Shield(_) | Overlay::Settings(_)) {
            return Ok(());
        }
        self.close_overlay()?;
        self.refresh()?;
        match open {
            Overlay::Shield(_) => self.open_shield(),
            _ => self.open_settings(),
        }
    }

    /// Asks the system dialog about the next waiting permission request when no question is
    /// on its way (OFFEN-PLAN 7.11). A request that cannot be asked is refused at once.
    pub(super) fn show_next_prompt(&mut self) -> Result<(), AppError> {
        while self.outside.asking.is_none() && !self.home_asks() {
            let Some(pending) = self.state.prompts.pop_front() else {
                return Ok(());
            };
            if self.outside.asker.start(&pending.host, pending.kind) {
                self.outside.asking = Some(pending);
            } else {
                self.engine.answer_permission(pending.request, false)?;
            }
        }
        Ok(())
    }

    /// Takes the system dialog's answer, if it came: the engine is answered, "always" is kept
    /// for the site (in a private tab only until the window closes), then the next request is
    /// asked about. "No" is not kept: the site may ask again.
    pub(super) fn take_answer(&mut self) -> Result<(), AppError> {
        if self.outside.asking.is_none() {
            return Ok(());
        }
        let Some(answer) = self.outside.asker.poll() else {
            return Ok(());
        };
        let Some(pending) = self.outside.asking.take() else {
            return Ok(());
        };
        // the tab may have closed while the person was asked
        let tab = self
            .state
            .tabs
            .list()
            .iter()
            .find(|t| t.engine == pending.tab)
            .map(|t| t.private);
        let Some(private) = tab else {
            return self.show_next_prompt();
        };
        let allow = answer != SystemAnswer::Deny;
        self.engine.answer_permission(pending.request, allow)?;
        if answer == SystemAnswer::Always {
            if private {
                self.state
                    .private_permissions
                    .set(&pending.host, pending.kind, Decision::Allow);
            } else {
                self.state
                    .permissions
                    .set(&pending.host, pending.kind, Decision::Allow);
                self.save()?;
            }
        }
        self.show_next_prompt()
    }

    /// Handles an action inside the open overlay; `false` when it was not one.
    pub(super) fn overlay_action(&mut self, action: &Action) -> Result<bool, AppError> {
        let node = action.node;
        match self.overlay.clone() {
            Overlay::None => return Ok(false),
            _ if action.kind == ActionKind::Closed && Some(node) == self.overlay.dialog() => {
                self.close_overlay()?;
            }
            Overlay::Shield(p) => return self.shield_action(&p, action),
            Overlay::Downloads(p) => return self.downloads_action(&p, action),
            Overlay::Settings(d) => return self.settings_action(&d, action),
            Overlay::Vault(p) => return self.vault_action(&p, action),
            Overlay::Library(p) => return self.library_action(&p, action),
            Overlay::Tabs(p) => return self.tabs_action(&p, action),
        }
        Ok(true)
    }

    fn shield_action(&mut self, p: &ShieldPanel, action: &Action) -> Result<bool, AppError> {
        let Some(tab) = self.state.tabs.active().cloned() else {
            return Ok(false);
        };
        let Some(host) = crate::url::host_of(&tab.url) else {
            return Ok(false);
        };
        match action.kind {
            ActionKind::Toggled(on) if action.node == p.site => {
                self.state.settings.set_site_protection(&host, on);
                self.engine
                    .set_protection(tab.engine, self.state.settings.protects(&host))?;
                self.save()?;
                self.engine.reload(tab.engine)?;
                self.close_overlay()?;
                self.refresh()?;
            }
            ActionKind::Toggled(on) if Some(action.node) == p.home => self.keep_home(&tab, on)?,
            ActionKind::Selected(i) => {
                let Some((_, kind)) = p.rights.iter().find(|(n, _)| *n == action.node) else {
                    return Ok(false);
                };
                let decision = crate::model::permissions::Decision::ALL
                    .get(i)
                    .copied()
                    .unwrap_or_default();
                if tab.private {
                    self.state.private_permissions.set(&host, *kind, decision);
                } else {
                    self.state.permissions.set(&host, *kind, decision);
                    self.save()?;
                }
            }
            ActionKind::Activated if action.node == p.close => self.close_overlay()?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn downloads_action(&mut self, p: &DownloadsPanel, action: &Action) -> Result<bool, AppError> {
        if action.kind != ActionKind::Activated {
            return Ok(false);
        }
        let find = |list: &[(NodeId, crate::engine::DownloadId)]| {
            list.iter()
                .find(|(n, _)| *n == action.node)
                .map(|(_, d)| *d)
        };
        if let Some(id) = find(&p.cancel) {
            self.engine.cancel_download(id)?;
            self.state.downloads.cancel(id);
            self.open_downloads()?;
        } else if let Some(id) = find(&p.open) {
            self.close_overlay()?;
            self.open_download(id)?;
        } else if let Some(id) = find(&p.show) {
            self.show_download(id)?;
        } else if Some(action.node) == p.clear {
            self.state.downloads.clear_finished();
            self.open_downloads()?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    fn settings_action(&mut self, d: &SettingsDialog, action: &Action) -> Result<bool, AppError> {
        match action.kind {
            ActionKind::Selected(i) if action.node == d.search => {
                if let Some(engine) = SearchEngine::ALL.get(i) {
                    self.state.settings.search = *engine;
                }
            }
            ActionKind::Toggled(on) if action.node == d.protection => {
                self.state.settings.protection = on;
                let tabs: Vec<_> = self
                    .state
                    .tabs
                    .list()
                    .iter()
                    .map(|t| (t.engine, crate::url::host_of(&t.url)))
                    .collect();
                for (id, host) in tabs {
                    let on = host.map_or(self.state.settings.protection, |h| {
                        self.state.settings.protects(&h)
                    });
                    self.engine.set_protection(id, on)?;
                }
            }
            ActionKind::Toggled(on) if action.node == d.tor => {
                self.state.settings.tor = on;
                self.notify("web.settings.tor-restart");
            }
            ActionKind::Activated if action.node == d.clear => {
                return self.clear_history().map(|()| true);
            }
            ActionKind::Activated if action.node == d.close => {
                self.close_overlay()?;
                self.save()?;
                self.refresh()?;
                return Ok(true);
            }
            _ => return Ok(false),
        }
        self.save()?;
        Ok(true)
    }
}
