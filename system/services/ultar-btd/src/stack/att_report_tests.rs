//! HOGP in report protocol against a GATT database as a keyboard+mouse serves it (GAP, battery
//! service with a notifying level, HID service with protocol mode, a report map longer than one
//! read, two input reports and an output report with their references), and against refusals.

use super::super::Hogp;
use crate::stack::att::Note;
use crate::stack::reportmap::tests::{keyboard, MOUSE};
use std::collections::VecDeque;

/// One attribute: handle, type, value.
type Attr = (u16, u16, Vec<u8>);

/// A GATT server over a list of attributes, as small as these tests need.
struct Db {
    attrs: Vec<Attr>,
    /// CCCDs written "on".
    on: Vec<u16>,
    /// Operations refused with an error code.
    refuse: Vec<(u8, u8)>,
}

fn le(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}

impl Db {
    /// The device: GAP 1–3, battery 4–7, HID 8–… (protocol mode, report map, three reports).
    fn device(map: &[u8]) -> Db {
        let mut a: Vec<Attr> = vec![
            (1, 0x2800, le(0x1800).to_vec()),
            (2, 0x2803, [&[0x02][..], &le(3), &le(0x2A00)].concat()),
            (3, 0x2A00, b"Combo".to_vec()),
            (4, 0x2800, le(0x180F).to_vec()),
            (5, 0x2803, [&[0x12][..], &le(6), &le(0x2A19)].concat()),
            (6, 0x2A19, vec![64]),
            (7, 0x2902, vec![0, 0]),
            (8, 0x2800, le(0x1812).to_vec()),
            (9, 0x2803, [&[0x06][..], &le(10), &le(0x2A4E)].concat()),
            (10, 0x2A4E, vec![1]),
            (11, 0x2803, [&[0x02][..], &le(12), &le(0x2A4B)].concat()),
            (12, 0x2A4B, map.to_vec()),
        ];
        // reports: (id, type) 1 input, 2 input, 1 output
        let mut h = 13u16;
        for (id, kind) in [(1u8, 1u8), (2, 1), (1, 2)] {
            a.push((h, 0x2803, [&[0x12][..], &le(h + 1), &le(0x2A4D)].concat()));
            a.push((h + 1, 0x2A4D, vec![0; 8]));
            if kind == 1 {
                a.push((h + 2, 0x2902, vec![0, 0]));
                a.push((h + 3, 0x2908, vec![id, kind]));
                h += 4;
            } else {
                a.push((h + 2, 0x2908, vec![id, kind]));
                h += 3;
            }
        }
        Db {
            attrs: a,
            on: vec![],
            refuse: vec![],
        }
    }

    fn end_of_service(&self, start: u16) -> u16 {
        let next = self
            .attrs
            .iter()
            .find(|a| a.1 == 0x2800 && a.0 > start)
            .map(|a| a.0 - 1);
        next.unwrap_or(self.attrs.last().map_or(start, |a| a.0))
    }

    fn range(r: &[u8]) -> (u16, u16) {
        (
            u16::from_le_bytes([r[1], r[2]]),
            u16::from_le_bytes([r[3], r[4]]),
        )
    }

    fn serve(&mut self, r: &[u8]) -> Option<Vec<u8>> {
        let op = *r.first()?;
        if let Some(&(_, code)) = self.refuse.iter().find(|x| x.0 == op) {
            return Some(vec![0x01, op, r[1], r[2], code]);
        }
        let not_found = |op: u8, h: u16| Some([&[0x01, op][..], &le(h), &[0x0A]].concat());
        match op {
            0x10 => {
                let (s, _) = Self::range(r);
                let mut out = vec![0x11, 6];
                for a in self.attrs.iter().filter(|a| a.1 == 0x2800 && a.0 >= s) {
                    out.extend_from_slice(&le(a.0));
                    out.extend_from_slice(&le(self.end_of_service(a.0)));
                    out.extend_from_slice(&a.2);
                }
                if out.len() == 2 {
                    not_found(op, s)
                } else {
                    Some(out)
                }
            }
            0x08 => {
                let (s, e) = Self::range(r);
                let mut out = vec![0x09, 7];
                for a in self
                    .attrs
                    .iter()
                    .filter(|a| a.1 == 0x2803 && (s..=e).contains(&a.0))
                    .take(3)
                {
                    out.extend_from_slice(&le(a.0));
                    out.extend_from_slice(&a.2);
                }
                if out.len() == 2 {
                    not_found(op, s)
                } else {
                    Some(out)
                }
            }
            0x04 => {
                let (s, e) = Self::range(r);
                let mut out = vec![0x05, 1];
                for a in self
                    .attrs
                    .iter()
                    .filter(|a| (s..=e).contains(&a.0) && a.1 != 0x2803)
                    .take(4)
                {
                    if a.1 == 0x2800 {
                        break;
                    }
                    out.extend_from_slice(&le(a.0));
                    out.extend_from_slice(&le(a.1));
                }
                if out.len() == 2 {
                    not_found(op, s)
                } else {
                    Some(out)
                }
            }
            0x0A | 0x0C => {
                let h = u16::from_le_bytes([r[1], r[2]]);
                let at = if op == 0x0C {
                    usize::from(u16::from_le_bytes([r[3], r[4]]))
                } else {
                    0
                };
                let v = &self.attrs.iter().find(|a| a.0 == h)?.2;
                if at > v.len() {
                    return Some(vec![0x01, op, r[1], r[2], 0x07]);
                }
                Some([&[op + 1][..], &v[at..v.len().min(at + 22)]].concat())
            }
            0x12 => {
                let h = u16::from_le_bytes([r[1], r[2]]);
                if r.get(3..5) == Some(&[1, 0]) {
                    self.on.push(h);
                }
                Some(vec![0x13])
            }
            0x52 => {
                let h = u16::from_le_bytes([r[1], r[2]]);
                if let Some(a) = self.attrs.iter_mut().find(|a| a.0 == h) {
                    a.2 = r[3..].to_vec();
                }
                None
            }
            _ => None,
        }
    }
}

/// Client and database talk until nothing is sent any more: what the client noted.
fn talk(c: &mut Hogp, db: &mut Db, first: Vec<u8>) -> Vec<Note> {
    let mut notes = Vec::new();
    let mut queue = VecDeque::from([first]);
    let mut turns = 0;
    while let Some(req) = queue.pop_front() {
        turns += 1;
        assert!(turns < 400, "the client keeps asking");
        if let Some(answer) = db.serve(&req) {
            let (send, n) = c.pdu(&answer);
            queue.extend(send);
            notes.extend(n);
        }
    }
    notes
}

fn combo() -> Vec<u8> {
    let mut m = keyboard();
    m.extend_from_slice(&MOUSE);
    m
}

#[test]
fn a_keyboard_and_mouse_in_report_protocol_with_battery_notifications() {
    let map = combo();
    assert!(map.len() > 3 * 22, "the map takes several reads");
    let mut db = Db::device(&map);
    let (mut c, first) = Hogp::start();
    let notes = talk(&mut c, &mut db, first);
    let at = notes
        .iter()
        .position(|n| *n == Note::Map(map.clone()))
        .expect("the whole map");
    assert_eq!(
        notes[at + 1],
        Note::Ready {
            keyboard: true,
            mouse: true
        }
    );
    assert!(notes.contains(&Note::Battery(64)));
    assert_eq!(
        db.attrs.iter().find(|a| a.0 == 10).unwrap().2,
        vec![1],
        "protocol mode: report"
    );
    // both input reports and the battery level notify; the output report has no CCCD to set
    let mut on = db.on.clone();
    on.sort_unstable();
    assert_eq!(on, vec![7, 15, 19]);
    // notifications: report 2 (mouse) by its handle, report 1, the battery, a stranger
    assert_eq!(
        c.pdu(&[0x1B, 18, 0, 1, 2, 3]).1,
        vec![Note::Report {
            id: 2,
            data: vec![1, 2, 3]
        }]
    );
    assert_eq!(
        c.pdu(&[0x1B, 14, 0, 0, 0, 4]).1,
        vec![Note::Report {
            id: 1,
            data: vec![0, 0, 4]
        }]
    );
    assert_eq!(
        c.pdu(&[0x1B, 6, 0, 250]).1,
        vec![Note::Battery(100)],
        "kept within 0..100"
    );
    assert!(
        c.pdu(&[0x1B, 0x99, 0, 1]).1.is_empty(),
        "unknown handles are dropped"
    );
    // the output report (handle 22) is no input
    assert!(c.pdu(&[0x1B, 22, 0, 1]).1.is_empty());
}

#[test]
fn a_map_not_understood_or_a_refused_reference_falls_back_to_boot() {
    // a map of nothing understood: boot protocol; the database has no boot inputs, so it fails
    // – but never with report protocol running on a map that was not read
    let mut db = Db::device(&[0x05, 0x08, 0x09, 0x01, 0x75, 0x01, 0x95, 0x01, 0x91, 0x02]);
    let (mut c, first) = Hogp::start();
    let notes = talk(&mut c, &mut db, first);
    assert!(notes
        .iter()
        .all(|n| !matches!(n, Note::Map(_) | Note::Ready { .. })));
    assert_eq!(notes.last(), Some(&Note::Failed(0)));
    // the same device with boot inputs added keeps running in boot protocol when reading the
    // map is refused (insufficient authentication on Read Blob)
    let mut db = Db::device(&combo());
    let end = db.attrs.last().unwrap().0;
    db.attrs.push((
        end + 1,
        0x2803,
        [&[0x12][..], &le(end + 2), &le(0x2A22)].concat(),
    ));
    db.attrs.push((end + 2, 0x2A22, vec![0; 8]));
    db.attrs.push((end + 3, 0x2902, vec![0, 0]));
    db.refuse.push((0x0C, 0x05));
    let (mut c, first) = Hogp::start();
    let notes = talk(&mut c, &mut db, first);
    assert!(
        notes.contains(&Note::Ready {
            keyboard: true,
            mouse: false
        }),
        "{notes:?}"
    );
    assert!(!notes.iter().any(|n| matches!(n, Note::Map(_))));
    assert!(db.on.contains(&(end + 3)));
    assert_eq!(
        c.pdu(&[0x1B, (end + 2) as u8, 0, 0, 0, 4, 0, 0, 0, 0, 0])
            .1
            .len(),
        1
    );
}
