//! Keeping logins (OFFEN-PLAN 11.8): "Save a login for this page", "Change password" and "Make a
//! new vault" in the vault panel. The file is written on a thread of its own
//! (`model::vault_write`: nothing in it gets lost, the state before stays beside it); a refusal
//! leaves the form with what was typed. A login is kept only for a page over https, for exactly
//! its host.

use super::vault::Stage;
use super::{AppError, Browser, Overlay};
use crate::chrome::vault::VaultPanel;
use crate::chrome::vault_forms::{LoginForm, NewForm};
use crate::engine::WebEngine;
use crate::model::vault::{Vault, VaultError};
use crate::model::vault_write::{self, NewLogin, MIN_MASTER};
use std::path::PathBuf;
use std::sync::mpsc;
use ultar_ui::event::{Action, ActionKind};
use zeroize::Zeroizing;

/// The file of an open vault and what opens it: another change needs both.
#[derive(Clone)]
pub(super) struct Source {
    pub(super) path: PathBuf,
    pub(super) master: Zeroizing<String>,
}

/// An open vault.
#[derive(Clone)]
pub(super) struct Opened {
    pub(super) vault: Vault,
    pub(super) source: Option<Source>,
}

/// The form for a login with what was typed so far.
#[derive(Clone, Default)]
pub(super) struct Form {
    pub(super) host: String,
    pub(super) user: String,
    pub(super) password: Zeroizing<String>,
    /// Only the password changes.
    pub(super) change: bool,
    /// The password was made here.
    pub(super) made: bool,
}

/// The form in place of the list.
#[derive(Clone, Default)]
pub(super) enum Sheet {
    #[default]
    None,
    /// A login for the page, or another password for one.
    Login(Form),
    /// A new vault.
    New,
}

impl<E: WebEngine> Browser<E> {
    /// Where a new vault is made; `None` when there is one already.
    pub(super) fn new_vault_file(&self) -> Option<PathBuf> {
        let own = self.vault.own.as_ref()?;
        let name = self.ui.translator().t("web.vault.file_name").into_owned();
        let path = own.join(format!("{name}.kdbx"));
        std::fs::symlink_metadata(&path).is_err().then_some(path)
    }

    /// An action of one of the forms, or one that opens them; `false` when it was none.
    pub(super) fn vault_form(&mut self, p: &VaultPanel, a: &Action) -> Result<bool, AppError> {
        let go = match a.kind {
            ActionKind::Activated => false,
            ActionKind::Submitted => true,
            _ => return Ok(false),
        };
        if let Some(form) = &p.login {
            return self.login_form(form, a.node, go);
        }
        if let Some(form) = &p.new {
            return self.new_form(form, a.node, go);
        }
        if Some(a.node) == p.add {
            self.vault.sheet = match &self.vault.stage {
                Stage::Open(..) => Sheet::Login(Form {
                    host: self.vault_host().unwrap_or_default(),
                    ..Form::default()
                }),
                _ => Sheet::New,
            };
        } else if let Some((_, i)) = p.change.iter().find(|(n, _)| *n == a.node) {
            let Stage::Open(o, _) = &self.vault.stage else {
                return Ok(false);
            };
            let Some(login) = o.vault.get(*i) else {
                return Ok(false);
            };
            self.vault.sheet = Sheet::Login(Form {
                host: login.host.clone(),
                user: login.user.clone(),
                change: true,
                ..Form::default()
            });
        } else {
            return Ok(false);
        }
        self.vault.error = None;
        self.open_vault()?;
        Ok(true)
    }

    fn login_form(
        &mut self,
        f: &LoginForm,
        node: ultar_ui::ui::NodeId,
        go: bool,
    ) -> Result<bool, AppError> {
        let Sheet::Login(mut form) = self.vault.sheet.clone() else {
            return Ok(false);
        };
        if let Some(user) = f.user {
            form.user = self.ui.text(user)?.trim().to_owned();
        }
        form.password = Zeroizing::new(self.ui.text(f.password)?.to_owned());
        self.vault.error = None;
        if node == f.cancel {
            self.vault.sheet = Sheet::None;
        } else if node == f.make {
            if let Some(password) = vault_write::made() {
                (form.password, form.made) = (password, true);
            }
            self.vault.sheet = Sheet::Login(form);
        } else if node == f.save || go {
            let whole = !form.host.is_empty() && !form.password.is_empty();
            let whole = whole && (form.change || !form.user.is_empty());
            self.vault.sheet = Sheet::Login(form.clone());
            if whole {
                self.keep(&form);
            } else {
                self.vault.error = Some("web.vault.missing");
            }
        } else {
            return Ok(false);
        }
        self.open_vault()?;
        Ok(true)
    }

    /// Writes the login of `form` on a thread; the vault stays as it was until it is done.
    fn keep(&mut self, form: &Form) {
        let Stage::Open(opened, _) = &self.vault.stage else {
            return;
        };
        let Some(source) = opened.source.clone() else {
            return;
        };
        let before = Some(Box::new(opened.clone()));
        let login = NewLogin {
            host: form.host.clone(),
            user: form.user.clone(),
            password: form.password.clone(),
        };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let kept = vault_write::keep(&source.path, &source.master, &login);
            let _ = tx.send(kept.map(|vault| Opened {
                vault,
                source: Some(source),
            }));
        });
        self.vault.stage = Stage::Working(rx, before);
    }

    fn new_form(
        &mut self,
        f: &NewForm,
        node: ultar_ui::ui::NodeId,
        go: bool,
    ) -> Result<bool, AppError> {
        self.vault.error = None;
        if node == f.cancel {
            self.vault.sheet = Sheet::None;
        } else if node == f.create || go {
            let master = Zeroizing::new(self.ui.text(f.master)?.to_owned());
            let again = Zeroizing::new(self.ui.text(f.again)?.to_owned());
            if master.chars().count() < MIN_MASTER {
                self.vault.error = Some("web.vault.err.short");
            } else if master != again {
                self.vault.error = Some("web.vault.err.differ");
            } else if let Some(path) = self.new_vault_file() {
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let made = vault_write::create(&path, &master);
                    let _ = tx.send(made.map(|vault| Opened {
                        vault,
                        source: Some(Source { path, master }),
                    }));
                });
                self.vault.stage = Stage::Working(rx, None);
            }
        } else {
            return Ok(false);
        }
        self.open_vault()?;
        Ok(true)
    }

    /// The thread is done: the vault as it is now, or what was open before with the reason.
    pub(super) fn vault_worked(
        &mut self,
        result: Result<Opened, VaultError>,
    ) -> Result<(), AppError> {
        let now = self.vault.now_ms;
        let Stage::Working(_, before) = std::mem::take(&mut self.vault.stage) else {
            return Ok(());
        };
        let kept = before.is_some();
        match (result, before) {
            (Ok(opened), _) => {
                self.vault.chosen = opened.source.as_ref().map(|s| s.path.clone());
                self.vault.stage = Stage::Open(opened, now);
                (self.vault.error, self.vault.sheet) = (None, Sheet::None);
                if kept {
                    self.notify("web.vault.saved");
                }
            }
            (Err(e), before) => {
                self.vault.error = Some(e.key());
                self.vault.stage = before.map_or(Stage::Locked, |o| Stage::Open(*o, now));
            }
        }
        if matches!(self.overlay, Overlay::Vault(_)) {
            self.open_vault()?;
        }
        Ok(())
    }
}
