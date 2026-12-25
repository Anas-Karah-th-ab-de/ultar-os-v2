//! A site's request for the camera, the microphone, the location or notifications goes to
//! the system dialog (`sysdialog.permission`, OFFEN-PLAN 7.11): the question is shown in the
//! compositor's trusted frame, never as a dialog of the browser that a page could imitate. So
//! does the browser's own wish to open an address in the home network (`home.rs`).
//! The browser waits for the answer without stopping its window; one question at a time,
//! the others wait in [`super::State::prompts`].

use crate::engine::PermissionKind;

/// The person's answer in the system dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemAnswer {
    /// This time only.
    Once,
    /// From now on for this site (forgotten with the window in a private tab).
    Always,
    /// No – also: no answer in time, no dialog.
    Deny,
}

/// The way to the system dialog.
pub trait Asker {
    /// Starts the question whether the site `host` may use `kind`; `false` when it cannot
    /// be asked (the request is then refused).
    fn start(&mut self, host: &str, kind: PermissionKind) -> bool;
    /// Starts the question whether the browser may open `device` (an address, or a name with
    /// where it leads) in the home network; `false` when it cannot be asked.
    fn start_home(&mut self, _device: &str) -> bool {
        false
    }
    /// The answer to the started question, once it came.
    fn poll(&mut self) -> Option<SystemAnswer>;
}

/// No system dialog (a browser without the system bus): nothing can be asked, every request
/// is refused.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoDialog;

impl Asker for NoDialog {
    fn start(&mut self, _host: &str, _kind: PermissionKind) -> bool {
        false
    }

    fn poll(&mut self) -> Option<SystemAnswer> {
        None
    }
}

#[cfg(feature = "bus")]
pub use bus::BusAsker;

#[cfg(feature = "bus")]
mod bus {
    use super::{Asker, SystemAnswer};
    use crate::engine::PermissionKind;
    use std::path::PathBuf;
    use std::sync::mpsc::{channel, Receiver, TryRecvError};
    use std::time::Duration;
    use ultar_bus::messages::sysdialog::{
        AskPermission, Decision, Permission, CALL_TIMEOUT_MS, REASON_LOCAL_SITE,
    };
    use ultar_bus::{Client, ClientOptions, Text, TextArg};

    /// The app id of the browser; the system dialog names the app by the caller's bus
    /// identity (`app.browser`) whatever is written here.
    pub const APP_ID: &str = "browser";

    /// The question as it goes to the system dialog: the site is shown verbatim in the
    /// dialog's own text (`dialog.permission.site`).
    pub fn question(host: &str, kind: PermissionKind) -> AskPermission {
        let permission = match kind {
            PermissionKind::Camera => Permission::Camera,
            PermissionKind::Microphone => Permission::Microphone,
            PermissionKind::Location => Permission::Location,
            PermissionKind::Notifications => Permission::Notifications,
        };
        ask(permission, "dialog.permission.site", host)
    }

    /// The question for one device of the home network. It names the address: a page from the
    /// internet can give any name to it.
    pub fn home_question(device: &str) -> AskPermission {
        ask(Permission::LocalNetwork, REASON_LOCAL_SITE, device)
    }

    fn ask(permission: Permission, reason: &str, shown: &str) -> AskPermission {
        AskPermission {
            app_id: APP_ID.to_owned(),
            app_name: format!("app.{APP_ID}"),
            permission,
            reason: Some(Text::key(reason).with(TextArg::Verbatim(shown.to_owned()))),
        }
    }

    /// What the dialog's decision means for the browser.
    pub fn answer(decision: Option<Decision>) -> SystemAnswer {
        match decision {
            Some(Decision::AllowOnce) => SystemAnswer::Once,
            Some(Decision::AllowAlways) => SystemAnswer::Always,
            Some(Decision::Deny) | None => SystemAnswer::Deny,
        }
    }

    /// Asks over the system bus, each question on a thread of its own (the window goes on).
    #[derive(Debug)]
    pub struct BusAsker {
        socket: PathBuf,
        waiting: Option<Receiver<SystemAnswer>>,
    }

    impl BusAsker {
        /// Asks through the bus socket `socket` (`ULTAR_BUS_SOCKET` of the launcher).
        pub fn new(socket: PathBuf) -> BusAsker {
            BusAsker {
                socket,
                waiting: None,
            }
        }

        fn ask(&mut self, ask: AskPermission) -> bool {
            if self.waiting.is_some() {
                return false;
            }
            let (tx, rx) = channel();
            let socket = self.socket.clone();
            let started = std::thread::Builder::new()
                .name("web-ask".into())
                .spawn(move || {
                    let decision = Client::connect(&socket, ClientOptions::named(APP_ID))
                        .ok()
                        .and_then(|client| {
                            let wait = Duration::from_millis(CALL_TIMEOUT_MS);
                            let reply = client.call(&ask, wait).ok();
                            client.close();
                            reply
                        })
                        .map(|r| r.decision);
                    let _ = tx.send(answer(decision));
                });
            if started.is_err() {
                return false;
            }
            self.waiting = Some(rx);
            true
        }
    }

    impl Asker for BusAsker {
        fn start(&mut self, host: &str, kind: PermissionKind) -> bool {
            self.ask(question(host, kind))
        }

        fn start_home(&mut self, device: &str) -> bool {
            self.ask(home_question(device))
        }

        fn poll(&mut self) -> Option<SystemAnswer> {
            let rx = self.waiting.as_ref()?;
            let got = match rx.try_recv() {
                Ok(a) => a,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => SystemAnswer::Deny,
            };
            self.waiting = None;
            Some(got)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_site_goes_verbatim_into_the_systems_own_text() {
            let q = question("cam.example", PermissionKind::Camera);
            assert_eq!(q.permission, Permission::Camera);
            assert_eq!(q.app_name, "app.browser");
            let reason = q.reason.unwrap();
            assert_eq!(reason.key, "dialog.permission.site");
            assert_eq!(reason.args, [TextArg::Verbatim("cam.example".into())]);
            assert_eq!(
                question("x", PermissionKind::Notifications).permission,
                Permission::Notifications
            );
            let q = home_question("fritz.box (192.168.178.1)");
            assert_eq!(q.permission, Permission::LocalNetwork);
            let reason = q.reason.clone().unwrap();
            assert_eq!(reason.key, "dialog.permission.local_site");
            let shown = TextArg::Verbatim("fritz.box (192.168.178.1)".into());
            assert_eq!(reason.args, [shown]);
            // "this time" is one of the answers
            assert!(!ultar_bus::messages::sysdialog::two_choices(&q));
            assert_eq!(answer(None), SystemAnswer::Deny);
            assert_eq!(answer(Some(Decision::AllowAlways)), SystemAnswer::Always);
        }

        #[test]
        fn without_a_bus_the_answer_is_no() {
            let mut a = BusAsker::new(PathBuf::from("/nonexistent/bus.sock"));
            assert!(a.start("x.example", PermissionKind::Location));
            assert!(
                !a.start("y.example", PermissionKind::Location),
                "one at a time"
            );
            let mut got = None;
            for _ in 0..200 {
                got = a.poll();
                if got.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(got, Some(SystemAnswer::Deny));
        }
    }
}
