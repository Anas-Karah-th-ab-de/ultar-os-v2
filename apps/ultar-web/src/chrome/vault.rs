//! The panel of the password vault (`web.menu.passwords`): while it is locked the KeePass files
//! found and the master password; while it is open the logins for the page's site, each with
//! "fill in user name" and "fill in password", and "Lock". A login for the page is kept, or its
//! password changed, in a form of the same panel; without a vault a new one is made there (draft
//! boards *BrowserVaultSave*, *BrowserVaultNew*, OFFEN-PLAN 11.8). The forms: [`super::vault_forms`].

use super::panels::{panel, quiet, small};
use super::vault_forms::{self as forms, LoginForm, LoginView, NewForm};
use crate::model::vault::Login;
use std::path::{Path, PathBuf};
use ultar_ui::icon::IconId;
use ultar_ui::layout::Flex;
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, EmptyState, Label, Text, TextField};

/// What the panel shows.
#[derive(Debug)]
pub enum VaultView<'a> {
    /// Locked: the files to choose from, the chosen one and the last error (a catalog key).
    Locked {
        /// The vault files found.
        files: &'a [PathBuf],
        /// The chosen file.
        chosen: Option<&'a Path>,
        /// Why the last opening failed.
        error: Option<&'static str>,
        /// A new vault can be made (there is none of the browser's own yet).
        new: bool,
    },
    /// The key is being derived.
    Opening,
    /// A change is being written.
    Saving,
    /// The form for a login.
    Login(LoginView<'a>),
    /// The form for a new vault, and why the last try failed.
    New(Option<&'static str>),
    /// Open: the page's host and its logins (index in the vault, login).
    Open {
        /// The page's host (`None`: no site, or not over https).
        host: Option<&'a str>,
        /// The logins for it.
        logins: Vec<(usize, &'a Login)>,
        /// Its file is known: logins can be kept and changed.
        keeps: bool,
    },
}

/// The nodes of the vault panel.
#[derive(Debug, Clone)]
pub struct VaultPanel {
    /// The panel.
    pub dialog: NodeId,
    /// One button per vault file.
    pub files: Vec<(NodeId, PathBuf)>,
    /// The master password.
    pub password: Option<NodeId>,
    /// Unlock.
    pub unlock: Option<NodeId>,
    /// "Fill in user name" per login.
    pub user: Vec<(NodeId, usize)>,
    /// "Fill in password" per login.
    pub pass: Vec<(NodeId, usize)>,
    /// Lock.
    pub lock: Option<NodeId>,
    /// "Change password" per login.
    pub change: Vec<(NodeId, usize)>,
    /// "Save a login for this page", or "Make a new vault" while it is locked.
    pub add: Option<NodeId>,
    /// The form for a login.
    pub login: Option<LoginForm>,
    /// The form for a new vault.
    pub new: Option<NewForm>,
}

/// Opens the vault panel at `anchor`.
pub fn open_vault(ui: &mut Ui, anchor: NodeId, view: &VaultView) -> Result<VaultPanel, UiError> {
    let title = match view {
        VaultView::New(_) => "web.vault.new.title",
        _ => "web.vault.title",
    };
    let dialog = panel(ui, Label::key(title))?;
    let mut p = VaultPanel {
        dialog,
        files: Vec::new(),
        password: None,
        unlock: None,
        user: Vec::new(),
        pass: Vec::new(),
        lock: None,
        change: Vec::new(),
        add: None,
        login: None,
        new: None,
    };
    match view {
        VaultView::Locked {
            files,
            chosen,
            error,
            new,
        } => {
            locked(ui, &mut p, files, *chosen, *error)?;
            if *new {
                p.add = Some(ui.add(dialog, quiet("web.vault.new"))?);
            }
        }
        VaultView::Opening => {
            ui.add(dialog, small(Label::key("web.vault.opening")))?;
        }
        VaultView::Saving => {
            ui.add(dialog, small(Label::key("web.vault.saving")))?;
        }
        VaultView::Login(view) => p.login = Some(forms::login(ui, dialog, view)?),
        VaultView::New(error) => p.new = Some(forms::new(ui, dialog, *error)?),
        VaultView::Open {
            host,
            logins,
            keeps,
        } => open(ui, &mut p, *host, logins, *keeps)?,
    }
    ui.open_panel(dialog, anchor)?;
    let first = p.login.as_ref().map(|f| f.first);
    let first = first.or(p.new.as_ref().map(|f| f.master)).or(p.password);
    if let Some(field) = first {
        let _ = ui.focus(field);
    }
    Ok(p)
}

fn name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn locked(
    ui: &mut Ui,
    p: &mut VaultPanel,
    files: &[PathBuf],
    chosen: Option<&Path>,
    error: Option<&'static str>,
) -> Result<(), UiError> {
    let dialog = p.dialog;
    if files.is_empty() {
        ui.add(
            dialog,
            EmptyState::new(IconId::Lock, Label::key("web.vault.none")),
        )?;
        return Ok(());
    }
    if let Some(key) = error {
        ui.add(dialog, Text::new(Label::key(key)))?;
    }
    let list = ui.add(dialog, Flex::column().gap(Space::S4))?;
    for f in files {
        let mut b = Button::new(Label::data(&name(f)));
        b.variant = if Some(f.as_path()) == chosen {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Quiet
        };
        p.files.push((ui.add(list, b)?, f.clone()));
    }
    if chosen.is_some() {
        let field = TextField::password(Label::key("web.vault.master")).labelled();
        p.password = Some(ui.add(dialog, field)?);
        p.unlock = Some(ui.add(dialog, Button::new(Label::key("web.vault.unlock")))?);
    }
    Ok(())
}

fn open(
    ui: &mut Ui,
    p: &mut VaultPanel,
    host: Option<&str>,
    logins: &[(usize, &Login)],
    keeps: bool,
) -> Result<(), UiError> {
    let dialog = p.dialog;
    match host {
        None => {
            ui.add(dialog, small(Label::key("web.vault.not_secure")))?;
        }
        Some(_) if logins.is_empty() => {
            ui.add(dialog, small(Label::key("web.vault.no_login")))?;
        }
        Some(host) => {
            ui.add(dialog, small(Label::data(host)))?;
        }
    }
    for (i, l) in logins {
        let item = ui.add(dialog, Flex::column().gap(Space::S4))?;
        let title = if l.title.is_empty() {
            &l.host
        } else {
            &l.title
        };
        ui.add(item, Text::new(Label::data(title)))?;
        ui.add(item, small(Label::data(&l.user)))?;
        let row = ui.add(item, Flex::row().gap(Space::S8).wrap())?;
        if !l.user.is_empty() {
            p.user
                .push((ui.add(row, quiet("web.vault.fill_user"))?, *i));
        }
        p.pass
            .push((ui.add(row, quiet("web.vault.fill_pass"))?, *i));
        if keeps {
            p.change.push((ui.add(row, quiet("web.vault.change"))?, *i));
        }
    }
    if keeps && host.is_some() {
        p.add = Some(ui.add(dialog, quiet("web.vault.add"))?);
    }
    p.lock = Some(ui.add(dialog, Button::new(Label::key("web.vault.lock")))?);
    Ok(())
}
