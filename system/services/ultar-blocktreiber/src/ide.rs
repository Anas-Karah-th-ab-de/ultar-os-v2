//! The rules of an ATA drive behind an IDE controller (PCI class 01/01), option `--ide`: ATA/ATAPI-6
//! and ACS (IDENTIFY DEVICE, READ/WRITE SECTORS (EXT), FLUSH CACHE (EXT)) and the PCI IDE Controller
//! Specification 1.0 (compatibility and native channels). Plain arithmetic and decoding;
//! `ide_disk.rs` does the I/O through the kernel's port calls.
//!
//! PIO without interrupts (nIEN) and without bus-master DMA: the controller is given no memory.

use crate::{Job, Op, SECTOR};

/// Status register bits.
pub const ERR: u8 = 1 << 0;
#[allow(missing_docs)]
pub const DRQ: u8 = 1 << 3;
/// Device fault.
pub const DF: u8 = 1 << 5;
#[allow(missing_docs)]
pub const BSY: u8 = 1 << 7;

/// Commands.
pub const IDENTIFY: u8 = 0xec;
#[allow(missing_docs)]
pub const READ: u8 = 0x20;
#[allow(missing_docs)]
pub const READ_EXT: u8 = 0x24;
#[allow(missing_docs)]
pub const WRITE: u8 = 0x30;
#[allow(missing_docs)]
pub const WRITE_EXT: u8 = 0x34;
#[allow(missing_docs)]
pub const FLUSH: u8 = 0xe7;
#[allow(missing_docs)]
pub const FLUSH_EXT: u8 = 0xea;

/// Device control: interrupts off (nIEN).
pub const NIEN: u8 = 1 << 1;
/// Sectors of one command (LBA28: count 0 means 256); the bridge's largest request is one.
pub const CHUNK: usize = 256;

/// One channel: the eight command ports and the control port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    #[allow(missing_docs)]
    pub cmd: u16,
    #[allow(missing_docs)]
    pub ctrl: u16,
}

/// The channels of a controller with interface byte `prog_if` and I/O BARs `io` (port base, or
/// `None`): a channel in native mode lies at BARs 0/1 (2/3), its control port two above the
/// second BAR; a channel in compatibility mode at the PC's fixed ports.
pub fn channels(prog_if: u8, io: [Option<u16>; 4]) -> Vec<Channel> {
    let mut all = Vec::new();
    for (ch, (cmd, ctrl)) in [(0x1f0u16, 0x3f6u16), (0x170, 0x376)]
        .into_iter()
        .enumerate()
    {
        if prog_if & (1 << (ch * 2)) == 0 {
            all.push(Channel { cmd, ctrl });
        } else if let (Some(c), Some(s)) = (io[ch * 2], io[ch * 2 + 1]) {
            if let Some(ctrl) = s.checked_add(2) {
                all.push(Channel { cmd: c, ctrl });
            }
        }
    }
    all
}

/// What IDENTIFY DEVICE says about a drive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    /// Sectors of 512 bytes.
    pub sectors: u64,
    /// Commands with 48-bit addresses.
    pub lba48: bool,
    #[allow(missing_docs)]
    pub model: String,
}

/// Decodes the 256 words of IDENTIFY DEVICE. `None`: an ATAPI device, a drive without LBA, or
/// logical sectors other than 512 bytes.
pub fn identity(id: &[u16; 256]) -> Option<Drive> {
    // word 0 bit 15: not an ATA device; word 49 bit 9: LBA supported
    if id[0] & 0x8000 != 0 || id[49] & 1 << 9 == 0 {
        return None;
    }
    // word 106: valid (bit 14 set, 15 clear) and logical sectors longer than 256 words (bit 12)
    if id[106] & 0xc000 == 0x4000 && id[106] & 1 << 12 != 0 {
        return None;
    }
    let lba48 = id[83] & 1 << 10 != 0;
    let wide =
        id[100] as u64 | (id[101] as u64) << 16 | (id[102] as u64) << 32 | (id[103] as u64) << 48;
    let narrow = id[60] as u64 | (id[61] as u64) << 16;
    let sectors = if lba48 && wide != 0 { wide } else { narrow };
    (sectors != 0).then(|| Drive {
        sectors,
        lba48: lba48 && wide != 0,
        model: text(&id[27..47]),
    })
}

/// Text of IDENTIFY words: the higher byte of each word first, printable ASCII only.
pub fn text(words: &[u16]) -> String {
    let s: String = words
        .iter()
        .flat_map(|w| [(w >> 8) as u8, *w as u8])
        .map(|b| {
            if b.is_ascii_graphic() || b == b' ' {
                b as char
            } else {
                '?'
            }
        })
        .collect();
    s.trim().to_string()
}

/// The task file of one command: the drive/head byte and the bytes for ports 2..=5 in the order
/// they are written (with LBA48 each register twice: the high byte first).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// Drive/head register (port 6).
    pub head: u8,
    /// (port offset, value), in order.
    pub regs: Vec<(u16, u8)>,
    #[allow(missing_docs)]
    pub command: u8,
}

/// The task file for `command` over `count` sectors from `lba` on the master or the `slave`.
/// `None`: an address or count the drive cannot be given.
pub fn task(command: u8, lba: u64, count: usize, lba48: bool, slave: bool) -> Option<Task> {
    let dev = if slave { 0x10 } else { 0 };
    let b = |v: u64| v as u8;
    if lba48 {
        if count > 0x1_0000 || lba.checked_add(count as u64)? > 1 << 48 {
            return None;
        }
        let n = count as u64;
        let regs = vec![
            (2, b(n >> 8)),
            (3, b(lba >> 24)),
            (4, b(lba >> 32)),
            (5, b(lba >> 40)),
            (2, b(n)),
            (3, b(lba)),
            (4, b(lba >> 8)),
            (5, b(lba >> 16)),
        ];
        Some(Task {
            head: 0x40 | dev,
            regs,
            command,
        })
    } else {
        if count > 256 || lba.checked_add(count as u64)? > 1 << 28 {
            return None;
        }
        let regs = vec![
            (2, b(count as u64)),
            (3, b(lba)),
            (4, b(lba >> 8)),
            (5, b(lba >> 16)),
        ];
        Some(Task {
            head: 0xe0 | dev | b(lba >> 24 & 0xf),
            regs,
            command,
        })
    }
}

/// The command for a request of the bridge, with its task file; a flush has count 0.
pub fn job_task(job: &Job, lba48: bool, slave: bool) -> Option<Task> {
    let pick = |short, long| if lba48 { long } else { short };
    match job.op {
        Op::Flush => task(pick(FLUSH, FLUSH_EXT), 0, 0, lba48, slave),
        _ if job.len == 0 || !job.len.is_multiple_of(SECTOR) || job.len / SECTOR > CHUNK => None,
        Op::Read => task(
            pick(READ, READ_EXT),
            job.lba,
            job.len / SECTOR,
            lba48,
            slave,
        ),
        Op::Write => task(
            pick(WRITE, WRITE_EXT),
            job.lba,
            job.len / SECTOR,
            lba48,
            slave,
        ),
    }
}

/// What a status byte says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Busy: look again.
    Busy,
    /// Not busy, data requested.
    Data,
    /// Not busy, no data requested, no error.
    Idle,
    /// Error or device fault.
    Failed,
    /// No drive answers (a floating bus reads all ones).
    Gone,
}

#[allow(missing_docs)]
pub fn state(s: u8) -> State {
    match s {
        0xff => State::Gone,
        s if s & BSY != 0 => State::Busy,
        s if s & (ERR | DF) != 0 => State::Failed,
        s if s & DRQ != 0 => State::Data,
        _ => State::Idle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> [u16; 256] {
        let mut id = [0u16; 256];
        id[49] = 1 << 9;
        id[60] = 0x0000;
        id[61] = 0x0002; // 128 Ki sectors
        for (i, w) in id[27..47].iter_mut().enumerate() {
            *w = if i == 0 {
                u16::from_be_bytes(*b"QE")
            } else {
                u16::from_be_bytes(*b"  ")
            };
        }
        id
    }

    #[test]
    fn channels_follow_the_interface_byte() {
        let compat = channels(0x80, [None; 4]);
        assert_eq!(
            compat,
            vec![
                Channel {
                    cmd: 0x1f0,
                    ctrl: 0x3f6
                },
                Channel {
                    cmd: 0x170,
                    ctrl: 0x376
                }
            ]
        );
        let io = [Some(0xc000), Some(0xc010), Some(0xc020), Some(0xc030)];
        let native = channels(0x8f, io);
        assert_eq!(
            native,
            vec![
                Channel {
                    cmd: 0xc000,
                    ctrl: 0xc012
                },
                Channel {
                    cmd: 0xc020,
                    ctrl: 0xc032
                }
            ]
        );
        // the first native without its BARs is left out, the second stays compatible
        assert_eq!(
            channels(0x01, [None; 4]),
            vec![Channel {
                cmd: 0x170,
                ctrl: 0x376
            }]
        );
        assert_eq!(channels(0x05, [Some(1), Some(0xfffe), None, None]), vec![]);
    }

    #[test]
    fn identify_gives_size_addressing_and_model() {
        let d = identity(&id()).unwrap();
        assert_eq!(
            (d.sectors, d.lba48, d.model.as_str()),
            (0x2_0000, false, "QE")
        );
        let mut wide = id();
        wide[83] = 1 << 10;
        wide[100] = 0;
        wide[101] = 0x10; // 1 Mi sectors
        let d = identity(&wide).unwrap();
        assert_eq!((d.sectors, d.lba48), (0x10_0000, true));
        // LBA48 named but no 48-bit size: the 28-bit size and LBA28
        wide[101] = 0;
        assert_eq!(
            identity(&wide).map(|d| (d.sectors, d.lba48)),
            Some((0x2_0000, false))
        );
    }

    #[test]
    fn identify_refuses_what_the_bridge_cannot_drive() {
        let mut atapi = id();
        atapi[0] = 0x8580;
        assert_eq!(identity(&atapi), None);
        let mut chs = id();
        chs[49] = 0;
        assert_eq!(identity(&chs), None);
        let mut big = id();
        big[106] = 0x4000 | 1 << 12;
        assert_eq!(identity(&big), None);
        let mut empty = id();
        empty[60] = 0;
        empty[61] = 0;
        assert_eq!(identity(&empty), None);
        assert_eq!(text(&[0x4142, 0x0a00]), "AB??");
    }

    #[test]
    fn the_task_file_holds_address_count_and_drive() {
        let t = task(READ, 0x0abc_def1, 256, false, true).unwrap();
        assert_eq!(t.head, 0xe0 | 0x10 | 0x0a);
        assert_eq!(t.regs, vec![(2, 0), (3, 0xf1), (4, 0xde), (5, 0xbc)]);
        let t = task(WRITE_EXT, 0x1234_5678_9abc, 256, true, false).unwrap();
        assert_eq!(t.head, 0x40);
        assert_eq!(
            t.regs,
            vec![
                (2, 1),
                (3, 0x56),
                (4, 0x34),
                (5, 0x12),
                (2, 0),
                (3, 0xbc),
                (4, 0x9a),
                (5, 0x78)
            ]
        );
        // beyond 28 bits, more than 256 sectors in LBA28, beyond 48 bits, wrapping
        assert_eq!(task(READ, (1 << 28) - 1, 2, false, false), None);
        assert_eq!(task(READ, 0, 257, false, false), None);
        assert_eq!(task(READ_EXT, (1 << 48) - 1, 2, true, false), None);
        assert_eq!(task(READ_EXT, u64::MAX, 2, true, false), None);
    }

    #[test]
    fn a_request_becomes_one_command() {
        let job = |op, lba, len| Job { op, lba, len };
        assert_eq!(
            job_task(&job(Op::Read, 5, 1024), false, false)
                .unwrap()
                .command,
            READ
        );
        assert_eq!(
            job_task(&job(Op::Write, 5, 512), true, false)
                .unwrap()
                .command,
            WRITE_EXT
        );
        let f = job_task(&job(Op::Flush, 0, 0), true, false).unwrap();
        assert_eq!((f.command, f.regs[4]), (FLUSH_EXT, (2, 0)));
        assert_eq!(
            job_task(&job(Op::Flush, 0, 0), false, true)
                .unwrap()
                .command,
            FLUSH
        );
        assert_eq!(job_task(&job(Op::Read, 0, 700), false, false), None);
        assert_eq!(job_task(&job(Op::Read, 0, 257 * 512), true, false), None);
        assert_eq!(job_task(&job(Op::Write, 0, 0), true, false), None);
    }

    #[test]
    fn the_status_byte_is_read_busy_first() {
        assert_eq!(state(0xff), State::Gone);
        assert_eq!(state(BSY | ERR), State::Busy);
        assert_eq!(state(DRQ | ERR), State::Failed);
        assert_eq!(state(DF), State::Failed);
        assert_eq!(state(0x58), State::Data);
        assert_eq!(state(0x50), State::Idle);
    }
}
