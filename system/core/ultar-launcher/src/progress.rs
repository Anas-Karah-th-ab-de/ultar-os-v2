//! How far an installation got, for whoever follows it (topic `launcher.progress`).
//!
//! The package is read twice, piece by piece ([`ultar_pkg::open_stream_watched`], then
//! [`ultar_pkg::StreamedPackage::unpack_payload_watched`]): the first pass is the first
//! half of the percent, the second the other. A message goes out when the whole percent
//! rose – at most 101 per installation – and without waiting for the broker, so a slow or
//! missing bus never holds an installation up.

use crate::appid::AppId;
use crate::launcher::{lock, Launcher};
use ultar_bus::messages::launcher::Progress;
use ultar_bus::Client;

/// How often the last part of an installation says that it is still at work.
pub(crate) const FINISHING_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// While it lives, the last part of an installation is reported ([`Report::finishing`]).
pub(crate) struct Finishing {
    stop: Option<std::sync::mpsc::Sender<()>>,
}

impl Drop for Finishing {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

/// The share `done` of `of` in percent (0–100).
pub(crate) fn share(done: u64, of: u64) -> u8 {
    let percent = u128::from(done.min(of)) * 100 / u128::from(of.max(1));
    u8::try_from(percent).unwrap_or(100)
}

/// Reports one installation.
pub(crate) struct Report {
    bus: Option<Client>,
    package: String,
    app: String,
    last: Option<u8>,
}

impl Report {
    /// For the installation of `package` (as the caller named it).
    pub(crate) fn new(launcher: &Launcher, package: &str) -> Self {
        Self {
            bus: lock(&launcher.bus).clone(),
            package: package.to_owned(),
            app: String::new(),
            last: None,
        }
    }

    /// The signature was verified: the package is this app.
    pub(crate) fn app(&mut self, id: &AppId) {
        self.app = id.to_string();
    }

    /// The first pass (the check) read `done` of `of` bytes.
    pub(crate) fn checked(&mut self, done: u64, of: u64) {
        self.at(share(done, of) / 2);
    }

    /// The second pass (unpacking) read `done` of `of` bytes.
    pub(crate) fn unpacked(&mut self, done: u64, of: u64) {
        self.at(50 + share(done, of) / 2);
    }

    /// The percent to send for `percent`, if it rose.
    fn rise(&mut self, percent: u8) -> Option<u8> {
        if self.last.is_some_and(|last| percent <= last) {
            return None;
        }
        self.last = Some(percent);
        Some(percent)
    }

    /// The last part begins: the program is moved into place and the state written. Nothing
    /// of it is counted, so the share stays at 100 – but a step goes out now and then every
    /// [`FINISHING_EVERY`] until the returned guard is dropped, so whoever follows sees that
    /// the launcher is still at work (OFFEN-PLAN 2.6a (2): a long move no longer looks like a
    /// launcher that does not answer).
    pub(crate) fn finishing(&mut self) -> Finishing {
        self.last = Some(100);
        let Some(bus) = self.bus.clone() else {
            return Finishing { stop: None };
        };
        let step = Progress {
            package: self.package.clone(),
            app: self.app.clone(),
            percent: 100,
        };
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let beat = move || loop {
            let _ = bus.publish_unconfirmed(&step);
            match stopped.recv_timeout(FINISHING_EVERY) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                _ => return,
            }
        };
        let spawned = std::thread::Builder::new()
            .name("launcher-finishing".into())
            .stack_size(64 * 1024)
            .spawn(beat);
        Finishing {
            stop: spawned.ok().map(|_| stop),
        }
    }

    fn at(&mut self, percent: u8) {
        let (Some(percent), Some(bus)) = (self.rise(percent), &self.bus) else {
            return;
        };
        let _ = bus.publish_unconfirmed(&Progress {
            package: self.package.clone(),
            app: self.app.clone(),
            percent,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_percent_only_rises_and_each_pass_is_a_half() {
        assert_eq!(share(0, 0), 0);
        assert_eq!(share(1, 3), 33);
        assert_eq!(share(7, 7), 100);
        assert_eq!(share(9, 7), 100);
        assert_eq!(share(u64::MAX, u64::MAX), 100);
        let mut report = Report {
            bus: None,
            package: "/p.uap".into(),
            app: String::new(),
            last: None,
        };
        let sent: Vec<Option<u8>> = [0, 0, 1, 1, 50, 49, 100, 100]
            .into_iter()
            .map(|p| report.rise(p))
            .collect();
        let expected = [
            Some(0),
            None,
            Some(1),
            None,
            Some(50),
            None,
            Some(100),
            None,
        ];
        assert_eq!(sent, expected);
        // without a bus nothing is sent and nothing fails
        report.checked(1, 1);
        report.unpacked(1, 1);
        drop(report.finishing());
        assert_eq!(report.rise(100), None);
    }
}
