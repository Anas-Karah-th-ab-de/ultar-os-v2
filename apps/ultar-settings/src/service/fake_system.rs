//! The fake account service, launcher and volume service of [`super::Fake`]: the Users,
//! Apps and Storage pages of the tests.

use super::super::app_test::AppTestPort;
use super::super::ssh::{KeyChange, SshPort};
use super::super::system::{AppEntry, Drive, LocalUser, SystemPort};
use super::super::{PortError, PortResult};
use super::Fake;
use ultar_bus::messages::account_local::{PictureInfo, RemoveData, UserKind};
use ultar_bus::messages::apptest::{Report, StartTest, Started, TestState};
use ultar_bus::messages::ssh::{KeyInfo, SshState};

impl Fake {
    /// Changes the users and answers them, as the account service does after a change.
    fn edit(&self, f: impl FnOnce(&mut Vec<LocalUser>)) -> PortResult<Vec<LocalUser>> {
        let mut w = self.0.borrow_mut();
        let users = w.system.users.as_mut().ok_or(PortError::Unavailable)?;
        f(users);
        Ok(users.clone())
    }
}

fn local_user(name: &str, uid: u32) -> LocalUser {
    LocalUser {
        name: name.to_owned(),
        uid,
        display_name: name.to_owned(),
        kind: UserKind::Standard,
        picture: PictureInfo::Initials,
        auto_login: false,
        current: false,
        can_sign_in: true,
    }
}

impl SshPort for Fake {
    fn keys(&mut self) -> PortResult<(SshState, Vec<KeyInfo>)> {
        self.0.borrow().system.accounts.ssh.list()
    }

    fn change(&mut self, change: KeyChange) -> PortResult<()> {
        self.call(match &change {
            KeyChange::Add(line) => format!("ssh.add_key {line}"),
            KeyChange::Remove(f) => format!("ssh.remove_key {f}"),
        })?;
        self.0.borrow_mut().system.accounts.ssh.ask(change)
    }

    fn changed(&mut self) -> Option<PortResult<()>> {
        self.0.borrow_mut().system.accounts.ssh.take()
    }
}

impl AppTestPort for Fake {
    fn report(&mut self) -> PortResult<Report> {
        let report = self.0.borrow().system.accounts.app_test.report.clone();
        report.ok_or(PortError::Unavailable)
    }

    fn told(&mut self) -> Option<TestState> {
        self.0.borrow_mut().system.accounts.app_test.told.take()
    }

    fn start(&mut self, wish: StartTest) -> PortResult<()> {
        let app = wish.apps.first().cloned().unwrap_or_default();
        self.call(format!("apptest.start {} {}", app.address, app.ports))?;
        self.0.borrow_mut().system.accounts.app_test.asked = Some(wish);
        Ok(())
    }

    fn started(&mut self) -> Option<PortResult<Started>> {
        self.0.borrow_mut().system.accounts.app_test.take()
    }

    fn stop(&mut self) -> PortResult<()> {
        self.call("apptest.stop".into())
    }
}

impl SystemPort for Fake {
    fn ssh(&mut self) -> &mut dyn SshPort {
        self
    }

    fn app_test(&mut self) -> &mut dyn AppTestPort {
        self
    }

    fn users(&mut self) -> PortResult<Vec<LocalUser>> {
        let users = self.0.borrow().system.users.clone();
        users.ok_or(PortError::Unavailable)
    }

    fn user_create(
        &mut self,
        name: &str,
        _password: &str,
        kind: UserKind,
    ) -> PortResult<Vec<LocalUser>> {
        self.call(format!("account.user_create {name}"))?;
        let mut w = self.0.borrow_mut();
        let users = w.system.users.as_mut().ok_or(PortError::Unavailable)?;
        let mut made = local_user(name, 1000 + users.len() as u32);
        made.kind = kind;
        users.push(made);
        Ok(users.clone())
    }

    fn user_remove(&mut self, name: &str, data: RemoveData) -> PortResult<Vec<LocalUser>> {
        let word = match data {
            RemoveData::Keep => "keep",
            RemoveData::Delete => "delete",
        };
        self.call(format!("account.user_remove {name} {word}"))?;
        self.edit(|users| users.retain(|u| u.name != name))
    }

    fn user_password(&mut self, name: &str, _password: &str) -> PortResult<Vec<LocalUser>> {
        self.call(format!("account.user_password {name}"))?;
        self.users()
    }

    fn user_kind(&mut self, name: &str, kind: UserKind) -> PortResult<Vec<LocalUser>> {
        let word = match kind {
            UserKind::Administrator => "administrator",
            UserKind::Standard => "standard",
        };
        self.call(format!("account.user_kind {name} {word}"))?;
        self.edit(|users| {
            for u in users.iter_mut().filter(|u| u.name == name) {
                u.kind = kind;
            }
        })
    }

    fn user_rename(&mut self, name: &str, display: &str) -> PortResult<Vec<LocalUser>> {
        self.call(format!("account.user_rename {name} {display}"))?;
        self.edit(|users| {
            for u in users.iter_mut().filter(|u| u.name == name) {
                u.display_name = display.to_owned();
            }
        })
    }

    fn user_picture(&mut self, name: &str, png: Vec<u8>) -> PortResult<Vec<LocalUser>> {
        self.call(format!("account.user_picture {name}"))?;
        let mut w = self.0.borrow_mut();
        let counter = w.system.accounts.pictures.len() as u32 + 1;
        w.system.accounts.pictures.push((name.to_owned(), png));
        drop(w);
        self.edit(|users| {
            for u in users.iter_mut().filter(|u| u.name == name) {
                u.picture = PictureInfo::Custom(counter);
            }
        })
    }

    fn user_auto_login(&mut self, name: Option<&str>) -> PortResult<Vec<LocalUser>> {
        self.call(format!("account.user_auto_login {}", name.unwrap_or("-")))?;
        self.edit(|users| {
            for u in users.iter_mut() {
                u.auto_login = Some(u.name.as_str()) == name;
            }
        })
    }

    fn auto_login_possible(&mut self) -> bool {
        self.0.borrow().system.accounts.auto_login_possible
    }

    fn users_told(&mut self) -> Option<Vec<LocalUser>> {
        self.0.borrow_mut().system.accounts.told.take()
    }

    fn apps(&mut self) -> PortResult<Vec<AppEntry>> {
        let apps = self.0.borrow().system.apps.clone();
        apps.ok_or(PortError::Unavailable)
    }

    fn candidates(&mut self, kind: ultar_bus::messages::launcher::Kind) -> PortResult<Vec<String>> {
        let w = self.0.borrow();
        if w.system.apps.is_none() {
            return Err(PortError::Unavailable);
        }
        Ok(w.system
            .candidates
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, apps)| apps.clone())
            .unwrap_or_default())
    }

    fn app_revoke(&mut self, app: &str, permission: &str) -> PortResult<bool> {
        if permission == super::super::system::MIC_PERMISSION {
            self.call(format!("audio.forget_mic {app}"))?;
        } else if permission == super::super::system::CAMERA_PERMISSION {
            self.call(format!("camera.forget {app}"))?;
        } else {
            self.call(format!("launcher.revoke {app} {permission}"))?;
        }
        let mut w = self.0.borrow_mut();
        let apps = w.system.apps.as_mut().ok_or(PortError::Unavailable)?;
        for entry in apps.iter_mut().filter(|a| a.id == app) {
            for p in entry.permissions.iter_mut().filter(|p| p.0 == permission) {
                p.1 = false;
            }
        }
        Ok(false)
    }

    fn app_ask(&mut self, app: &str, permission: &str) -> PortResult<()> {
        self.call(format!("launcher.ask_right {app} {permission}"))?;
        let asked = Some((app.to_owned(), permission.to_owned()));
        self.0.borrow_mut().system.connect.rules.asked = asked;
        Ok(())
    }

    fn app_asked(&mut self) -> Option<PortResult<ultar_bus::messages::launcher::AskRightReply>> {
        let mut w = self.0.borrow_mut();
        let rules = &mut w.system.connect.rules;
        let reply = rules.right?;
        let (app, permission) = rules.asked.take()?;
        let apps = w.system.apps.iter_mut().flatten();
        for entry in apps.filter(|a| a.id == app) {
            for p in entry.permissions.iter_mut().filter(|p| p.0 == permission) {
                p.1 = reply.granted;
            }
        }
        Some(Ok(reply))
    }

    fn drives(&mut self) -> PortResult<Vec<Drive>> {
        let drives = self.0.borrow().system.drives.clone();
        drives.ok_or(PortError::Unavailable)
    }
}
