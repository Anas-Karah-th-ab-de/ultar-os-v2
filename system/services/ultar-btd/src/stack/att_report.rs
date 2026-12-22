//! HOGP in report protocol (HOGP 1.0 §4.4, §4.8): the report map read whole (Read, then Read
//! Blob while answers fill the MTU), each report's descriptors (CCCD, Report Reference) and
//! reference (report id, type) read, protocol mode set to report, every input report's
//! notifications enabled. A map this stack does not understand, or a device that refuses a
//! step, falls back to boot protocol (`begin_boot`) – never to no input.

use super::super::reportmap::{ReportMap, MAX_MAP};
use super::{
    Hogp, Note, Phase, UUID_CCCD, UUID_PROTOCOL_MODE, UUID_REPORT, UUID_REPORT_MAP, UUID_REPORT_REF,
};
use crate::stack::hci::Rd;

type Step = Result<(Vec<Vec<u8>>, Vec<Note>), u8>;

/// The answer of a full read fills the default MTU (23) less its opcode: the map goes on.
const FULL: usize = 22;
/// Most reports of one device looked at.
const MAX_REPORTS: usize = 16;

/// A report characteristic: value handle, its CCCD and Report Reference, report id, input.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Rep {
    pub(super) value: u16,
    cccd: u16,
    refh: u16,
    pub(super) id: u8,
    pub(super) input: bool,
}

/// Write Request "notifications on" to a CCCD.
pub(super) fn enable(cccd: u16) -> Vec<u8> {
    let mut w = vec![0x12];
    w.extend_from_slice(&cccd.to_le_bytes());
    w.extend_from_slice(&[0x01, 0x00]);
    w
}

fn read(op: u8, h: u16, offset: Option<u16>) -> Vec<u8> {
    let mut v = vec![op];
    v.extend_from_slice(&h.to_le_bytes());
    if let Some(o) = offset {
        v.extend_from_slice(&o.to_le_bytes());
    }
    v
}

/// What a read map says the device is (keys, pointer).
pub(super) fn kinds(map: &[u8]) -> (bool, bool) {
    ReportMap::parse(map).map_or((false, false), |m| m.kinds())
}

impl Hogp {
    fn char_value(&self, uuid: u16) -> Option<u16> {
        self.chars.iter().find(|c| c.2 == uuid).map(|c| c.1)
    }

    pub(super) fn begin_report(&mut self) -> Step {
        let h = self.char_value(UUID_REPORT_MAP).ok_or(0u8)?;
        self.report_mode = true;
        self.map.clear();
        self.reports = self
            .chars
            .iter()
            .filter(|c| c.2 == UUID_REPORT)
            .take(MAX_REPORTS)
            .map(|c| Rep {
                value: c.1,
                ..Rep::default()
            })
            .collect();
        self.phase = Phase::MapRead;
        Ok((vec![read(0x0A, h, None)], vec![]))
    }

    /// A part of the map (Read or Read Blob response).
    pub(super) fn map_part(&mut self, body: &[u8]) -> Step {
        let room = MAX_MAP.saturating_sub(self.map.len());
        self.map.extend_from_slice(&body[..body.len().min(room)]);
        if body.len() >= FULL && self.map.len() < MAX_MAP {
            let h = self.char_value(UUID_REPORT_MAP).ok_or(0u8)?;
            return Ok((vec![read(0x0C, h, Some(self.map.len() as u16))], vec![]));
        }
        self.map_done()
    }

    fn map_done(&mut self) -> Step {
        if ReportMap::parse(&self.map).is_none() {
            return self.begin_boot();
        }
        self.next = 0;
        self.report_step()
    }

    /// The descriptors of the next report, or the enabling once all are known.
    fn report_step(&mut self) -> Step {
        let Some(r) = self.reports.get(self.next).copied() else {
            return self.enable_reports();
        };
        self.phase = Phase::ReportDescs;
        Ok((vec![self.find_info_of(r.value)?], vec![]))
    }

    pub(super) fn report_descs(&mut self, body: &[u8]) -> Step {
        let mut rd = Rd(body);
        let format = rd.u8().map_err(|_| 0u8)?;
        let r = self.reports.get_mut(self.next).ok_or(0u8)?;
        while let (1, Ok(e)) = (format, rd.take(4)) {
            let h = u16::from_le_bytes([e[0], e[1]]);
            match u16::from_le_bytes([e[2], e[3]]) {
                UUID_CCCD => r.cccd = h,
                UUID_REPORT_REF => r.refh = h,
                _ => {}
            }
        }
        if r.refh != 0 {
            let h = r.refh;
            self.phase = Phase::ReportRef;
            return Ok((vec![read(0x0A, h, None)], vec![]));
        }
        self.next += 1;
        self.report_step()
    }

    pub(super) fn report_ref(&mut self, body: &[u8]) -> Step {
        if let (Some(r), [id, kind, ..]) = (self.reports.get_mut(self.next), body) {
            r.id = *id;
            r.input = *kind == 1;
        }
        self.next += 1;
        self.report_step()
    }

    /// Protocol mode "report", then the first input report's notifications.
    fn enable_reports(&mut self) -> Step {
        self.targets = self
            .reports
            .iter()
            .filter(|r| r.input && r.cccd != 0)
            .map(|r| (r.value, r.cccd, false))
            .collect();
        if self.targets.is_empty() {
            return self.begin_boot();
        }
        let mut send = Vec::new();
        if let Some(h) = self.char_value(UUID_PROTOCOL_MODE) {
            let mut w = vec![0x52];
            w.extend_from_slice(&h.to_le_bytes());
            w.push(1); // report protocol
            send.push(w);
        }
        self.next = 0;
        send.push(enable(self.targets[0].1));
        self.phase = Phase::Enable;
        Ok((send, vec![]))
    }

    /// An error while reading the map or the reports: the end of a long map ("attribute not
    /// long", "invalid offset"), a report without descriptors, or else boot protocol.
    pub(super) fn report_error(&mut self, req: u8, code: u8) -> Step {
        match (req, code, self.phase) {
            (0x0C, 0x07 | 0x0B, Phase::MapRead) => self.map_done(),
            (0x04, 0x0A, Phase::ReportDescs) | (0x0A, _, Phase::ReportRef) => {
                self.next += 1;
                self.report_step()
            }
            _ => self.begin_boot(),
        }
    }
}

#[cfg(test)]
#[path = "att_report_tests.rs"]
mod tests;
