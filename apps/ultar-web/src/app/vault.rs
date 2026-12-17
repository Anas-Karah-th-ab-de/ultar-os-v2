//! The password vault of the window (`model::vault`, `chrome::vault`): opened from a KeePass
//! file with its master password – the key is derived on its own thread, the window stays
//! responsive – and locked again by "Lock", after [`IDLE_MS`] without use, and with the window.
//!
//! A login is only ever typed into the page, never put on the clipboard: into the page's focused
//! field, only over https, only on the login's own host or a host below it, the password only
//! into a password field and the user name never into one. So a look-alike site, a page without
//! encryption or a field the person did not choose gets nothing.

use super::{AppError, Browser, Overlay};
use crate::chrome::vault::{self as panel, VaultPanel, VaultView};
use crate::engine::WebEngine;
use crate::model::vault::{self, Vault, VaultError};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use ultar_ui::event::{Action, ActionKind};
use zeroize::Zeroizing;

/// The vault locks after this long without use.
pub const IDLE_MS: u64 = 5 * 60 * 1000;
/// Kind code of a password field (`ultar-ime`).
const PASSWORD_FIELD: u8 = 2;

/// Where the vault stands.
#[derive(Default)]
enum Stage {
    /// Locked.
    #[default]
    Locked,
    /// The key is being derived.
    Opening(Receiver<Result<Vault, VaultError>>),
    /// Open since the last use at this time.
    Open(Vault, u64),
}

/// The vault of the window.
#[derive(Default)]
pub(super) struct Passwords {
    stage: Stage,
    /// The folders searched for vault files.
    folders: Vec<PathBuf>,
    /// The chosen file.
    chosen: Option<PathBuf>,
    /// Why the last opening failed.
    error: Option<VaultError>,
    /// The window's clock at the last tick.
    now_ms: u64,
}

impl std::fmt::Debug for Passwords {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Passwords")
            .field("open", &matches!(self.stage, Stage::Open(..)))
            .finish_non_exhaustive()
    }
}

impl Passwords {
    pub(super) fn set_folders(&mut self, folders: Vec<PathBuf>) {
        self.folders = folders;
    }
}

impl<E: WebEngine> Browser<E> {
    /// The folders searched for KeePass files (by default `Documents` beside the Downloads
    /// folder, and the Downloads folder).
    pub fn set_vault_folders(&mut self, folders: Vec<PathBuf>) {
        self.vault.set_folders(folders);
    }

    /// Opens a vault without its file (tests, other places).
    pub fn set_vault(&mut self, v: Vault) {
        self.vault.stage = Stage::Open(v, self.vault.now_ms);
    }

    /// `true` while the vault is open.
    pub fn vault_open(&self) -> bool {
        matches!(self.vault.stage, Stage::Open(..))
    }

    /// The page's host when a login may be typed into it: a site over https.
    fn vault_host(&self) -> Option<String> {
        let tab = self.state.tabs.active()?;
        let https = tab.secure && crate::url::is_secure(&tab.url);
        https.then(|| crate::url::host_of(&tab.url)).flatten()
    }

    /// Opens the vault panel (menu: Passwords).
    pub fn open_vault(&mut self) -> Result<(), AppError> {
        self.close_overlay()?;
        let host = self.vault_host();
        let files;
        let view = match &self.vault.stage {
            Stage::Locked => {
                files = vault::files(&self.vault.folders);
                if self.vault.chosen.is_none() && files.len() == 1 {
                    self.vault.chosen = files.first().cloned();
                }
                VaultView::Locked {
                    files: &files,
                    chosen: self.vault.chosen.as_deref(),
                    error: self.vault.error.map(VaultError::key),
                }
            }
            Stage::Opening(_) => VaultView::Opening,
            Stage::Open(v, _) => VaultView::Open {
                logins: host.as_deref().map_or_else(Vec::new, |h| {
                    v.for_host(h)
                        .into_iter()
                        .filter_map(|i| v.get(i).map(|l| (i, l)))
                        .collect()
                }),
                host: host.as_deref(),
            },
        };
        let p = panel::open_vault(&mut self.ui, self.chrome.shield, &view)?;
        self.overlay = Overlay::Vault(p);
        Ok(())
    }

    /// Locks the vault: the logins are dropped (their passwords zeroed).
    pub fn lock_vault(&mut self) {
        self.vault.stage = Stage::Locked;
    }

    /// The window's clock: an opening that finished is taken, an idle vault is locked.
    pub(super) fn vault_tick(&mut self, now_ms: u64) -> Result<(), AppError> {
        self.vault.now_ms = now_ms;
        match &self.vault.stage {
            Stage::Opening(rx) => {
                let result = match rx.try_recv() {
                    Ok(r) => r,
                    Err(TryRecvError::Empty) => return Ok(()),
                    Err(TryRecvError::Disconnected) => Err(VaultError::Format),
                };
                match result {
                    Ok(v) => {
                        self.vault.error = None;
                        self.vault.stage = Stage::Open(v, now_ms);
                    }
                    Err(e) => {
                        self.vault.error = Some(e);
                        self.vault.stage = Stage::Locked;
                    }
                }
                if matches!(self.overlay, Overlay::Vault(_)) {
                    self.open_vault()?;
                }
            }
            Stage::Open(_, used) if now_ms.saturating_sub(*used) >= IDLE_MS => {
                self.lock_vault();
                if matches!(self.overlay, Overlay::Vault(_)) {
                    self.close_overlay()?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Waits for an opening on its way (tests: the key is derived on its own thread).
    pub fn wait_vault(&mut self) -> Result<(), AppError> {
        for _ in 0..2000 {
            if !matches!(self.vault.stage, Stage::Opening(_)) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.vault_tick(self.vault.now_ms)?;
        }
        Ok(())
    }

    /// An action in the vault panel; `false` when it was not one.
    pub(super) fn vault_action(&mut self, p: &VaultPanel, a: &Action) -> Result<bool, AppError> {
        let submitted = a.kind == ActionKind::Submitted && Some(a.node) == p.password;
        if a.kind != ActionKind::Activated && !submitted {
            return Ok(false);
        }
        if let Some((_, f)) = p.files.iter().find(|(n, _)| *n == a.node) {
            self.vault.chosen = Some(f.clone());
            self.vault.error = None;
            self.open_vault()?;
        } else if submitted || Some(a.node) == p.unlock {
            self.unlock(p)?;
        } else if let Some((_, i)) = p.user.iter().find(|(n, _)| *n == a.node) {
            self.fill(*i, false)?;
        } else if let Some((_, i)) = p.pass.iter().find(|(n, _)| *n == a.node) {
            self.fill(*i, true)?;
        } else if Some(a.node) == p.lock {
            self.lock_vault();
            self.close_overlay()?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// Unlock: the master password leaves the field at once; the key is derived on its own
    /// thread.
    fn unlock(&mut self, p: &VaultPanel) -> Result<(), AppError> {
        let (Some(field), Some(path)) = (p.password, self.vault.chosen.clone()) else {
            return Ok(());
        };
        let master = Zeroizing::new(self.ui.text(field)?.to_string());
        self.ui.set_text(field, "")?;
        if master.is_empty() {
            return Ok(());
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(Vault::open_file(&path, &master));
        });
        self.vault.stage = Stage::Opening(rx);
        self.open_vault()
    }

    /// Types the user name or the password of login `i` into the page's focused field, when it
    /// may: see the module's rules.
    fn fill(&mut self, i: usize, password: bool) -> Result<(), AppError> {
        let host = self.vault_host();
        let field = self.state.tabs.active().and_then(|t| t.text_field);
        let Stage::Open(v, used) = &mut self.vault.stage else {
            return Ok(());
        };
        let Some(login) = v.get(i) else {
            return Ok(());
        };
        if !host.is_some_and(|h| vault::fits(&login.host, &h)) {
            self.notify("web.vault.not_here");
            return Ok(());
        }
        let fits_field = field.is_some_and(|k| (k == PASSWORD_FIELD) == password);
        if !fits_field {
            let key = if password {
                "web.vault.no_pass_field"
            } else {
                "web.vault.no_user_field"
            };
            self.notify(key);
            return Ok(());
        }
        *used = self.vault.now_ms;
        let value = Zeroizing::new(if password {
            login.password().to_owned()
        } else {
            login.user.clone()
        });
        self.close_overlay()?;
        if let Some(page) = self.chrome.page {
            self.ui.focus(page)?;
        }
        self.text(&value)
    }
}
