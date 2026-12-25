//! What the window asks the drive service and takes from it. It never waits for an answer: how
//! full the drives are is measured at the drives, and a slow stick answers late – the window
//! stood still for as long as one was written (QEMU, 25.12.2026).

use super::{Ask, DisksApp, FORMATTING};
use std::time::{Duration, Instant};
use ultar_bus::messages::volumes::{Space as Usage, VolumesState};
use ultar_ui::ui::UiError;

/// How it stands with the question how full the drives are.
#[derive(Default)]
pub(super) struct Measure {
    /// The service answered once, or did not: until then the window says that it is looking.
    pub(super) known: bool,
    /// An answer is waited for.
    asked: bool,
    /// Something changed since it was asked: once more after that answer.
    again: bool,
}

impl DisksApp {
    /// Takes the service's drive lists.
    fn take(&mut self, state: VolumesState) {
        self.drives = state.mounted;
        self.ejected = state.ejected;
        self.encrypted = state.encrypted;
        self.formatting = state.formatting;
        // (a change of a disk that goes on or ended: the disks are looked at again)
        self.plates.work = state.work;
        self.ask_plates();
        let running: Vec<String> = self.formatting.iter().map(|f| f.id.clone()).collect();
        self.background.retain(|id| running.contains(id));
        // done: the drive stands there again, under its new name
        if self.formatting.is_empty() && self.notice.as_ref().is_some_and(|n| n.0 == FORMATTING) {
            self.notice = None;
        }
    }

    /// Asks the service how things stand; `true` when something the window shows changed.
    pub(super) fn ask(&mut self) -> bool {
        let before = self.shown();
        if let Some(state) = self.port.changed() {
            self.take(state);
        }
        self.measure.again = self.measure.asked;
        if !std::mem::replace(&mut self.measure.asked, true) {
            self.port.ask_usage();
        }
        let measured = self.take_spaces();
        self.ask_plates();
        // a question about a drive that is gone is gone too
        if self.asking.as_ref().is_some_and(|a| !self.formats(&a.id)) {
            self.asking = None;
        }
        measured || self.shown() != before
    }

    /// Takes how full the drives are, once the service answered; whether the window shows
    /// something else then.
    fn take_spaces(&mut self) -> bool {
        let Some(spaces) = self.port.usage() else {
            return false;
        };
        self.measure.asked = std::mem::take(&mut self.measure.again);
        if self.measure.asked {
            self.port.ask_usage();
        }
        let first = !std::mem::replace(&mut self.measure.known, true);
        std::mem::replace(&mut self.spaces, spaces) != self.spaces || first
    }

    /// Everything of the service the window shows.
    fn shown(&self) -> (VolumesState, Option<Vec<Usage>>, Option<Ask>) {
        let state = VolumesState {
            mounted: self.drives.clone(),
            ejected: self.ejected.clone(),
            formatting: self.formatting.clone(),
            encrypted: self.encrypted.clone(),
            ..VolumesState::default()
        };
        (state, self.spaces.clone(), self.asking.clone())
    }

    /// Asks the service how things stand and builds the window anew when that changed
    /// anything (the binary does this every few seconds: the focus must not get lost).
    pub fn refresh(&mut self) -> Result<(), UiError> {
        // (like `poll`: not under the person's finger)
        if !self.ui.is_busy() && self.ask() {
            self.rebuild()?;
        }
        Ok(())
    }

    /// Takes what the service sent and answered; `true`: the window changed.
    pub fn poll(&mut self) -> Result<bool, UiError> {
        // The person clicks on the window they see: it stays until the button is let go. The
        // name of a drive that had just been mounted came between press and release, the
        // window was built anew, and "Eject" did nothing (CI, 25.12.2026).
        if self.ui.is_busy() {
            return Ok(false);
        }
        let state = self.port.changed();
        let told = state.is_some();
        if let Some(state) = state {
            self.take(state);
            self.ask();
        }
        let measured = self.take_spaces();
        let new = self.take_plates() || measured || told;
        if new {
            self.rebuild()?;
        }
        Ok(new)
    }

    /// Whether an answer is waited for: the binary looks sooner then.
    pub fn waits(&self) -> bool {
        self.measure.asked
    }

    /// Waits at most `most` for the first answer, so that a window that opens shows its drives
    /// at once and not first that it is looking.
    pub fn first_look(&mut self, most: Duration) -> Result<(), UiError> {
        let end = Instant::now() + most;
        while !self.measure.known && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
            self.poll()?;
        }
        Ok(())
    }
}
