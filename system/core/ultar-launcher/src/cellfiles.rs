//! The files channel of apps from other systems (OFFEN-PLAN 9.6d, `docs/archiv/integration/file-picker.md`).
//!
//! Their cell has no bus. The launcher gives the bridge in the cell one connected socket
//! ([`ultar_bus::cellfiles`]): a Linux or Windows program's as its standard input, an Android app's
//! ahead of the lines its runtime reads there. Over it the app asks for
//! a file as a native one does with `launcher.pick`, and saves with `save_begin`/`save_end`. The
//! rights are those of a native app: the person chooses in the Files window with the system's
//! frame, the app gets that one file open and no path, only while its window runs. Who asks is
//! never said by the app: the socket belongs to one start of one app.

use crate::handover::{CellAsker, Handover};
use crate::instances::Key;
use crate::launcher::{lock, Launcher};
use crate::rightsfile::app_identity;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use ultar_bus::cellfiles::{Answer, Ask, Channel};
use ultar_bus::messages::launcher::Role;

/// Choices that may wait for the thread that starts the Files window.
const QUEUE: usize = 8;
/// Pause between two questions of one cell: a program that asks without end costs nothing.
const PAUSE: Duration = Duration::from_millis(20);

type Job = Box<dyn FnOnce() + Send>;

/// The thread that starts the pickers, made with the first question; it lives as long as the
/// launcher. A cell ends with the thread that started it (`PR_SET_PDEATHSIG`), so the Files window
/// must not be started by the thread of the asking cell.
#[derive(Default)]
pub(crate) struct Starter(Mutex<Option<mpsc::SyncSender<Job>>>);

impl Starter {
    fn run(&self, job: Job) -> bool {
        let mut slot = lock(&self.0);
        if slot.is_none() {
            let (jobs, queue) = mpsc::sync_channel::<Job>(QUEUE);
            let started = std::thread::Builder::new()
                .name("ultar-launcher-cellpick".into())
                .spawn(move || queue.iter().for_each(|job| job()));
            *slot = started.is_ok().then_some(jobs);
        }
        slot.as_ref().is_some_and(|jobs| jobs.try_send(job).is_ok())
    }
}

/// Whether the app `key` gets the channel: the window of an app from another system.
pub(crate) fn has_channel(key: &Key) -> bool {
    key.1 == Role::Ui && crate::foreign::is_foreign_id(&key.0)
}

/// Answers the questions of one cell until it closes its end. `pick` asks the person; `kept`
/// tells them what an earlier run left in the app's folder, once for this start.
pub fn answer_cell(
    stream: UnixStream,
    caller: &str,
    handover: &Handover,
    pick: &dyn Fn(ultar_bus::messages::filepick::Purpose, String, CellAsker),
    kept: &dyn Fn(),
) {
    if stream.set_nonblocking(true).is_err() {
        return;
    }
    let (mut channel, mut told) = (Channel::new(stream), false);
    loop {
        match ultar_sys::poll_readable(&[channel.stream().as_fd()], None) {
            Ok(ready) if ready.first() == Some(&true) => {}
            Ok(_) => continue,
            Err(_) => break,
        }
        let (ask, fd) = match channel.next_ask() {
            Ok(Some(ask)) => ask,
            Ok(None) => continue,
            Err(_) => break,
        };
        let Ok(stream) = channel.stream().try_clone() else {
            break;
        };
        let asker = CellAsker {
            stream,
            id: ask.id(),
        };
        match ask {
            Ask::Pick { purpose, name, .. } => pick(purpose, name, asker),
            Ask::Begin { .. } => match fd.map(|fd| handover.save_begin(caller, &fd)) {
                Some(Ok((copy, reply))) => {
                    let ticket = reply.ticket;
                    asker.say(&Answer::Copy { ticket }, Some(&copy));
                }
                _ => {
                    asker.say(&Answer::Refused, None);
                }
            },
            Ask::End { ticket, keep, .. } => match handover.save_end(caller, ticket, keep) {
                Ok(end) => {
                    asker.say(&Answer::Saved(end.saved), None);
                }
                Err(_) => {
                    asker.say(&Answer::Refused, None);
                }
            },
            Ask::Kept { .. } => {
                asker.say(&Answer::Saved(true), None);
                if !std::mem::replace(&mut told, true) {
                    kept();
                }
            }
        }
        std::thread::sleep(PAUSE);
    }
    handover.cell_gone(caller);
}

impl Launcher {
    /// Serves the channel of the app `key` on a thread of its own, which ends with the cell.
    pub(crate) fn serve_cell(self: &Arc<Self>, key: &Key, stream: Option<UnixStream>) {
        let Some(stream) = stream else { return };
        let (launcher, app) = (Arc::clone(self), key.0.clone());
        // without the thread the channel closes: the bridge says "not available"
        let _ = std::thread::Builder::new()
            .name("ultar-launcher-files".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let caller = app_identity(&app);
                answer_cell(
                    stream,
                    &caller,
                    &launcher.handover,
                    &|purpose, name, asker| {
                        launcher.pick_for_cell(&caller, purpose, name, asker);
                    },
                    &|| launcher.tell_unsaved_aside(&app),
                );
            });
    }

    fn pick_for_cell(
        self: &Arc<Self>,
        caller: &str,
        purpose: ultar_bus::messages::filepick::Purpose,
        name: String,
        asker: CellAsker,
    ) {
        if !self.may_pick(caller) {
            self.refused(caller);
            asker.say(&Answer::Refused, None);
            return;
        }
        let (launcher, caller) = (Arc::clone(self), caller.to_owned());
        let lost = asker.again();
        let queued = self.starter.run(Box::new(move || {
            let start =
                |uri: &str, own| crate::service::start_picker(&launcher, &caller, (uri, own));
            let handover = &launcher.handover;
            handover.pick_from_cell(&caller, (purpose, &name), asker, &start);
        }));
        if let (false, Some(lost)) = (queued, lost) {
            lost.say(&Answer::Refused, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appid::AppId;

    #[test]
    fn only_the_window_of_a_linux_or_windows_program_gets_the_channel() {
        let key = |id: &str, role| (AppId::new(id).unwrap(), role);
        assert!(has_channel(&key("foreign.deb-mousepad", Role::Ui)));
        assert!(has_channel(&key("foreign.exe-notepad", Role::Ui)));
        assert!(!has_channel(&key("foreign.deb-mousepad", Role::Service)));
        assert!(has_channel(&key("foreign.apk-chat", Role::Ui)));
        assert!(!has_channel(&key("editor", Role::Ui)));
    }
}
