//! The services behind the Users, Apps and Storage pages: the local users of the account
//! service (`account.user_*`; it asks for the administrator in the system dialog), the
//! launcher's installed apps and their permissions, and how full the storage and the mounted
//! drives are (volume service).

use super::bus::{call, CALL_TIMEOUT, SLOW_TIMEOUT};
use super::{PortError, PortResult};
use ultar_bus::messages::account_local as users;
use ultar_bus::messages::audio;
use ultar_bus::messages::camera;
use ultar_bus::messages::launcher;
use ultar_bus::messages::volumes;
use ultar_bus::{Client, TypedSubscription};

use launcher::AskRight as Ask; // physical: a right of an app
pub use launcher::AskRightReply as Answer; // physical: a right of an app
pub use users::LocalUser;

/// One installed app with the permissions its manifest declares.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppEntry {
    /// App id.
    pub id: String,
    /// Version from the manifest.
    pub version: String,
    /// Declared permissions: name, granted.
    pub permissions: Vec<(String, bool)>,
    /// What it does without a window, and how often it woke since it was started (`None`: it
    /// does not run, or this device puts no apps to sleep).
    pub rest: Option<(launcher::Rest, u32)>,
}

/// How full the device's own storage or a mounted drive is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Drive {
    /// The device's own storage.
    pub own: bool,
    /// USB drive, memory card or built-in disk.
    pub kind: volumes::DriveKind,
    /// The folder below `/media` its files are in, as the kernel named it (never shown).
    pub folder: String,
    /// The drive's label; empty when it has none.
    pub name: String,
    /// Size in bytes.
    pub total_bytes: u64,
    /// Bytes still free.
    pub free_bytes: u64,
}

/// Users, apps and drives.
pub trait SystemPort {
    /// The developer access (Sharing › Developer access).
    fn ssh(&mut self) -> &mut dyn super::ssh::SshPort;
    /// The test mode for one's own applications (Sharing › Test your application).
    fn app_test(&mut self) -> &mut dyn super::app_test::AppTestPort;
    /// The local users.
    fn users(&mut self) -> PortResult<Vec<LocalUser>>;
    /// Adds a user of `kind` (the Users page proposes `users.new_kind`); the users afterwards.
    fn user_create(
        &mut self,
        name: &str,
        password: &str,
        kind: users::UserKind,
    ) -> PortResult<Vec<LocalUser>>;
    /// Removes a user, its files kept or deleted; the users afterwards.
    fn user_remove(&mut self, name: &str, data: users::RemoveData) -> PortResult<Vec<LocalUser>>;
    /// Sets a new password; the users afterwards.
    fn user_password(&mut self, name: &str, password: &str) -> PortResult<Vec<LocalUser>>;
    /// Makes a user an administrator or a standard user; the users afterwards.
    fn user_kind(&mut self, name: &str, kind: users::UserKind) -> PortResult<Vec<LocalUser>>;
    /// Changes the name shown for a user; the users afterwards.
    fn user_rename(&mut self, name: &str, display: &str) -> PortResult<Vec<LocalUser>>;
    /// Sets a user's own picture (PNG or JPEG bytes); the users afterwards.
    fn user_picture(&mut self, name: &str, png: Vec<u8>) -> PortResult<Vec<LocalUser>>;
    /// Marks the user that signs in by itself (`None`: nobody); the users afterwards.
    fn user_auto_login(&mut self, name: Option<&str>) -> PortResult<Vec<LocalUser>>;
    /// Whether automatic sign-in can take effect on this device (encrypted data partition,
    /// unlocked at start), as the account service said in its last answer.
    fn auto_login_possible(&mut self) -> bool;
    /// The users as the account service told them since the last look (`account.users`).
    fn users_told(&mut self) -> Option<Vec<LocalUser>>;
    /// The installed apps with their permissions.
    fn apps(&mut self) -> PortResult<Vec<AppEntry>>;
    /// The installed apps that declare `kind` (the choices of `apps.default.<kind>`).
    fn candidates(&mut self, kind: launcher::Kind) -> PortResult<Vec<String>>;
    /// Takes a granted permission back; whether it is still granted.
    fn app_revoke(&mut self, app: &str, permission: &str) -> PortResult<bool>;
    /// The launcher asks the person in the system dialog whether the app gets a permission
    /// back that it declares; the answer comes from [`SystemPort::app_asked`].
    fn app_ask(&mut self, app: &str, permission: &str) -> PortResult<()>;
    /// The person's answer, once it is there.
    fn app_asked(&mut self) -> Option<PortResult<Answer>>;
    /// The device's own storage first, then the mounted drives.
    fn drives(&mut self) -> PortResult<Vec<Drive>>;
}

/// The three services over the bus.
pub struct BusSystem {
    client: Client,
    /// `auto_login_possible` of the account service's last answer.
    auto_login: bool,
    /// `account.users`.
    told: Option<TypedSubscription<users::LocalUsers>>,
    ssh: super::ssh::BusSsh,
    app_test: super::app_test::BusAppTest,
    asking: super::asking::Asking<Answer>,
}

impl std::fmt::Debug for BusSystem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusSystem")
    }
}

/// The permission row of a system app the person allowed the microphone "always" in the system
/// dialog (the camera's sound of videos, OFFEN-PLAN 4.1c): the sound server keeps it, not the
/// launcher, so taking it back goes there (`audio.forget_mic`).
pub const MIC_PERMISSION: &str = "microphone";

/// The same for the camera (OFFEN-PLAN 7.10a): the camera service keeps it (`camera.forget`).
/// The name is the launcher's own for a camera an app declares, so that there is one row.
pub const CAMERA_PERMISSION: &str = "camera";

/// Most apps whose permissions are read for the Apps page.
pub const MAX_APPS_SHOWN: usize = 128;

impl BusSystem {
    /// The services reached through `client`.
    pub fn new(client: Client) -> BusSystem {
        BusSystem {
            ssh: super::ssh::BusSsh::new(&client),
            app_test: super::app_test::BusAppTest::new(&client),
            asking: super::asking::Asking::default(),
            told: client.subscribe::<users::LocalUsers>().ok(),
            client,
            auto_login: false,
        }
    }

    fn users_of(&mut self, reply: PortResult<users::UsersReply>) -> PortResult<Vec<LocalUser>> {
        let list = reply?.outcome.map_err(|r| PortError::Refused(r.reason))?;
        self.auto_login = list.auto_login_possible;
        Ok(list.users)
    }

    /// One change of the users (the account service may wait for the system dialog).
    fn change<C: ultar_bus::Call<Reply = users::UsersReply>>(
        &mut self,
        change: &C,
    ) -> PortResult<Vec<LocalUser>> {
        let reply = call(&self.client, change, SLOW_TIMEOUT);
        self.users_of(reply)
    }
}

impl SystemPort for BusSystem {
    fn ssh(&mut self) -> &mut dyn super::ssh::SshPort {
        &mut self.ssh
    }

    fn app_test(&mut self) -> &mut dyn super::app_test::AppTestPort {
        &mut self.app_test
    }

    fn users(&mut self) -> PortResult<Vec<LocalUser>> {
        // what was told before is older than the answer
        let _ = self.users_told();
        let reply = call(&self.client, &users::ListUsers {}, CALL_TIMEOUT);
        self.users_of(reply)
    }

    fn user_create(
        &mut self,
        name: &str,
        password: &str,
        kind: users::UserKind,
    ) -> PortResult<Vec<LocalUser>> {
        let call = users::CreateUser {
            name: name.to_owned(),
            display_name: name.to_owned(),
            kind,
            password: users::Secret::new(password.to_owned()),
            confirm: users::Secret::new(password.to_owned()),
        };
        // The account service waits for the administrator in the system dialog.
        self.change(&call)
    }

    fn user_remove(&mut self, name: &str, data: users::RemoveData) -> PortResult<Vec<LocalUser>> {
        let call = users::RemoveUser {
            user: name.to_owned(),
            data,
        };
        self.change(&call)
    }

    fn user_kind(&mut self, name: &str, kind: users::UserKind) -> PortResult<Vec<LocalUser>> {
        let call = users::SetKind {
            user: name.to_owned(),
            kind,
        };
        self.change(&call)
    }

    fn user_rename(&mut self, name: &str, display: &str) -> PortResult<Vec<LocalUser>> {
        let call = users::RenameUser {
            user: name.to_owned(),
            display_name: display.to_owned(),
        };
        self.change(&call)
    }

    fn user_picture(&mut self, name: &str, png: Vec<u8>) -> PortResult<Vec<LocalUser>> {
        let call = users::SetPicture {
            user: name.to_owned(),
            picture: users::Picture::Image(png),
        };
        self.change(&call)
    }

    fn user_password(&mut self, name: &str, password: &str) -> PortResult<Vec<LocalUser>> {
        let call = users::SetPassword {
            user: name.to_owned(),
            current: None,
            new: users::Secret::new(password.to_owned()),
            confirm: users::Secret::new(password.to_owned()),
        };
        self.change(&call)
    }

    fn user_auto_login(&mut self, name: Option<&str>) -> PortResult<Vec<LocalUser>> {
        let call = users::SetAutoLogin {
            user: name.map(str::to_owned),
        };
        self.change(&call)
    }

    fn auto_login_possible(&mut self) -> bool {
        self.auto_login
    }

    fn users_told(&mut self) -> Option<Vec<LocalUser>> {
        let told = self.told.as_ref()?;
        let mut last = None;
        while let Ok(Some(list)) = told.try_recv() {
            last = Some(list);
        }
        let list = last?;
        self.auto_login = list.auto_login_possible;
        Some(list.users)
    }

    fn apps(&mut self) -> PortResult<Vec<AppEntry>> {
        let list = call(&self.client, &launcher::List {}, CALL_TIMEOUT)?;
        let mut apps = Vec::new();
        // A launcher that does not answer for one app is not asked for the others: the page
        // opens at once instead of waiting a timeout per app (UI-UMBAU N10).
        let mut answers = true;
        let rests = call(&self.client, &launcher::Rests {}, CALL_TIMEOUT);
        let rests = rests
            .ok()
            .filter(|r| r.enabled)
            .map_or_else(Vec::new, |r| r.apps);
        for app in list.apps.into_iter().take(MAX_APPS_SHOWN) {
            let ask = launcher::Permissions {
                app: app.app.clone(),
            };
            let declared = if answers {
                let reply = self.client.call(&ask, CALL_TIMEOUT);
                answers = reply.is_ok();
                reply.map(|r| r.declared).unwrap_or_default()
            } else {
                Vec::new()
            };
            let rest = rests.iter().find(|r| r.app == app.app);
            apps.push(AppEntry {
                rest: rest.map(|r| (r.rest, r.wakes)),
                id: app.app,
                version: app.version,
                permissions: declared.into_iter().map(|p| (p.name, p.granted)).collect(),
            });
        }
        // the microphone the person allowed "always" in the system dialog: a granted row that
        // can be taken back (no sound server: no such rows)
        let mic = call(&self.client, &audio::MicApps {}, CALL_TIMEOUT);
        let allowed = mic.map(|r| r.apps).unwrap_or_default();
        add_rows(&mut apps, MIC_PERMISSION, &allowed);
        let camera = call(&self.client, &camera::Apps {}, CALL_TIMEOUT);
        let allowed = camera.map(|r| r.apps).unwrap_or_default();
        add_rows(&mut apps, CAMERA_PERMISSION, &allowed);
        Ok(apps)
    }

    fn candidates(&mut self, kind: launcher::Kind) -> PortResult<Vec<String>> {
        let ask = launcher::Candidates { kind };
        let reply = call(&self.client, &ask, CALL_TIMEOUT)?;
        Ok(reply.apps)
    }

    fn app_revoke(&mut self, app: &str, permission: &str) -> PortResult<bool> {
        if permission == MIC_PERMISSION {
            let forget = audio::ForgetMic {
                app: app.to_owned(),
            };
            let reply = call(&self.client, &forget, CALL_TIMEOUT)?;
            return match reply.outcome {
                audio::AudioOutcome::Done => Ok(false),
                _ => Err(PortError::Unavailable),
            };
        }
        // the camera of a system app is kept by the camera service, of any other by the launcher
        let kept = permission == CAMERA_PERMISSION
            && call(&self.client, &camera::Apps {}, CALL_TIMEOUT)
                .is_ok_and(|r| r.apps.iter().any(|a| a == app));
        if kept {
            let forget = camera::Forget {
                app: app.to_owned(),
            };
            let reply = call(&self.client, &forget, CALL_TIMEOUT)?;
            return if reply.ok {
                Ok(false)
            } else {
                Err(PortError::Unavailable)
            };
        }
        let revoke = launcher::Revoke {
            app: app.to_owned(),
            permission: permission.to_owned(),
        };
        let reply = call(&self.client, &revoke, CALL_TIMEOUT)?;
        Ok(reply.granted)
    }

    fn app_ask(&mut self, app: &str, permission: &str) -> PortResult<()> {
        if self.asking.busy() {
            return Err(PortError::Failed);
        }
        let ask = Ask {
            app: Some(app.to_owned()),
            permission: permission.to_owned(),
        };
        let client = self.client.clone();
        let limit = ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
        let wait = std::time::Duration::from_millis(limit);
        self.asking
            .begin("app-right", move || call(&client, &ask, wait))
    }

    fn app_asked(&mut self) -> Option<PortResult<Answer>> {
        self.asking.answer()
    }

    fn drives(&mut self) -> PortResult<Vec<Drive>> {
        let reply = call(&self.client, &volumes::Usage {}, CALL_TIMEOUT)?;
        let drive = |s: volumes::Space| Drive {
            own: s.id == volumes::INTERNAL,
            folder: s.folder().unwrap_or_default().to_owned(),
            kind: s.kind,
            name: s.name,
            total_bytes: s.total_bytes,
            free_bytes: s.free_bytes,
        };
        Ok(reply.places.into_iter().map(drive).collect())
    }
}

/// Adds the granted row `permission` of each app in `allowed` (once; an app the launcher did not
/// list is left out).
pub fn add_rows(apps: &mut [AppEntry], permission: &str, allowed: &[String]) {
    for app in apps.iter_mut().filter(|a| allowed.contains(&a.id)) {
        let row = app.permissions.iter_mut().find(|p| p.0 == permission);
        match row {
            Some(row) => row.1 = true,
            None => app.permissions.push((permission.to_owned(), true)),
        }
    }
}
