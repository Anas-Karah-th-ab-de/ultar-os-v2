//! The rules of an SD card behind an SD host controller (PCI class 08/05), option `--sdhci`:
//! SD Host Controller Simplified Specification 3.0 and SD Physical Layer Simplified
//! Specification. Plain arithmetic and decoding; `sdhci_disk.rs` does the I/O.
//!
//! The data crosses the controller's buffer register word by word (PIO): the controller is given
//! no memory of the driver at all, so there is nothing a wrong controller could write to.

use crate::{Job, Op, SECTOR};

/// Registers, offsets in BAR 0.
pub const BLOCK_SIZE: usize = 0x04;
#[allow(missing_docs)]
pub const BLOCK_COUNT: usize = 0x06;
#[allow(missing_docs)]
pub const ARGUMENT: usize = 0x08;
#[allow(missing_docs)]
pub const TRANSFER_MODE: usize = 0x0c;
#[allow(missing_docs)]
pub const COMMAND: usize = 0x0e;
/// Four words; a 136-bit answer lies there without its CRC byte.
pub const RESPONSE: usize = 0x10;
#[allow(missing_docs)]
pub const BUFFER: usize = 0x20;
#[allow(missing_docs)]
pub const PRESENT: usize = 0x24;
#[allow(missing_docs)]
pub const POWER: usize = 0x29;
#[allow(missing_docs)]
pub const CLOCK: usize = 0x2c;
#[allow(missing_docs)]
pub const TIMEOUT: usize = 0x2e;
#[allow(missing_docs)]
pub const RESET: usize = 0x2f;
/// Normal interrupt status, 16 bits; the error status follows at [`ERROR_STATUS`].
pub const STATUS: usize = 0x30;
#[allow(missing_docs)]
pub const ERROR_STATUS: usize = 0x32;
/// Which events are recorded in the status registers.
pub const STATUS_ENABLE: usize = 0x34;
#[allow(missing_docs)]
pub const ERROR_ENABLE: usize = 0x36;
/// Which recorded events raise the interrupt.
pub const SIGNAL_ENABLE: usize = 0x38;
#[allow(missing_docs)]
pub const ERROR_SIGNAL: usize = 0x3a;
#[allow(missing_docs)]
pub const CAPABILITIES: usize = 0x40;
#[allow(missing_docs)]
pub const VERSION: usize = 0xfe;
/// Bytes of the register window the driver maps.
pub const REG_SPAN: usize = 0x100;

/// Present state.
pub const CMD_INHIBIT: u32 = 1 << 0;
#[allow(missing_docs)]
pub const DAT_INHIBIT: u32 = 1 << 1;
#[allow(missing_docs)]
pub const CARD_INSERTED: u32 = 1 << 16;
/// The write-protect switch: set = writing allowed.
pub const WRITE_ENABLED: u32 = 1 << 19;
/// Data line 0: low while the card programs.
pub const DAT0: u32 = 1 << 20;

/// Normal interrupt status.
pub const CMD_DONE: u16 = 1 << 0;
#[allow(missing_docs)]
pub const TRANSFER_DONE: u16 = 1 << 1;
#[allow(missing_docs)]
pub const BUFFER_WRITE: u16 = 1 << 4;
#[allow(missing_docs)]
pub const BUFFER_READ: u16 = 1 << 5;
#[allow(missing_docs)]
pub const ERROR: u16 = 1 << 15;
/// What the driver lets the controller raise its interrupt for.
pub const SIGNALS: u16 = CMD_DONE | TRANSFER_DONE | BUFFER_WRITE | BUFFER_READ;

/// Reset register: everything, the command line, the data line.
pub const RESET_ALL: u8 = 1 << 0;
#[allow(missing_docs)]
pub const RESET_LINES: u8 = 1 << 1 | 1 << 2;

/// Blocks of one read or write command; the bridge's largest request is two of them.
pub const CHUNK: usize = 128;

/// The answer a command expects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    #[allow(missing_docs)]
    None,
    /// 136 bits (CID, CSD).
    Long,
    /// 48 bits with the command's index and a CRC (R1, R6, R7).
    Short,
    /// 48 bits without index and CRC (R3: the operating conditions).
    Bare,
    /// R1 with busy on data line 0.
    Busy,
}

/// The command register's value for command `index`.
pub fn command(index: u8, answer: Answer, data: bool) -> u16 {
    let kind = match answer {
        Answer::None => 0,
        Answer::Long => 1 | 1 << 3,
        Answer::Short => 2 | 1 << 3 | 1 << 4,
        Answer::Bare => 2,
        Answer::Busy => 3 | 1 << 3 | 1 << 4,
    };
    (index as u16 & 0x3f) << 8 | (data as u16) << 5 | kind
}

/// The clock register's value (internal clock on, card clock still off) for at most `want_khz`:
/// from version 3.00 (`version` 2) on a 10-bit divisor, clock = base / (2 * n); before that a
/// power of two in 8 bits. A controller that names no base clock is taken at 50 MHz.
pub fn clock(version: u8, base_mhz: u32, want_khz: u32) -> u16 {
    let base = if base_mhz == 0 {
        50_000
    } else {
        base_mhz * 1000
    };
    let mut n = 0u32;
    if base > want_khz {
        n = 1;
        if version >= 2 {
            while base / (2 * n) > want_khz && n < 0x3ff {
                n += 1;
            }
        } else {
            while base / (2 * n) > want_khz && n < 0x80 {
                n *= 2;
            }
        }
    }
    ((n & 0xff) << 8 | (n & 0x300) >> 2) as u16 | 1
}

/// The card answered the operating conditions and is powered up.
pub fn powered(ocr: u32) -> bool {
    ocr >> 31 == 1
}

/// The card is addressed in blocks (SDHC, SDXC), not in bytes.
pub fn in_blocks(ocr: u32) -> bool {
    ocr >> 30 & 1 == 1
}

/// Sectors of 512 bytes from the CSD as the controller stores it (`r[0]` bit 0 = CSD bit 8).
/// `None`: a CSD version the driver does not know, or a size that makes no sense.
pub fn sectors(r: [u32; 4]) -> Option<u64> {
    let n = match r[3] >> 22 & 3 {
        // version 2: C_SIZE in CSD[69:48], units of 512 KiB
        1 => ((r[1] >> 8 & 0x3f_ffff) as u64 + 1) * 1024,
        // version 1: C_SIZE CSD[73:62], C_SIZE_MULT CSD[49:47], READ_BL_LEN CSD[83:80]
        0 => {
            let block = r[2] >> 8 & 0xf;
            let size = ((r[2] & 3) << 10 | r[1] >> 22) as u64;
            let mult = r[1] >> 7 & 7;
            if !(9..=11).contains(&block) {
                return None;
            }
            ((size + 1) << (mult + 2) << block) / SECTOR as u64
        }
        _ => return None,
    };
    // SDUC (beyond 2 TiB) has commands of its own
    (n > 0 && n <= u32::MAX as u64).then_some(n)
}

/// An R1 answer reports no error (card status bits 31-19, 16, 15 and 3).
pub fn accepted(r1: u32) -> bool {
    r1 & 0xfff9_8008 == 0
}

/// One read or write command of at most [`CHUNK`] blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// 17/18 read, 24/25 write.
    pub index: u8,
    /// The command's argument: the block, or its byte address on a card addressed in bytes.
    pub argument: u32,
    #[allow(missing_docs)]
    pub blocks: u16,
    /// The transfer mode register.
    pub mode: u16,
    /// Where its data lies in the request's buffer.
    pub at: usize,
}

/// Splits a read or write of the bridge into commands. `None`: a flush, a length that is no
/// number of sectors, or an address the card cannot be given.
pub fn pieces(job: &Job, blocks: bool) -> Option<Vec<Piece>> {
    if job.op == Op::Flush || job.len == 0 || !job.len.is_multiple_of(SECTOR) {
        return None;
    }
    let count = job.len / SECTOR;
    let read = job.op == Op::Read;
    let mut all = Vec::with_capacity(count.div_ceil(CHUNK));
    for first in (0..count).step_by(CHUNK) {
        let n = (count - first).min(CHUNK);
        let lba = job.lba.checked_add(first as u64)?;
        let argument = match blocks {
            true => u32::try_from(lba).ok()?,
            false => u32::try_from(lba.checked_mul(SECTOR as u64)?).ok()?,
        };
        let many = n > 1;
        all.push(Piece {
            index: match (read, many) {
                (true, false) => 17,
                (true, true) => 18,
                (false, false) => 24,
                (false, true) => 25,
            },
            argument,
            blocks: n as u16,
            // block count, automatic CMD12, several blocks; bit 4: the data comes from the card
            mode: (read as u16) << 4 | if many { 1 << 1 | 1 << 2 | 1 << 5 } else { 0 },
            at: first * SECTOR,
        });
    }
    Some(all)
}

/// What the status registers say about an event the driver waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Not yet.
    Wait,
    #[allow(missing_docs)]
    Ready,
    /// The controller reports an error.
    Failed,
}

/// Whether one of the events `want` came. An error counts even if the event is recorded too.
pub fn state(status: u16, errors: u16, want: u16) -> State {
    if status & ERROR != 0 || errors != 0 {
        State::Failed
    } else if status & want != 0 {
        State::Ready
    } else {
        State::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(op: Op, lba: u64, sectors: usize) -> Job {
        Job {
            op,
            lba,
            len: sectors * SECTOR,
        }
    }

    #[test]
    fn the_command_word_carries_index_answer_and_data() {
        assert_eq!(command(0, Answer::None, false), 0x0000);
        assert_eq!(command(2, Answer::Long, false), 0x0209);
        assert_eq!(command(8, Answer::Short, false), 0x081a);
        assert_eq!(command(41, Answer::Bare, false), 0x2902);
        assert_eq!(command(7, Answer::Busy, false), 0x071b);
        assert_eq!(command(17, Answer::Short, true), 0x113a);
    }

    #[test]
    fn the_clock_never_runs_faster_than_asked() {
        // 50 MHz base: 400 kHz needs 2 * 63, 25 MHz needs 2 * 1
        assert_eq!(clock(2, 50, 400), 63 << 8 | 1);
        assert_eq!(clock(2, 50, 25_000), 1 << 8 | 1);
        // more than eight bits of divisor go to bits 7-6
        assert_eq!(clock(2, 200, 400), (250 & 0xff) << 8 | 1);
        assert_eq!(clock(2, 255, 100), (0x3ff & 0xff) << 8 | 0xc0 | 1);
        // an old controller divides by powers of two only
        assert_eq!(clock(1, 50, 400), 64 << 8 | 1);
        assert_eq!(clock(1, 50, 25_000), 1 << 8 | 1);
        // a base clock at or below the wish runs undivided; none named counts as 50 MHz
        assert_eq!(clock(2, 20, 25_000), 1);
        assert_eq!(clock(2, 0, 25_000), 1 << 8 | 1);
    }

    #[test]
    fn the_csd_gives_the_size_or_nothing() {
        // version 2, C_SIZE 0x1dbf: (0x1dbf + 1) * 512 KiB
        let v2 = [0, 0x1dbf << 8, 0, 1 << 22];
        assert_eq!(sectors(v2), Some(0x1dc0 * 1024));
        // version 1: READ_BL_LEN 9, C_SIZE 4095, C_SIZE_MULT 7 -> 4096 * 512 blocks of 512
        let v1 = [0, 0x3ff << 22 | 7 << 7, 9 << 8 | 3, 0];
        assert_eq!(sectors(v1), Some(4096 * 512));
        // the same with blocks of 1024 bytes is twice the sectors
        let v1 = [0, 0x3ff << 22 | 7 << 7, 10 << 8 | 3, 0];
        assert_eq!(sectors(v1), Some(4096 * 512 * 2));
        // a block length outside the norm, an unknown version, more than 2 TiB
        assert_eq!(sectors([0, 0, 12 << 8, 0]), None);
        assert_eq!(sectors([0, 0, 0, 2 << 22]), None);
        assert_eq!(sectors([0, 0x3f_ffff << 8, 0, 1 << 22]), None);
    }

    #[test]
    fn the_operating_conditions_say_ready_and_addressing() {
        assert!(!powered(0x00ff_8000));
        assert!(powered(0x80ff_8000) && !in_blocks(0x80ff_8000));
        assert!(in_blocks(0xc0ff_8000));
        assert!(accepted(0x0000_0900));
        // out of range, write-protect violation, card ECC failed, AKE_SEQ_ERROR
        for bad in [1u32 << 31, 1 << 26, 1 << 21, 1 << 3] {
            assert!(!accepted(bad | 0x900));
        }
    }

    #[test]
    fn a_request_becomes_commands_of_at_most_a_chunk() {
        let one = pieces(&job(Op::Read, 7, 1), true).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!((one[0].index, one[0].argument, one[0].blocks), (17, 7, 1));
        assert_eq!(one[0].mode, 1 << 4);
        // 256 sectors: two commands with count, automatic stop and the direction
        let two = pieces(&job(Op::Write, 1000, 256), true).unwrap();
        assert_eq!(two.len(), 2);
        assert_eq!((two[0].index, two[0].blocks, two[0].at), (25, 128, 0));
        assert_eq!(two[1].argument, 1128);
        assert_eq!(two[1].at, 128 * SECTOR);
        assert_eq!(two[0].mode, 1 << 1 | 1 << 2 | 1 << 5);
        let odd = pieces(&job(Op::Read, 0, 129), true).unwrap();
        assert_eq!((odd[1].index, odd[1].blocks), (17, 1));
        assert_eq!(pieces(&job(Op::Read, 0, 3), true).unwrap()[0].mode, 0x36);
        // a card addressed in bytes
        assert_eq!(
            pieces(&job(Op::Write, 3, 1), false).unwrap()[0].argument,
            1536
        );
        assert_eq!(pieces(&job(Op::Write, 3, 1), false).unwrap()[0].index, 24);
    }

    #[test]
    fn what_the_card_cannot_be_given_is_refused() {
        assert_eq!(pieces(&job(Op::Flush, 0, 0), true), None);
        assert_eq!(pieces(&job(Op::Read, 0, 0), true), None);
        let ragged = Job {
            op: Op::Read,
            lba: 0,
            len: 700,
        };
        assert_eq!(pieces(&ragged, true), None);
        // beyond 32 bits of blocks, beyond 32 bits of bytes, an address that wraps
        assert_eq!(pieces(&job(Op::Read, 1 << 32, 1), true), None);
        assert_eq!(pieces(&job(Op::Read, u32::MAX as u64 - 1, 200), true), None);
        assert_eq!(pieces(&job(Op::Read, 1 << 23, 1), false), None);
        assert_eq!(pieces(&job(Op::Read, u64::MAX, 200), true), None);
    }

    #[test]
    fn an_error_wins_over_the_awaited_event() {
        assert_eq!(state(0, 0, CMD_DONE), State::Wait);
        assert_eq!(state(TRANSFER_DONE, 0, CMD_DONE), State::Wait);
        assert_eq!(state(CMD_DONE, 0, CMD_DONE), State::Ready);
        assert_eq!(
            state(BUFFER_READ, 0, BUFFER_READ | TRANSFER_DONE),
            State::Ready
        );
        assert_eq!(state(CMD_DONE | ERROR, 0, CMD_DONE), State::Failed);
        assert_eq!(state(CMD_DONE, 1 << 4, CMD_DONE), State::Failed);
    }
}
