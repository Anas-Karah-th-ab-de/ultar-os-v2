//! ATT (Core Vol 3 Part F) and the GATT client steps for HID over GATT (HOGP 1.0): find the HID
//! service and its characteristics. A device with a report map (0x2A4B) and reports (0x2A4D)
//! runs in report protocol (`att_report.rs`: map read whole, report references read, input
//! reports enabled); a device without, or whose map is not understood, in boot protocol (boot
//! keyboard / boot mouse inputs). Once input runs, the battery level (Battery Service 0x180F,
//! characteristic 0x2A19) is read, and its notifications are enabled where the device offers
//! them, if the device listed the service before its HID service. Our own GATT server holds
//! nothing: every request of the peer is answered "request not supported" (the MTU
//! exchange with the default 23).

use super::hci::Rd;

const UUID_PRIMARY: u16 = 0x2800;
const UUID_CHARACTERISTIC: u16 = 0x2803;
const UUID_CCCD: u16 = 0x2902;
const UUID_HID: u16 = 0x1812;
const UUID_BOOT_KEYBOARD_IN: u16 = 0x2A22;
const UUID_BOOT_MOUSE_IN: u16 = 0x2A33;
const UUID_PROTOCOL_MODE: u16 = 0x2A4E;
const UUID_BATTERY: u16 = 0x180F;
const UUID_BATTERY_LEVEL: u16 = 0x2A19;
const UUID_REPORT_MAP: u16 = 0x2A4B;
const UUID_REPORT: u16 = 0x2A4D;
const UUID_REPORT_REF: u16 = 0x2908;
const MAX_CHARS: usize = 64;

#[path = "att_report.rs"]
mod report;

/// What the client reports.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Note {
    /// Ready: has a boot keyboard / boot mouse.
    Ready {
        /// Boot keyboard input enabled.
        keyboard: bool,
        /// Boot mouse input enabled.
        mouse: bool,
    },
    /// A boot keyboard report.
    Keyboard(Vec<u8>),
    /// A boot mouse report.
    Mouse(Vec<u8>),
    /// The device has no usable HID service or refused (ATT error code, 0 = none).
    Failed(u8),
    /// The battery level in percent (4.2d), read or notified.
    Battery(u8),
    /// The report map of a device in report protocol (comes right before [`Note::Ready`]).
    Map(Vec<u8>),
    /// An input report in report protocol.
    Report {
        /// Report id (0: the device uses none).
        id: u8,
        /// The report without its id.
        data: Vec<u8>,
    },
}

/// Where reading the battery level stands (only after the input runs).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BatteryStep {
    /// Not asked (yet), or done, or the device has none.
    Idle,
    /// Characteristics of the battery service asked.
    Chars,
    /// The level asked.
    Read,
    /// The level's descriptors asked (its CCCD).
    Descs,
    /// Its notifications being enabled.
    Enable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Services,
    Chars,
    MapRead,
    ReportDescs,
    ReportRef,
    Descriptors,
    Enable,
    Ready,
    Over,
}

/// The HOGP client of one link.
pub struct Hogp {
    phase: Phase,
    hid: Option<(u16, u16)>,
    chars: Vec<(u16, u16, u16)>,
    /// (value handle, CCCD handle, is keyboard).
    targets: Vec<(u16, u16, bool)>,
    next: usize,
    keyboard: Option<u16>,
    mouse: Option<u16>,
    /// Handle range of the battery service, if listed before the HID service.
    battery: Option<(u16, u16)>,
    battery_step: BatteryStep,
    /// The battery level's value handle and whether it notifies.
    battery_level: Option<(u16, bool)>,
    /// Report protocol: the map read so far, the report characteristics.
    map: Vec<u8>,
    reports: Vec<report::Rep>,
    report_mode: bool,
}

fn read_by(op: u8, start: u16, end: u16, uuid: u16) -> Vec<u8> {
    let mut v = vec![op];
    for x in [start, end, uuid] {
        v.extend_from_slice(&x.to_le_bytes());
    }
    v
}

/// The answer of our (empty) server to a request of the peer; `None` for non-requests.
pub fn serve(pdu: &[u8]) -> Option<Vec<u8>> {
    let &op = pdu.first()?;
    match op {
        0x02 => Some(vec![0x03, 23, 0]),
        0x04 | 0x06 | 0x08 | 0x0A | 0x0C | 0x0E | 0x10 | 0x12 | 0x16 | 0x18 | 0x20 => {
            let h = pdu.get(1..3).map(|h| [h[0], h[1]]).unwrap_or([0, 0]);
            let code = if matches!(op, 0x04 | 0x06 | 0x08 | 0x10) {
                0x0A
            } else {
                0x06
            };
            Some(vec![0x01, op, h[0], h[1], code])
        }
        0x1D => Some(vec![0x1E]),
        _ => None,
    }
}

impl Hogp {
    /// A client; the first request to send.
    pub fn start() -> (Self, Vec<u8>) {
        let me = Self {
            phase: Phase::Services,
            hid: None,
            chars: Vec::new(),
            targets: Vec::new(),
            next: 0,
            keyboard: None,
            mouse: None,
            battery: None,
            battery_step: BatteryStep::Idle,
            battery_level: None,
            map: Vec::new(),
            reports: Vec::new(),
            report_mode: false,
        };
        (me, read_by(0x10, 1, 0xFFFF, UUID_PRIMARY))
    }

    /// Ready to deliver input.
    pub fn ready(&self) -> bool {
        self.phase == Phase::Ready
    }

    /// A PDU from the peer (responses, notifications): what to send, what happened.
    pub fn pdu(&mut self, pdu: &[u8]) -> (Vec<Vec<u8>>, Vec<Note>) {
        let Some((&op, body)) = pdu.split_first() else {
            return (vec![], vec![]);
        };
        if op == 0x1B {
            return (vec![], self.notification(body));
        }
        if let Some(answer) = serve(pdu) {
            return (vec![answer], vec![]);
        }
        if self.phase == Phase::Ready {
            // after the input runs only the battery is asked; an answer it does not like ends
            // the battery reading, never the input
            return self.battery_answer(op, body);
        }
        let step = match (op, self.phase) {
            (0x11, Phase::Services) => self.services(body),
            (0x09, Phase::Chars) => self.chars(body),
            (0x05, Phase::Descriptors) => self.descriptors(body),
            (0x13, Phase::Enable) => self.enabled(),
            (0x0B | 0x0D, Phase::MapRead) => self.map_part(body),
            (0x05, Phase::ReportDescs) => self.report_descs(body),
            (0x0B, Phase::ReportRef) => self.report_ref(body),
            (0x01, _) => self.error(body),
            _ => Err(0),
        };
        match step {
            Ok((send, notes)) => (send, notes),
            Err(code) => {
                self.phase = Phase::Over;
                (vec![], vec![Note::Failed(code)])
            }
        }
    }

    fn notification(&self, body: &[u8]) -> Vec<Note> {
        if self.phase != Phase::Ready || body.len() < 2 {
            return vec![];
        }
        let h = u16::from_le_bytes([body[0], body[1]]);
        let value = body[2..].to_vec();
        if self.battery_level.is_some_and(|b| b.0 == h) {
            return value
                .first()
                .map_or(vec![], |&v| vec![Note::Battery(v.min(100))]);
        }
        if self.report_mode {
            let id = self
                .reports
                .iter()
                .find(|r| r.value == h && r.input)
                .map(|r| r.id);
            return id.map_or(vec![], |id| vec![Note::Report { id, data: value }]);
        }
        if Some(h) == self.keyboard {
            vec![Note::Keyboard(value)]
        } else if Some(h) == self.mouse {
            vec![Note::Mouse(value)]
        } else {
            vec![]
        }
    }

    fn services(&mut self, body: &[u8]) -> Result<(Vec<Vec<u8>>, Vec<Note>), u8> {
        let mut r = Rd(body);
        let len = usize::from(r.u8().map_err(|_| 0u8)?);
        if len != 6 && len != 20 {
            return Err(0);
        }
        let mut last = 0u16;
        while let Ok(e) = r.take(len) {
            let (s, end) = (
                u16::from_le_bytes([e[0], e[1]]),
                u16::from_le_bytes([e[2], e[3]]),
            );
            if end < s || s <= last {
                return Err(0);
            }
            let uuid = (len == 6).then(|| u16::from_le_bytes([e[4], e[5]]));
            if uuid == Some(UUID_HID) && self.hid.is_none() {
                self.hid = Some((s, end));
            }
            if uuid == Some(UUID_BATTERY) && self.battery.is_none() {
                self.battery = Some((s, end));
            }
            last = end;
        }
        if self.hid.is_some() || last == 0xFFFF {
            return self.begin_chars();
        }
        Ok((vec![read_by(0x10, last + 1, 0xFFFF, UUID_PRIMARY)], vec![]))
    }

    fn begin_chars(&mut self) -> Result<(Vec<Vec<u8>>, Vec<Note>), u8> {
        let (s, e) = self.hid.ok_or(0u8)?;
        self.phase = Phase::Chars;
        Ok((vec![read_by(0x08, s, e, UUID_CHARACTERISTIC)], vec![]))
    }

    fn chars(&mut self, body: &[u8]) -> Result<(Vec<Vec<u8>>, Vec<Note>), u8> {
        let (_, end) = self.hid.ok_or(0u8)?;
        let mut r = Rd(body);
        let len = usize::from(r.u8().map_err(|_| 0u8)?);
        if len != 7 && len != 21 {
            return Err(0);
        }
        let mut last = self.chars.last().map(|c| c.0).unwrap_or(0);
        while let Ok(e) = r.take(len) {
            let decl = u16::from_le_bytes([e[0], e[1]]);
            let value = u16::from_le_bytes([e[3], e[4]]);
            if decl <= last || self.chars.len() >= MAX_CHARS {
                return Err(0);
            }
            let uuid = if len == 7 {
                u16::from_le_bytes([e[5], e[6]])
            } else {
                0
            };
            self.chars.push((decl, value, uuid));
            last = decl;
        }
        if last >= end {
            return self.begin_descriptors();
        }
        Ok((
            vec![read_by(0x08, last + 1, end, UUID_CHARACTERISTIC)],
            vec![],
        ))
    }

    fn begin_descriptors(&mut self) -> Result<(Vec<Vec<u8>>, Vec<Note>), u8> {
        let has = |uuid| self.chars.iter().any(|c: &(u16, u16, u16)| c.2 == uuid);
        if has(UUID_REPORT_MAP) && has(UUID_REPORT) {
            return self.begin_report();
        }
        self.begin_boot()
    }

    /// Boot protocol: the boot inputs' CCCDs found one after the other, then enabled.
    fn begin_boot(&mut self) -> Result<(Vec<Vec<u8>>, Vec<Note>), u8> {
        self.report_mode = false;
        self.reports.clear();
        let find = |uuid| self.chars.iter().find(|c| c.2 == uuid).map(|c| c.1);
        self.keyboard = find(UUID_BOOT_KEYBOARD_IN);
        self.mouse = find(UUID_BOOT_MOUSE_IN);
        let mut send = Vec::new();
        if let Some(h) = find(UUID_PROTOCOL_MODE) {
            let mut w = vec![0x52];
            w.extend_from_slice(&h.to_le_bytes());
            w.push(0); // boot protocol
            send.push(w);
        }
        self.targets = [(self.keyboard, true), (self.mouse, false)]
            .into_iter()
            .filter_map(|(h, k)| h.map(|h| (h, 0, k)))
            .collect();
        if self.targets.is_empty() {
            return Err(0);
        }
        self.next = 0;
        send.push(self.find_info()?);
        self.phase = Phase::Descriptors;
        Ok((send, vec![]))
    }

    fn find_info(&self) -> Result<Vec<u8>, u8> {
        let (value, _, _) = *self.targets.get(self.next).ok_or(0u8)?;
        self.find_info_of(value)
    }

    /// Find Information over the descriptors of the characteristic with value handle `value`.
    fn find_info_of(&self, value: u16) -> Result<Vec<u8>, u8> {
        let (_, hid_end) = self.hid.ok_or(0u8)?;
        let end = self
            .chars
            .iter()
            .map(|c| c.0)
            .filter(|&d| d > value)
            .min()
            .map(|d| d - 1)
            .unwrap_or(hid_end);
        let mut v = vec![0x04];
        v.extend_from_slice(&value.saturating_add(1).to_le_bytes());
        v.extend_from_slice(&end.to_le_bytes());
        Ok(v)
    }

    fn descriptors(&mut self, body: &[u8]) -> Result<(Vec<Vec<u8>>, Vec<Note>), u8> {
        let mut r = Rd(body);
        if r.u8().map_err(|_| 0u8)? != 1 {
            return Err(0);
        }
        while let Ok(e) = r.take(4) {
            if u16::from_le_bytes([e[2], e[3]]) == UUID_CCCD {
                let cccd = u16::from_le_bytes([e[0], e[1]]);
                let t = self.targets.get_mut(self.next).ok_or(0u8)?;
                t.1 = cccd;
                let mut w = vec![0x12];
                w.extend_from_slice(&cccd.to_le_bytes());
                w.extend_from_slice(&[0x01, 0x00]);
                self.phase = Phase::Enable;
                return Ok((vec![w], vec![]));
            }
        }
        Err(0)
    }

    fn enabled(&mut self) -> Result<(Vec<Vec<u8>>, Vec<Note>), u8> {
        self.next += 1;
        if self.next < self.targets.len() {
            if self.report_mode {
                return Ok((vec![report::enable(self.targets[self.next].1)], vec![]));
            }
            self.phase = Phase::Descriptors;
            return Ok((vec![self.find_info()?], vec![]));
        }
        self.phase = Phase::Ready;
        let mut notes = Vec::new();
        let (keyboard, mouse) = if self.report_mode {
            notes.push(Note::Map(self.map.clone()));
            report::kinds(&self.map)
        } else {
            (self.keyboard.is_some(), self.mouse.is_some())
        };
        notes.push(Note::Ready { keyboard, mouse });
        let mut send = Vec::new();
        if let Some((s, e)) = self.battery {
            self.battery_step = BatteryStep::Chars;
            send.push(read_by(0x08, s, e, UUID_CHARACTERISTIC));
        }
        Ok((send, notes))
    }

    /// An answer while the input runs: the battery service's characteristics, then its level.
    fn battery_answer(&mut self, op: u8, body: &[u8]) -> (Vec<Vec<u8>>, Vec<Note>) {
        let step = self.battery_step;
        self.battery_step = BatteryStep::Idle;
        match (op, step) {
            (0x09, BatteryStep::Chars) => {
                let mut r = Rd(body);
                if r.u8().ok() != Some(7) {
                    return (vec![], vec![]);
                }
                while let Ok(e) = r.take(7) {
                    if u16::from_le_bytes([e[5], e[6]]) == UUID_BATTERY_LEVEL {
                        let value = u16::from_le_bytes([e[3], e[4]]);
                        let notify = e[2] & 0x10 != 0;
                        let inside = self
                            .battery
                            .is_some_and(|(s, end)| (s..=end).contains(&value));
                        if !inside {
                            return (vec![], vec![]);
                        }
                        self.battery_step = BatteryStep::Read;
                        self.battery_level = Some((value, notify));
                        let mut read = vec![0x0A];
                        read.extend_from_slice(&value.to_le_bytes());
                        return (vec![read], vec![]);
                    }
                }
                (vec![], vec![])
            }
            (0x0B, BatteryStep::Read) => {
                let notes = match body.first() {
                    Some(&level) if level <= 100 => vec![Note::Battery(level)],
                    _ => vec![],
                };
                (self.battery_notify(), notes)
            }
            (0x05, BatteryStep::Descs) => (self.battery_cccd(body), vec![]),
            (0x13, BatteryStep::Enable) => (vec![], vec![]),
            _ => {
                // not ours (an error, something unasked): the battery step stays where it was
                // only if nothing was waiting
                self.battery_step = if op == 0x01 { BatteryStep::Idle } else { step };
                (vec![], vec![])
            }
        }
    }

    /// After the level was read: its descriptors, if it notifies.
    fn battery_notify(&mut self) -> Vec<Vec<u8>> {
        let (Some((value, true)), Some((_, end))) = (self.battery_level, self.battery) else {
            return vec![];
        };
        if value >= end {
            return vec![];
        }
        self.battery_step = BatteryStep::Descs;
        let mut v = vec![0x04];
        v.extend_from_slice(&(value + 1).to_le_bytes());
        v.extend_from_slice(&end.to_le_bytes());
        vec![v]
    }

    /// The level's descriptors: its CCCD gets notifications on.
    fn battery_cccd(&mut self, body: &[u8]) -> Vec<Vec<u8>> {
        let mut r = Rd(body);
        if r.u8().ok() != Some(1) {
            return vec![];
        }
        while let Ok(e) = r.take(4) {
            if u16::from_le_bytes([e[2], e[3]]) == UUID_CCCD {
                self.battery_step = BatteryStep::Enable;
                return vec![report::enable(u16::from_le_bytes([e[0], e[1]]))];
            }
        }
        vec![]
    }

    fn error(&mut self, body: &[u8]) -> Result<(Vec<Vec<u8>>, Vec<Note>), u8> {
        let (req, code) = match body {
            [req, _, _, code, ..] => (*req, *code),
            _ => return Err(0),
        };
        if matches!(
            self.phase,
            Phase::MapRead | Phase::ReportDescs | Phase::ReportRef
        ) {
            return self.report_error(req, code);
        }
        match (req, code, self.phase) {
            (0x10, 0x0A, Phase::Services) if self.hid.is_some() => self.begin_chars(),
            (0x08, 0x0A, Phase::Chars) if !self.chars.is_empty() => self.begin_descriptors(),
            _ => Err(code),
        }
    }
}

#[cfg(test)]
#[path = "att_tests.rs"]
mod tests;
