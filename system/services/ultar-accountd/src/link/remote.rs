//! Commands from the company portal ("Meine Ultar-Geräte": ring, lock, message) and the ticket
//! for the bought helper key (`docs/archiv/PORTAL-KONTO.md`). The link only asks the server and reports
//! back; running a command (lock the session, show the alert) is the daemon's, through the bus.

use super::*;
use ultar_bus::messages::account_service::HelperTicketReply;

/// How often a signed-in device asks for commands from the portal.
pub const COMMAND_POLL: Duration = Duration::from_secs(60);
/// The commands a device runs; anything else is reported failed and never run.
pub const KNOWN: [&str; 3] = ["ring", "lock", "message"];
/// Longest text of a `message` shown (characters).
pub const MAX_TEXT: usize = 200;

/// One command of the portal for this device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteCommand {
    /// Id at the server (for the report).
    pub id: i64,
    /// `ring`, `lock` or `message`.
    pub command: String,
    /// The text of a `message` (data from the customer, shown as it is).
    pub text: String,
}

impl<S: Server> Link<S> {
    /// The commands that came since the last time, when it is time to ask (signed in; every
    /// [`COMMAND_POLL`]). Unknown commands are reported failed at once and not returned.
    pub fn due_commands(&mut self, now: Instant) -> Vec<RemoteCommand> {
        let Some(token) = self.token.clone() else {
            self.next_commands = None;
            return Vec::new();
        };
        if self.next_commands.is_some_and(|at| now < at) {
            return Vec::new();
        }
        self.next_commands = Some(now + COMMAND_POLL);
        // an account switched off until it is linked to the portal gets nothing
        if self.phase == Phase::LinkRequired {
            return Vec::new();
        }
        let host = self.host();
        match self.server.commands(&host, &token) {
            Ok(list) => {
                let (known, unknown): (Vec<_>, Vec<_>) = list
                    .into_iter()
                    .partition(|c| KNOWN.contains(&c.command.as_str()));
                for c in unknown {
                    let _ = self.server.command_done(&host, &token, c.id, false);
                }
                known
                    .into_iter()
                    .map(|mut c| {
                        c.text = c.text.chars().take(MAX_TEXT).collect();
                        c
                    })
                    .collect()
            }
            Err(LinkError::SessionEnded) => {
                self.end_session(Some(Key::SessionEnded));
                Vec::new()
            }
            // the server away: ask again next time
            Err(_) => Vec::new(),
        }
    }

    /// Tells the server how a command went.
    pub fn command_done(&mut self, id: i64, ok: bool) {
        if let Some(token) = self.token.clone() {
            let _ = self.server.command_done(&self.host(), &token, id, ok);
        }
    }

    /// A ticket for the bought helper key (`account.helper_ticket`): only while signed in and the
    /// function runs; the server checks again.
    pub fn helper_ticket(&mut self) -> HelperTicketReply {
        let none = HelperTicketReply::default();
        let Some(token) = self.token.clone() else {
            return none;
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let runs = |l: &Self| {
            l.features
                .iter()
                .any(|f| f.feature == "helper" && f.until > now)
        };
        if !runs(self) {
            // bought a moment ago? ask once
            let host = self.host();
            self.load_features(&host, &token);
            if !runs(self) {
                return none;
            }
        }
        let host = self.host();
        match self.server.helper_ticket(&host, &token) {
            Ok((ticket, until)) if until > now => HelperTicketReply {
                ok: true,
                server: format!("https://{host}"),
                ticket,
                until,
            },
            Err(LinkError::SessionEnded) => {
                self.end_session(Some(Key::SessionEnded));
                none
            }
            _ => none,
        }
    }
}
