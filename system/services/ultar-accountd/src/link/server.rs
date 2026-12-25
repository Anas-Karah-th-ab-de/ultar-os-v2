//! What the link needs of the account server and the portal (moved unchanged out of `link.rs`;
//! the real one is `link_cloud.rs`, the tests have their own).

use super::*;

/// The account server as the link needs it. `server` is a host name (with `:port` if any).
pub trait Server {
    /// The server answers.
    fn health(&self, server: &str) -> Result<(), LinkError>;
    /// Account token for user and password.
    fn login(&self, server: &str, user: &str, password: &str) -> Result<String, LinkError>;
    /// Creates the account; its token.
    fn register(&self, server: &str, user: &str, password: &str) -> Result<String, LinkError>;
    /// Registers this device in the account (once; again later gives the same number) and
    /// opens a device session.
    fn enroll(&self, server: &str, token: &str, name: &str) -> Result<Enrolled, LinkError>;
    /// The account's devices, asked as this device.
    fn devices(&self, server: &str, token: &str) -> Result<Vec<RemoteDevice>, LinkError>;
    /// New password; the new account token.
    fn change_password(
        &self,
        server: &str,
        token: &str,
        old: &str,
        new: &str,
    ) -> Result<String, LinkError>;
    /// Removes another device from the account (its tokens end at once).
    fn remove_device(&self, server: &str, token: &str, device: &str) -> Result<(), LinkError>;
    /// The person signs out: `token` and the tokens of this device end at the server as well, so
    /// a copy of them is worth nothing. Does not wait for the server.
    fn end_session(&self, server: &str, token: &str);
    /// The device key's first frame on the signalling socket.
    fn signal_hello(&self, server: &str) -> Result<String, LinkError>;
    /// The device key's answer to the signalling socket's challenge (only for `server`).
    fn signal_answer(&self, server: &str, challenge: &str) -> Result<String, LinkError>;
    /// The device's public key.
    fn device_key(&self) -> Result<[u8; 32], LinkError>;
    /// Signature over `message` with the device key.
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, LinkError>;
    /// TURN credentials: `host:port`, user, password.
    fn turn(&self, server: &str, token: &str) -> Result<(String, String, String), LinkError>;
    /// The paid functions of the account with their end (Unix seconds).
    fn features(&self, server: &str, token: &str) -> Result<Vec<(String, u64)>, LinkError>;
    /// Starts a sign-in at the company portal (`portal` is a base address).
    fn portal_start(&self, portal: &str, name: &str) -> Result<PortalCode, LinkError>;
    /// Asks the portal about a started sign-in.
    fn portal_poll(&self, portal: &str, device_code: &str) -> Result<PortalAnswer, LinkError>;
    /// Trades the portal's confirmation for an account token and the account's e-mail. An older
    /// account is attached: the one of `older_token`, or the one of `user` and `password`.
    fn portal_sign_in(
        &self,
        server: &str,
        assertion: &str,
        older_token: Option<&str>,
        user: &str,
        password: &str,
    ) -> Result<(String, String), LinkError>;
    /// The open commands the company portal sent to this device (ring, lock, message), asked
    /// with this device's own key. None by default (a server without the portal's steering).
    fn commands(&self, _server: &str, _token: &str) -> Result<Vec<RemoteCommand>, LinkError> {
        Ok(Vec::new())
    }
    /// Reports a command of this device done (`ok`) or failed.
    fn command_done(
        &self,
        _server: &str,
        _token: &str,
        _id: i64,
        _ok: bool,
    ) -> Result<(), LinkError> {
        Ok(())
    }
    /// A ticket for the bought helper key and its end (Unix seconds).
    fn helper_ticket(&self, _server: &str, _token: &str) -> Result<(String, u64), LinkError> {
        Err(LinkError::Server)
    }
}
