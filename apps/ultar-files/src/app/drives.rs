//! The drives of the window (`volumes.state`): the mounted ones as places, the encrypted ones
//! that are closed with "Unlock…" (OFFEN-PLAN 9.9b, 9.6a).

use super::App;
use crate::fs::{AreaId, Fs, Loc};
use crate::model::Drive;
use crate::service::{Device, Mounted};
use crate::update;
use std::sync::Arc;
use std::time::Instant;
use ultar_i18n::units::drive_name;
use ultar_i18n::{plain_name, Translator};

/// The drive `m` as a place, with the name it is shown with.
fn drive_of(m: &Mounted, tr: &Translator) -> Option<Drive> {
    let last = m.uri.trim_end_matches('/').rsplit('/').next()?;
    crate::fs::check_name(last).ok()?;
    Some(Drive {
        id: m.id.clone(),
        name: drive_name(m.kind.word(), &m.label, m.size_bytes, tr),
        label: m.label.clone(),
        kind: m.kind,
        uri: m.uri.trim_end_matches('/').to_owned(),
        area: AreaId::Drive(last.to_owned()),
        internal: m.internal,
        read_only: m.read_only,
    })
}

impl App {
    /// The paired devices that take files, with the names they are shown with: everything in
    /// them is seen.
    pub(crate) fn paired(&mut self) -> Vec<Device> {
        let mut devices = self.ports.mesh.devices();
        for device in &mut devices {
            device.name = plain_name(&device.name).into_owned();
        }
        devices
    }

    /// Takes a new drive list from the drive service; `true` when it changed.
    pub(crate) fn poll_drives(&mut self) -> bool {
        let Some(mounted) = self.ports.volumes.changed() else {
            return false;
        };
        if let Some(root) = &self.root {
            self.fs = Arc::new(Fs::open(root));
        }
        let mut drives: Vec<_> = mounted
            .iter()
            .filter_map(|m| drive_of(m, self.ui.translator()))
            .filter(|d| self.fs.has(&d.area))
            .filter(|d| (self.state.outside.pick.as_ref()).is_none_or(|p| p.offers(&d.area)))
            .collect();
        // a drive that is put in comes below the others: no "Eject" moves under the pointer
        let ids = drives.iter().map(|d| d.id.clone()).collect();
        let order = self.state.sides.over.rows.arrange(ids, Instant::now());
        drives.sort_by_key(|d| order.iter().position(|id| *id == d.id));
        let gone = matches!(&self.state.folder.area, AreaId::Drive(_))
            && !drives.iter().any(|d| d.area == self.state.folder.area);
        self.state.sides.over.closed = match self.state.outside.pick {
            // (a picker shows what can be picked from now)
            Some(_) => Vec::new(),
            None => self.ports.volumes.closed(),
        };
        let opened = self.opened(&drives);
        self.state.drives = drives;
        let home = || {
            let first = self.state.places.first().cloned();
            Loc::root(first.unwrap_or(AreaId::Home))
        };
        if let Some(to) = opened.or_else(|| gone.then(home)) {
            let more = update::go(&mut self.state, to);
            self.apply(more);
        }
        true
    }

    /// The top of the encrypted drive that was opened from this window, once it is among
    /// `drives`.
    fn opened(&mut self, drives: &[Drive]) -> Option<Loc> {
        let over = &mut self.state.sides.over;
        let wanted = over.opening.as_ref()?;
        let there = drives.iter().find(|d| &d.id == wanted)?;
        over.opening = None;
        Some(Loc::root(there.area.clone()))
    }

    /// "Unlock…": the drive service asks for the password in the system dialog; the drive is
    /// shown when it is open.
    pub(crate) fn unlock(&mut self, id: String) {
        let key = match self.ports.volumes.unlock(&id) {
            Ok(true) => {
                self.state.sides.over.opening = Some(id);
                return;
            }
            Ok(false) => "files.notice.unlock_busy",
            Err(_) => "files.notice.unlock_failed",
        };
        self.state.notice = Some(update::notice_of(key, ""));
    }
}
