//! NVMe (NVM Express Base Specification 2.0, NVM Command Set 1.0): registers, commands, pages and
//! completions as plain arithmetic. `main.rs` does the I/O.
//!
//! The driver keeps one command under way at a time: the bridge hands it one request, and a
//! request larger than the controller's limit goes in pieces.

use crate::{Job, Op, PAGE, SECTOR};
use ultar_hal_pci::BLK_MAX;

/// Controller capabilities (64 bits, read as two halves).
pub const REG_CAP: usize = 0x00;
/// Controller configuration.
pub const REG_CC: usize = 0x14;
/// Controller status.
pub const REG_CSTS: usize = 0x1c;
/// Sizes of the admin queues.
pub const REG_AQA: usize = 0x24;
/// Address of the admin submission queue (64 bits).
pub const REG_ASQ: usize = 0x28;
/// Address of the admin completion queue (64 bits).
pub const REG_ACQ: usize = 0x30;
/// First doorbell.
pub const REG_DOORBELLS: usize = 0x1000;
/// Bytes of BAR 0 the driver maps: the registers and the doorbells of the two queue pairs.
pub const REG_SPAN: usize = 0x2000;

/// `CC`: enabled, NVM command set, pages of 4 KiB, submission entries of 64 and completion
/// entries of 16 bytes.
pub const CC_ENABLE: u32 = 1 | 6 << 16 | 4 << 20;
/// `CC.SHN`: normal shutdown.
pub const CC_SHUTDOWN: u32 = 1 << 14;
/// `CSTS.RDY`.
pub const CSTS_READY: u32 = 1;
/// `CSTS.CFS`: the controller reports a fatal error.
pub const CSTS_FATAL: u32 = 2;
/// `CSTS.SHST` = shutdown complete.
pub const CSTS_SHUT: u32 = 2 << 2;

/// Entries of each queue (a submission queue of 64-byte entries fills one page).
pub const QUEUE: u16 = 64;
/// Bytes of a submission entry.
pub const SQE: usize = 64;
/// Bytes of a completion entry.
pub const CQE: usize = 16;

/// Pages of the driver's DMA memory, in this order: admin submission, admin completion, I/O
/// submission, I/O completion, the page list, the identify page, then the data.
pub const PAGES: usize = DATA / PAGE + BLK_MAX / PAGE;
/// Offsets in that memory.
pub const ADMIN_SQ: usize = 0;
#[allow(missing_docs)]
pub const ADMIN_CQ: usize = PAGE;
#[allow(missing_docs)]
pub const IO_SQ: usize = 2 * PAGE;
#[allow(missing_docs)]
pub const IO_CQ: usize = 3 * PAGE;
#[allow(missing_docs)]
pub const LIST: usize = 4 * PAGE;
#[allow(missing_docs)]
pub const IDENT: usize = 5 * PAGE;
#[allow(missing_docs)]
pub const DATA: usize = 6 * PAGE;

const ADMIN_CREATE_SQ: u32 = 0x01;
const ADMIN_CREATE_CQ: u32 = 0x05;
const ADMIN_IDENTIFY: u32 = 0x06;
const NVM_FLUSH: u32 = 0x00;
const NVM_WRITE: u32 = 0x01;
const NVM_READ: u32 = 0x02;

/// A command: sixteen little-endian words.
pub type Command = [u32; 16];

/// What the capabilities say that the driver needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    /// Bytes between two doorbells.
    pub stride: usize,
    /// Milliseconds the controller may take to change its ready bit.
    pub timeout_ms: u64,
    /// Bytes of its smallest memory page (the unit of the transfer limit).
    pub min_page: usize,
    /// Entries its queues may have.
    pub max_queue: u32,
}

/// Decodes `CAP`. `None`: the controller cannot work with pages of 4 KiB or with the NVM
/// command set, or its doorbells lie outside what the driver maps.
pub fn caps(cap: u64) -> Option<Caps> {
    let stride = 4usize << (cap >> 32 & 0xf);
    let mpsmin = (cap >> 48 & 0xf) as u32;
    let nvm = cap >> 37 & 1 == 1;
    // the last doorbell used: completion head of queue 1
    if mpsmin != 0 || !nvm || REG_DOORBELLS + 3 * stride + 4 > REG_SPAN {
        return None;
    }
    Some(Caps {
        stride,
        timeout_ms: (cap >> 24 & 0xff) * 500 + 1000,
        min_page: PAGE << mpsmin,
        max_queue: (cap & 0xffff) as u32 + 1,
    })
}

/// Offset of a doorbell: the submission tail (`completion` false) or the completion head of
/// queue `qid`.
pub fn doorbell(c: &Caps, qid: u16, completion: bool) -> usize {
    REG_DOORBELLS + (2 * qid as usize + completion as usize) * c.stride
}

/// Most bytes one command may move: the controller's `MDTS` (0: no limit), at most what the
/// bridge moves, in whole pages.
pub fn max_transfer(c: &Caps, mdts: u8) -> usize {
    match mdts {
        0 => BLK_MAX,
        m if m >= 20 => BLK_MAX,
        m => (c.min_page << m).min(BLK_MAX),
    }
}

fn with_address(mut c: Command, addr: u64) -> Command {
    c[6] = addr as u32;
    c[7] = (addr >> 32) as u32;
    c
}

/// Identify: the controller (`namespace` 0) or a namespace, into the page at `addr`.
pub fn identify(cid: u16, namespace: u32, addr: u64) -> Command {
    let mut c = [0u32; 16];
    c[0] = ADMIN_IDENTIFY | (cid as u32) << 16;
    c[1] = namespace;
    c[10] = (namespace == 0) as u32;
    with_address(c, addr)
}

/// Creates I/O completion queue 1 at `addr`: contiguous, with interrupt vector 0.
pub fn create_cq(cid: u16, addr: u64) -> Command {
    let mut c = [0u32; 16];
    c[0] = ADMIN_CREATE_CQ | (cid as u32) << 16;
    c[10] = (QUEUE as u32 - 1) << 16 | 1;
    c[11] = 0b11;
    with_address(c, addr)
}

/// Creates I/O submission queue 1 at `addr`: contiguous, completions go to queue 1.
pub fn create_sq(cid: u16, addr: u64) -> Command {
    let mut c = [0u32; 16];
    c[0] = ADMIN_CREATE_SQ | (cid as u32) << 16;
    c[10] = (QUEUE as u32 - 1) << 16 | 1;
    c[11] = 1 << 16 | 1;
    with_address(c, addr)
}

/// What the controller's identify page says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controller {
    #[allow(missing_docs)]
    pub model: String,
    /// `MDTS`.
    pub mdts: u8,
    /// Namespaces it can have.
    pub namespaces: u32,
}

fn le32(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4)
        .and_then(|s| s.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

/// Decodes Identify Controller (the device's words: text is cut to printable ASCII).
pub fn controller(page: &[u8]) -> Option<Controller> {
    let model: String = page
        .get(24..64)?
        .iter()
        .map(|&b| {
            if (0x20..0x7f).contains(&b) {
                b as char
            } else {
                ' '
            }
        })
        .collect();
    Some(Controller {
        model: model.trim().to_string(),
        mdts: *page.get(77)?,
        namespaces: le32(page, 516),
    })
}

/// Decodes Identify Namespace: the size of the namespace in sectors of 512 bytes. `None`: it
/// does not exist, or its blocks are not 512 bytes (the bridge speaks 512; a disk of 4-KiB
/// blocks stays without this driver).
pub fn namespace(page: &[u8]) -> Option<u64> {
    let size = u64::from_le_bytes(page.get(..8)?.try_into().ok()?);
    let format = (*page.get(26)? & 0xf) as usize;
    let lbads = le32(page, 128 + format * 4) >> 16 & 0xff;
    (size != 0 && 1usize.checked_shl(lbads) == Some(SECTOR)).then_some(size)
}

/// One piece of a request: `len` bytes from byte `skip` of its data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    #[allow(missing_docs)]
    pub skip: usize,
    #[allow(missing_docs)]
    pub len: usize,
}

/// The pieces `job` goes in when one command moves at most `max` bytes (a flush is one piece
/// without data).
pub fn pieces(job: &Job, max: usize) -> impl Iterator<Item = Piece> {
    let (len, max) = (job.len, max.max(PAGE));
    let n = if job.op == Op::Flush {
        1
    } else {
        len.div_ceil(max)
    };
    (0..n).map(move |i| Piece {
        skip: i * max,
        len: (len - (i * max).min(len)).min(max),
    })
}

/// The command for `piece` of `job` on namespace 1. Its data lies at the start of the data
/// pages, device address `data`; `list` is the device address of the page list, whose entries
/// [`page_list`] gives.
pub fn io(job: &Job, piece: Piece, cid: u16, data: u64, list: u64) -> Command {
    let op = match job.op {
        Op::Read => NVM_READ,
        Op::Write => NVM_WRITE,
        Op::Flush => NVM_FLUSH,
    };
    let mut c = [0u32; 16];
    c[0] = op | (cid as u32) << 16;
    c[1] = 1;
    if job.op == Op::Flush {
        return c;
    }
    let second = match piece.len.div_ceil(PAGE) {
        0 | 1 => 0,
        2 => data + PAGE as u64,
        _ => list,
    };
    c[8] = second as u32;
    c[9] = (second >> 32) as u32;
    let lba = job.lba + (piece.skip / SECTOR) as u64;
    c[10] = lba as u32;
    c[11] = (lba >> 32) as u32;
    c[12] = (piece.len / SECTOR) as u32 - 1;
    with_address(c, data)
}

/// The entries of the page list for a piece of `len` bytes at device address `data`: every page
/// after the first, when there are more than two.
pub fn page_list(len: usize, data: u64) -> impl Iterator<Item = u64> {
    let pages = len.div_ceil(PAGE);
    (1..if pages > 2 { pages } else { 0 }).map(move |p| data + (p * PAGE) as u64)
}

/// What a completion entry is to the command the driver waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Its answer; `ok`: status zero.
    Mine {
        #[allow(missing_docs)]
        ok: bool,
    },
    /// Impossible: another queue, another command, a head outside the queue. The device is not
    /// to be trusted.
    Wrong,
}

/// Whether the entry at the head of a completion queue is new: its phase bit equals `phase`.
pub fn fresh(entry: &[u32; 4], phase: bool) -> bool {
    (entry[3] >> 16 & 1 == 1) == phase
}

/// Takes the entry at the head of a completion queue if it is new; `word` reads its word 0..4 from
/// the live ring. The word with the phase bit comes first: the controller writes it last (NVMe base
/// 2.0 §4.2.4), so what is read after a new phase belongs to it. Read in ascending order, an
/// entry that arrives between two reads mixes the queue and head of the entry before it with the
/// new phase - the driver then took a good answer for an impossible one and ended.
pub fn take(mut word: impl FnMut(usize) -> u32, phase: bool) -> Option<[u32; 4]> {
    let last = word(3);
    fresh(&[0, 0, 0, last], phase).then(|| [word(0), word(1), word(2), last])
}

/// Judges a new completion entry against the one command under way: `cid` in submission queue
/// `qid`.
pub fn verdict(entry: &[u32; 4], cid: u16, qid: u16) -> Verdict {
    let (head, queue) = (entry[2] & 0xffff, entry[2] >> 16);
    if queue != qid as u32 || entry[3] & 0xffff != cid as u32 || head >= QUEUE as u32 {
        return Verdict::Wrong;
    }
    Verdict::Mine {
        ok: entry[3] >> 17 == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAP_QEMU: u64 = 0x0040_0020_0f00_07ff; // CSS: NVM, timeout 15 × 500 ms, 2048 entries

    #[test]
    fn capabilities_are_decoded_and_refused() {
        let c = caps(CAP_QEMU).unwrap();
        assert_eq!(
            (c.stride, c.timeout_ms, c.min_page, c.max_queue),
            (4, 8500, 4096, 2048)
        );
        assert_eq!(doorbell(&c, 0, false), 0x1000);
        assert_eq!(doorbell(&c, 1, true), 0x100c);
        // pages of at least 8 KiB, no NVM command set, doorbells past the mapping
        assert_eq!(caps(CAP_QEMU | 1 << 48), None);
        assert_eq!(caps(CAP_QEMU & !(1 << 37)), None);
        assert_eq!(caps(CAP_QEMU | 0xf << 32), None);
        assert!(caps(CAP_QEMU | 0x8 << 32).is_some());
    }

    #[test]
    fn transfer_limit_follows_the_controller() {
        let c = caps(CAP_QEMU).unwrap();
        assert_eq!(max_transfer(&c, 0), BLK_MAX);
        assert_eq!(max_transfer(&c, 1), 8192);
        assert_eq!(max_transfer(&c, 5), BLK_MAX);
        assert_eq!(max_transfer(&c, 255), BLK_MAX);
    }

    #[test]
    fn identify_pages_are_decoded() {
        let mut page = vec![0u8; 4096];
        page[24..33].copy_from_slice(b"QEMU\x01NVMe");
        page[77] = 7;
        page[516] = 3;
        let c = controller(&page).unwrap();
        assert_eq!(
            (c.model.as_str(), c.mdts, c.namespaces),
            ("QEMU NVMe", 7, 3)
        );
        assert_eq!(controller(&page[..70]), None);

        let mut ns = vec![0u8; 4096];
        assert_eq!(namespace(&ns), None);
        ns[..8].copy_from_slice(&131072u64.to_le_bytes());
        ns[26] = 1;
        ns[128 + 4 + 2] = 9;
        assert_eq!(namespace(&ns), Some(131072));
        ns[128 + 4 + 2] = 12;
        assert_eq!(namespace(&ns), None);
        ns[128 + 4 + 2] = 200;
        assert_eq!(namespace(&ns), None);
    }

    fn job(op: Op, lba: u64, len: usize) -> Job {
        Job { op, lba, len }
    }

    #[test]
    fn a_request_goes_in_pieces_that_cover_it() {
        let j = job(Op::Read, 0, BLK_MAX);
        assert_eq!(
            pieces(&j, BLK_MAX).collect::<Vec<_>>(),
            [Piece {
                skip: 0,
                len: BLK_MAX
            }]
        );
        let p: Vec<_> = pieces(&job(Op::Write, 0, 20480), 8192).collect();
        assert_eq!(
            p.iter().map(|p| (p.skip, p.len)).collect::<Vec<_>>(),
            [(0, 8192), (8192, 8192), (16384, 4096)]
        );
        assert_eq!(pieces(&job(Op::Flush, 0, 0), 8192).count(), 1);
        // a limit below a page cannot be: a page at least
        assert_eq!(pieces(&job(Op::Read, 0, 4096), 0).count(), 1);
    }

    #[test]
    fn commands_name_blocks_and_pages() {
        let j = job(Op::Write, 0x1_0000_0010, 20480);
        let c = io(
            &j,
            Piece {
                skip: 8192,
                len: 8192,
            },
            7,
            0x6000,
            0x4000,
        );
        assert_eq!(c[0], 0x01 | 7 << 16);
        assert_eq!((c[1], c[6], c[7], c[8], c[9]), (1, 0x6000, 0, 0x7000, 0));
        assert_eq!((c[10], c[11], c[12]), (0x20, 1, 15));
        assert_eq!(page_list(8192, 0x6000).count(), 0);
        let c = io(&j, Piece { skip: 0, len: 512 }, 1, 0x6000, 0x4000);
        assert_eq!((c[8], c[12]), (0, 0));
        let c = io(
            &job(Op::Read, 0, BLK_MAX),
            Piece {
                skip: 0,
                len: BLK_MAX,
            },
            1,
            0x6000,
            0x4000,
        );
        assert_eq!((c[0] & 0xff, c[8], c[12]), (2, 0x4000, 255));
        let l: Vec<_> = page_list(BLK_MAX, 0x6000).collect();
        assert_eq!((l.len(), l[0], l[30]), (31, 0x7000, 0x6000 + 31 * 4096));
        assert!(l.len() * 8 <= PAGE && DATA + BLK_MAX == PAGES * PAGE);
        let f = io(
            &job(Op::Flush, 0, 0),
            Piece { skip: 0, len: 0 },
            2,
            0x6000,
            0x4000,
        );
        assert_eq!((f[0], f[1], f[6], f[12]), (2 << 16, 1, 0, 0));
    }

    #[test]
    fn only_the_awaited_completion_counts() {
        let e = |sq: u32, head: u32, cid: u32, status: u32, phase: u32| {
            [0, 0, sq << 16 | head, status << 17 | phase << 16 | cid]
        };
        assert!(fresh(&e(1, 1, 5, 0, 1), true) && !fresh(&e(1, 1, 5, 0, 0), true));
        assert!(fresh(&e(1, 1, 5, 0, 0), false));
        assert_eq!(verdict(&e(1, 1, 5, 0, 1), 5, 1), Verdict::Mine { ok: true });
        assert_eq!(
            verdict(&e(1, 1, 5, 0x281, 1), 5, 1),
            Verdict::Mine { ok: false }
        );
        assert_eq!(verdict(&e(1, 1, 4, 0, 1), 5, 1), Verdict::Wrong);
        assert_eq!(verdict(&e(0, 1, 5, 0, 1), 5, 1), Verdict::Wrong);
        assert_eq!(verdict(&e(1, 64, 5, 0, 1), 5, 1), Verdict::Wrong);
    }

    #[test]
    fn an_entry_that_arrives_while_it_is_read_is_never_mixed() {
        use std::cell::Cell;
        // the slot holds the completion of the round before (or zeros in the first round), the new
        // one arrives after `at` word reads
        let new = [0, 0, 1 << 16 | 9, 1 << 16 | 70];
        for old in [[0; 4], [0, 0, 1 << 16 | 8, 6]] {
            for at in 0..6 {
                let reads = Cell::new(0);
                let look = || {
                    take(
                        |i| {
                            reads.set(reads.get() + 1);
                            if reads.get() > at {
                                new[i]
                            } else {
                                old[i]
                            }
                        },
                        true,
                    )
                };
                // seen now or at the next look, and then whole
                let seen = look().or_else(look);
                let seen = seen.or_else(look).or_else(look).or_else(look).or_else(look);
                assert_eq!(seen, Some(new), "arrived after {at} reads");
                assert_eq!(
                    verdict(&seen.unwrap(), 70, 1),
                    Verdict::Mine { ok: true },
                    "arrived after {at} reads"
                );
            }
        }
        assert_eq!(take(|_| 0, true), None);
        // counter-check: read in ascending order, the entry arriving before the last word is the
        // answer of a device that is not to be trusted
        let mixed = [0, 0, 0, new[3]];
        assert!(fresh(&mixed, true));
        assert_eq!(verdict(&mixed, 70, 1), Verdict::Wrong);
    }

    #[test]
    fn admin_commands() {
        let c = identify(1, 0, 0x1_0000_5000);
        assert_eq!(
            (c[0], c[1], c[6], c[7], c[10]),
            (0x06 | 1 << 16, 0, 0x5000, 1, 1)
        );
        assert_eq!(identify(2, 1, 0)[10], 0);
        let c = create_cq(3, 0x3000);
        assert_eq!(
            (c[0] & 0xff, c[6], c[10], c[11]),
            (5, 0x3000, 63 << 16 | 1, 3)
        );
        let c = create_sq(4, 0x2000);
        assert_eq!(
            (c[0] & 0xff, c[6], c[10], c[11]),
            (1, 0x2000, 63 << 16 | 1, 1 << 16 | 1)
        );
    }
}
