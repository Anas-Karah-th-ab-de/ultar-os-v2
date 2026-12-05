//! The real account server for [`crate::link`]: `ultraos-server` over HTTPS through the
//! device client `ultar-cloud` (device key, signed registration and sessions).
//!
//! The device key and registration live in `<dir>/link/device` (`ultar_cloud::DeviceHome`,
//! private files). Errors are reduced to what the person can act on ([`LinkError`]).

use crate::link::{Enrolled, LinkError, PortalAnswer, PortalCode, RemoteDevice, Server};
use std::path::{Path, PathBuf};
use ultar_cloud::{Client, CloudError, DeviceHome, KeyStore, OlderAccount, PortalPoll};

/// `ultraos-server` reached with `ultar-cloud`.
pub struct CloudServer {
    home: PathBuf,
}

/// The folder of the device key and registration: `<service dir>/link/device`.
pub fn device_home(service_dir: &Path) -> PathBuf {
    service_dir.join("link").join("device")
}

impl CloudServer {
    /// Device key and registration under [`device_home`].
    pub fn new(service_dir: &Path) -> Self {
        Self {
            home: device_home(service_dir),
        }
    }

    fn home(&self) -> DeviceHome {
        DeviceHome::new(self.home.clone())
    }
}

fn base(server: &str) -> String {
    format!("https://{server}")
}

fn account(server: &str, token: &str) -> Client {
    Client::new(&base(server), Some(token.to_owned()))
}

fn map(e: CloudError) -> LinkError {
    match e {
        CloudError::InvalidCredentials => LinkError::WrongPassword,
        CloudError::UsernameTaken => LinkError::NameTaken,
        CloudError::InvalidRequest | CloudError::DeviceLimit => LinkError::Rejected,
        CloudError::Transport(_) => LinkError::Unreachable,
        CloudError::RateLimited { .. } | CloudError::CooldownActive { .. } => LinkError::Throttled,
        CloudError::AuthRequired
        | CloudError::NotSignedIn
        | CloudError::DeviceRetired
        | CloudError::DeviceUnknown
        | CloudError::DeviceTaken => LinkError::SessionEnded,
        CloudError::NotApproved { .. } => LinkError::NotManager,
        CloudError::PortalRequired => LinkError::PortalRequired,
        CloudError::PortalAlreadyLinked => LinkError::PortalAlreadyLinked,
        CloudError::PortalRejected => LinkError::PortalRejected,
        _ => LinkError::Server,
    }
}

impl CloudServer {
    /// A removed or replaced device key is of no use any more: forget it, so that the next
    /// sign-in registers this device anew.
    fn forget_retired(&self, e: &CloudError) {
        if matches!(e, CloudError::DeviceRetired | CloudError::DeviceTaken) {
            let _ = self.home().reset();
        }
    }
}

impl Server for CloudServer {
    fn health(&self, server: &str) -> Result<(), LinkError> {
        Client::new(&base(server), None)
            .categories()
            .map(|_| ())
            .map_err(map)
    }

    fn login(&self, server: &str, user: &str, password: &str) -> Result<String, LinkError> {
        Client::new(&base(server), None)
            .login(user, password)
            .map_err(map)
    }

    fn register(&self, server: &str, user: &str, password: &str) -> Result<String, LinkError> {
        Client::new(&base(server), None)
            .register(user, password)
            .map_err(map)
    }

    fn enroll(&self, server: &str, token: &str, name: &str) -> Result<Enrolled, LinkError> {
        let home = self.home();
        let client = account(server, token);
        let number = home.register_number(&client, name, None).map_err(|e| {
            self.forget_retired(&e);
            map(e)
        })?;
        let key = home.key_store().map_err(map)?;
        let session = client.device_session(&key).map_err(|e| {
            self.forget_retired(&e);
            map(e)
        })?;
        Ok(Enrolled {
            number,
            device_token: session.token,
        })
    }

    fn devices(&self, server: &str, token: &str) -> Result<Vec<RemoteDevice>, LinkError> {
        let key = self.home().key_store().map_err(map)?;
        let device = account(server, token).as_device(&key).map_err(map)?;
        Ok(device
            .devices()
            .map_err(map)?
            .into_iter()
            .map(|d| RemoteDevice {
                id: d.device_id,
                name: d.name,
                current: d.current,
                last_seen: u64::try_from(d.last_seen).unwrap_or(0),
            })
            .collect())
    }

    fn change_password(
        &self,
        server: &str,
        token: &str,
        old: &str,
        new: &str,
    ) -> Result<String, LinkError> {
        account(server, token)
            .change_password(old, new)
            .map_err(map)
    }

    fn remove_device(&self, server: &str, token: &str, device: &str) -> Result<(), LinkError> {
        let key = self.home().key_store().map_err(map)?;
        account(server, token)
            .remove_device(&key, device)
            .map_err(map)
    }

    fn signal_hello(&self, server: &str) -> Result<String, LinkError> {
        let proof = self.home().signal_proof(&base(server)).map_err(map)?;
        proof.hello().map_err(map)
    }

    fn signal_answer(&self, server: &str, challenge: &str) -> Result<String, LinkError> {
        let proof = self.home().signal_proof(&base(server)).map_err(map)?;
        proof.answer(challenge).map_err(map)
    }

    fn device_key(&self) -> Result<[u8; 32], LinkError> {
        let key = self.home().key_store().map_err(map)?;
        key.public_key().map_err(|_| LinkError::Server)
    }

    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, LinkError> {
        let key = self.home().key_store().map_err(map)?;
        key.sign(message)
            .map(|s| s.to_vec())
            .map_err(|_| LinkError::Server)
    }

    fn turn(&self, server: &str, token: &str) -> Result<(String, String, String), LinkError> {
        let c = account(server, token).turn_credentials().map_err(map)?;
        let host = c.udp_server().ok_or(LinkError::Server)?;
        Ok((host, c.username, c.credential))
    }

    fn portal_start(&self, portal: &str, name: &str) -> Result<PortalCode, LinkError> {
        let l = Client::new(portal, None).portal_start(name).map_err(map)?;
        Ok(PortalCode {
            device_code: l.device_code,
            user_code: l.user_code,
            url: l.verification_uri,
            url_complete: l.verification_uri_complete,
            expires_in: l.expires_in,
            interval: l.interval,
        })
    }

    fn portal_poll(&self, portal: &str, device_code: &str) -> Result<PortalAnswer, LinkError> {
        Ok(
            match Client::new(portal, None)
                .portal_poll(device_code)
                .map_err(map)?
            {
                PortalPoll::Pending => PortalAnswer::Pending,
                PortalPoll::SlowDown => PortalAnswer::SlowDown,
                PortalPoll::Denied => PortalAnswer::Denied,
                PortalPoll::Expired => PortalAnswer::Expired,
                PortalPoll::Approved { assertion, .. } => PortalAnswer::Approved(assertion),
            },
        )
    }

    fn portal_sign_in(
        &self,
        server: &str,
        assertion: &str,
        older_token: Option<&str>,
        user: &str,
        password: &str,
    ) -> Result<(String, String), LinkError> {
        let s = Client::new(&base(server), older_token.map(str::to_owned))
            .portal_sign_in(assertion, OlderAccount { user, password })
            .map_err(map)?;
        Ok((s.token, s.email))
    }

    fn features(&self, server: &str, token: &str) -> Result<Vec<(String, u64)>, LinkError> {
        let e = account(server, token).entitlements().map_err(map)?;
        Ok(e.features
            .into_iter()
            .map(|f| (f.feature, u64::try_from(f.until).unwrap_or(0)))
            .collect())
    }
}
