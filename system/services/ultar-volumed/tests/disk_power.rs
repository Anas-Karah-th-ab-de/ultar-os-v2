//! Power cut while a partition table is written (OFFEN-PLAN 9.9c, 9.13): after every write, and
//! with any part of what was written since the last flush lost, the disk names either the
//! partitions it had before or the new ones – never none and never a mixture.
#![allow(clippy::unwrap_used)]

use std::io::Result as IoResult;
use ultar_volumed::table::{apply, read, Disk, Gpt, Part, Step, Table, LINUX_FILES};

const MIB: u64 = 2048;
const SECTORS: u64 = 64 * MIB;

/// Bytes at both ends of the disk that hold the tables.
const EDGE: usize = 64 << 10;

/// A disk in memory: its two ends, nothing between them.
#[derive(Clone)]
struct Memory(Vec<u8>);

impl Memory {
    fn new() -> Memory {
        Memory(vec![0; 2 * EDGE])
    }

    /// Where the byte `at` of the disk is kept.
    fn place(at: u64) -> usize {
        let back = SECTORS * 512 - EDGE as u64;
        match at.checked_sub(back) {
            Some(behind) => EDGE + behind as usize,
            None => at as usize,
        }
    }
}

impl Disk for Memory {
    fn read(&self, at: u64, buf: &mut [u8]) -> IoResult<()> {
        buf.copy_from_slice(&self.0[Memory::place(at)..][..buf.len()]);
        Ok(())
    }
    fn write(&mut self, at: u64, data: &[u8]) -> IoResult<()> {
        let at = Memory::place(at);
        assert!(at >= EDGE || at + data.len() <= EDGE, "between the tables");
        self.0[at..][..data.len()].copy_from_slice(data);
        Ok(())
    }
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

fn parts(disk: &Memory) -> Option<Vec<Part>> {
    match read(disk, 512, SECTORS, None) {
        Table::Gpt(gpt) => Some(gpt.parts()),
        _ => None,
    }
}

/// Does `steps` on `disk` with a power cut at every point and random losses; `old` and `new` are
/// the only answers allowed. `anew`: before the change there was no GPT, so "none yet" is the old
/// answer.
fn cut_everywhere(disk: &Memory, steps: &[Step], old: Option<&[Part]>, new: &[Part]) -> usize {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut coin = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed & 1 == 1
    };
    let mut safe = disk.clone();
    let mut pending: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut tried = 0;
    for step in steps {
        match step {
            Step::Flush => {
                for (at, sector) in pending.drain(..) {
                    safe.write(at, &sector).unwrap();
                }
            }
            Step::Write(at, data) => {
                for (i, sector) in data.chunks(512).enumerate() {
                    pending.push((at + i as u64 * 512, sector.to_vec()));
                }
            }
        }
        for round in 0..40 {
            let mut torn = safe.clone();
            for (at, sector) in &pending {
                if round == 0 || (round > 1 && coin()) {
                    torn.write(*at, sector).unwrap();
                }
            }
            let seen = parts(&torn);
            let fine = seen.as_deref() == Some(new) || seen.as_deref() == old;
            assert!(fine, "after {step:.60?}: {seen:?}");
            tried += 1;
        }
    }
    assert_eq!(
        parts(&safe).as_deref(),
        Some(new),
        "all was flushed at the end"
    );
    tried
}

#[test]
fn a_power_cut_leaves_the_old_or_the_new_partitions() {
    let mut disk = Memory::new();
    let mut t = Gpt::new(512, SECTORS, [7; 16]);
    let mut tried = cut_everywhere(&disk, &t.steps(true), None, &[]);
    apply(&mut disk, &t.steps(true)).unwrap();
    let mut change = |t: &mut Gpt, how: &dyn Fn(&mut Gpt)| {
        let old = t.parts();
        how(t);
        let steps = t.steps(false);
        tried += cut_everywhere(&disk, &steps, Some(&old), &t.parts());
        apply(&mut disk, &steps).unwrap();
    };
    let make = |t: &mut Gpt, n: u64, name: &str| {
        let place = (MIB + n * 10 * MIB, 5 * MIB);
        let made = t.create(place, LINUX_FILES, [n as u8 + 1; 16], name);
        made.unwrap();
    };
    change(&mut t, &|t| make(t, 0, "eins"));
    change(&mut t, &|t| make(t, 1, "zwei"));
    change(&mut t, &|t| t.rename(MIB, "صور").unwrap());
    change(&mut t, &|t| t.grow(MIB, 10 * MIB).unwrap());
    change(&mut t, &|t| t.delete(11 * MIB).unwrap());
    // a new table on a disk that has one
    let old = t.parts();
    let empty = Gpt::new(512, SECTORS, [8; 16]);
    tried += cut_everywhere(&disk, &empty.steps(true), Some(&old), &[]);
    assert!(tried > 2000, "{tried}");
}

/// Counter-check: written in place, without the order of the copies, a cut loses the partitions.
#[test]
fn without_the_order_a_cut_loses_the_table() {
    let mut disk = Memory::new();
    let mut t = Gpt::new(512, SECTORS, [7; 16]);
    t.create((MIB, MIB), LINUX_FILES, [1; 16], "eins").unwrap();
    apply(&mut disk, &t.steps(true)).unwrap();
    let old = t.parts();
    let more = t.create((9 * MIB, MIB), LINUX_FILES, [2; 16], "zwei");
    more.unwrap();
    let mut both: Vec<Step> = t.steps(false);
    both.retain(|s| *s != Step::Flush);
    let mut torn = disk.clone();
    // only the entries of both copies arrived, not the headers
    for step in [&both[0], &both[2]] {
        if let Step::Write(at, data) = step {
            torn.write(*at, data).unwrap();
        }
    }
    assert_ne!(parts(&torn).as_deref(), Some(old.as_slice()));
    assert_ne!(parts(&torn).as_deref(), Some(t.parts().as_slice()));
}
