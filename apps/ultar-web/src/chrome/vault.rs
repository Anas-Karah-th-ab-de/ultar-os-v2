//! The panel of the password vault (`web.menu.passwords`): while it is locked the KeePass files
//! found in Documents and Downloads and the master password; while it is open the logins for the
//! page's site, each with "fill in user name" and "fill in password", and "Lock".

use super::panels::{panel, quiet, small};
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
    },
    /// The key is being derived.
    Opening,
    /// Open: the page's host and its logins (index in the vault, login).
    Open {
        /// The page's host (`None`: no site, or not over https).
        host: Option<&'a str>,
        /// The logins for it.
        logins: Vec<(usize, &'a Login)>,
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
}

/// Opens the vault panel at `anchor`.
pub fn open_vault(ui: &mut Ui, anchor: NodeId, view: &VaultView) -> Result<VaultPanel, UiError> {
    let dialog = panel(ui, Label::key("web.vault.title"))?;
    let mut p = VaultPanel {
        dialog,
        files: Vec::new(),
        password: None,
        unlock: None,
        user: Vec::new(),
        pass: Vec::new(),
        lock: None,
    };
    match view {
        VaultView::Locked {
            files,
            chosen,
            error,
        } => locked(ui, &mut p, files, *chosen, *error)?,
        VaultView::Opening => {
            ui.add(dialog, small(Label::key("web.vault.opening")))?;
        }
        VaultView::Open { host, logins } => open(ui, &mut p, *host, logins)?,
    }
    ui.open_panel(dialog, anchor)?;
    if let Some(field) = p.password {
        ui.focus(field)?;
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
        let row = ui.add(item, Flex::row().gap(Space::S8))?;
        if !l.user.is_empty() {
            p.user
                .push((ui.add(row, quiet("web.vault.fill_user"))?, *i));
        }
        p.pass
            .push((ui.add(row, quiet("web.vault.fill_pass"))?, *i));
    }
    p.lock = Some(ui.add(dialog, Button::new(Label::key("web.vault.lock")))?);
    Ok(())
}
