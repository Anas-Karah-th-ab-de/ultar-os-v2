//! What the values of the performance tab were over the last two minutes: one line per value,
//! every line with the same readings in the same places.

use std::collections::{BTreeMap, VecDeque};
use ultar_bus::messages::tasks::SnapshotReply;
use ultar_ui::widgets::Readings;

/// Time between two readings (the window asks this often).
pub const STEP_MS: u64 = 2000;
/// Readings a line keeps: two minutes.
pub const ROOM: usize = 61;

/// What a line shows.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Line {
    /// All processors together, tenths of a percent.
    Processor,
    /// Memory in use, tenths of a percent.
    Memory,
    /// Graphics, tenths of a percent.
    Graphics,
    /// Bytes per second received by this interface.
    Received(String),
    /// Bytes per second sent by it.
    Sent(String),
    /// Bytes per second read from this disk.
    Read(String),
    /// Bytes per second written to it.
    Written(String),
}

/// The lines so far.
#[derive(Debug, Default)]
pub struct History {
    lines: BTreeMap<Line, VecDeque<Option<u64>>>,
    /// When the last reading was taken (the device's running time).
    last: Option<u64>,
}

/// The values of one reading.
fn values(s: &SnapshotReply) -> BTreeMap<Line, u64> {
    let mut out = BTreeMap::new();
    let mut put = |line, value: Option<u64>| value.map(|v| out.insert(line, v));
    put(Line::Processor, s.cpu_permille.map(u64::from));
    let used = s.memory_total.saturating_sub(s.memory_available);
    put(
        Line::Memory,
        used.saturating_mul(1000).checked_div(s.memory_total),
    );
    put(Line::Graphics, s.gpu_permille.map(u64::from));
    // (the first reading of the service has no rates yet)
    if s.cpu_permille.is_some() {
        for i in &s.interfaces {
            put(Line::Received(i.name.clone()), Some(i.rx_per_s));
            put(Line::Sent(i.name.clone()), Some(i.tx_per_s));
        }
        for d in &s.disks {
            put(Line::Read(d.name.clone()), Some(d.read_per_s));
            put(Line::Written(d.name.clone()), Some(d.written_per_s));
        }
    }
    out
}

impl History {
    /// Takes in a reading. One that comes much too soon (the window asked besides) is left out;
    /// the time in which nobody asked is a gap in every line.
    pub fn take(&mut self, s: &SnapshotReply) {
        let steps = match self.last {
            // the device was started anew, or the service answers for another one
            Some(last) if s.uptime_ms < last => {
                self.lines.clear();
                1
            }
            Some(last) => (s.uptime_ms - last + STEP_MS / 2) / STEP_MS,
            None => 1,
        };
        if steps == 0 {
            return;
        }
        self.last = Some(s.uptime_ms);
        let gaps = usize::try_from(steps - 1).unwrap_or(ROOM).min(ROOM);
        let mut now = values(s);
        let known = self.lines.values().map(VecDeque::len).max().unwrap_or(0);
        for line in now.keys() {
            // a new line begins now: the places before it are empty
            let empty = || std::iter::repeat_n(None, known).collect();
            self.lines.entry(line.clone()).or_insert_with(empty);
        }
        for (line, readings) in &mut self.lines {
            readings.extend(std::iter::repeat_n(None, gaps));
            readings.push_back(now.remove(line));
            let over = readings.len().saturating_sub(ROOM);
            readings.drain(..over);
        }
        self.lines.retain(|_, r| r.iter().any(Option::is_some));
    }

    /// The largest reading of `lines`.
    pub fn most(&self, lines: &[Line]) -> u64 {
        let all = lines.iter().filter_map(|line| self.lines.get(line));
        all.flatten().flatten().copied().max().unwrap_or(0)
    }

    /// The readings of `line` as shares of `scale`.
    pub fn readings(&self, line: &Line, scale: u64) -> Readings {
        let share = |v: u64| (v as f64 / scale.max(1) as f64) as f32;
        let readings = self.lines.get(line).into_iter().flatten();
        readings.map(|r| r.map(share)).collect()
    }
}

/// The end of a scale that shows `most`: 1, 2 or 5 with zeros after it in the unit it is
/// written in, so that it does not change with every reading; never below 10 KB per second –
/// an idle line stays low.
pub fn scale(most: u64) -> u64 {
    const STEPS: [u64; 9] = [1, 2, 5, 10, 20, 50, 100, 200, 500];
    let units = (1..=5).map(|power| 1_u64 << (10 * power));
    let mut ends = units.flat_map(|unit| STEPS.map(|step| step * unit));
    let most = most.max(10 << 10);
    ends.find(|end| *end >= most).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::tasks::Interface;

    fn at(uptime_ms: u64, cpu: u32, rx: Option<u64>) -> SnapshotReply {
        let one = |rx_per_s| Interface {
            name: "eth0".into(),
            rx_per_s,
            tx_per_s: 1,
            rx_total: 0,
            tx_total: 0,
        };
        SnapshotReply {
            uptime_ms,
            cpu_permille: Some(cpu),
            interfaces: rx.map(one).into_iter().collect(),
            ..SnapshotReply::default()
        }
    }

    fn cpu(h: &History) -> Vec<Option<f32>> {
        h.readings(&Line::Processor, 1000)
    }

    #[test]
    fn readings_stand_in_time_with_gaps_where_nobody_asked() {
        let mut h = History::default();
        h.take(&at(10_000, 100, None));
        h.take(&at(12_100, 200, Some(500)));
        // asked besides, half a second later: not a step
        h.take(&at(12_600, 900, None));
        assert_eq!(cpu(&h), [Some(0.1), Some(0.2)]);
        // a new line has the same places as the others
        let received = Line::Received("eth0".into());
        assert_eq!(h.readings(&received, 1000), [None, Some(0.5)]);
        // six seconds: two readings are missing; the interface is gone
        h.take(&at(18_000, 300, None));
        assert_eq!(cpu(&h), [Some(0.1), Some(0.2), None, None, Some(0.3)]);
        let gone = h.readings(&received, 1000);
        assert_eq!(gone, [None, Some(0.5), None, None, None]);
        assert_eq!(h.most(&[received.clone(), Line::Sent("eth0".into())]), 500);
        // long ago: only the new reading is left, and the gone interface's line with it
        h.take(&at(999_000, 400, None));
        assert_eq!(cpu(&h).len(), ROOM);
        assert_eq!(cpu(&h).iter().flatten().count(), 1);
        assert!(h.readings(&received, 1000).is_empty());
        // the device was started anew
        h.take(&at(5_000, 500, None));
        assert_eq!(cpu(&h), [Some(0.5)]);
    }

    #[test]
    fn a_scale_ends_at_a_round_number_and_not_too_low() {
        for (most, end) in [
            (0, 10 << 10),
            (10 << 10, 10 << 10),
            ((10 << 10) + 1, 20 << 10),
            (20_481, 50 << 10),
            (501 << 10, 1 << 20),
            (123_456_789, 200 << 20),
            (3 << 30, 5 << 30),
        ] {
            assert_eq!(scale(most), end, "{most}");
        }
        assert_eq!(scale(u64::MAX), u64::MAX);
    }
}
