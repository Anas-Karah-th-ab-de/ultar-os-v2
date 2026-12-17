//! AHCI (Serial ATA AHCI 1.3.1, ATA8-ACS): registers, the command of one request, the drive's
//! identity and the end of a command as plain arithmetic. `main.rs` does the I/O.
//!
//! One port, command slot 0, one command at a time; the data of a request lies in one piece of
//! the driver's DMA memory, so the table of data regions has one entry.

use crate::{Job, Op, PAGE, SECTOR};
use ultar_hal_pci::BLK_MAX;

/// Host capabilities.
pub const HBA_CAP: usize = 0x00;
/// Global host control.
pub const HBA_GHC: usize = 0x04;
/// Interrupt status, a bit per port.
pub const HBA_IS: usize = 0x08;
/// Ports implemented, a bit per port.
pub const HBA_PI: usize = 0x0c;
/// `GHC`: AHCI enable, interrupt enable, reset.
pub const GHC_AE: u32 = 1 << 31;
#[allow(missing_docs)]
pub const GHC_IE: u32 = 1 << 1;
#[allow(missing_docs)]
pub const GHC_HR: u32 = 1;
/// `CAP.S64A`: the controller takes addresses above 4 GiB.
pub const CAP_S64A: u32 = 1 << 31;

/// Registers of a port, from [`port`].
pub const P_CLB: usize = 0x00;
#[allow(missing_docs)]
pub const P_FB: usize = 0x08;
#[allow(missing_docs)]
pub const P_IS: usize = 0x10;
#[allow(missing_docs)]
pub const P_IE: usize = 0x14;
#[allow(missing_docs)]
pub const P_CMD: usize = 0x18;
#[allow(missing_docs)]
pub const P_TFD: usize = 0x20;
#[allow(missing_docs)]
pub const P_SIG: usize = 0x24;
#[allow(missing_docs)]
pub const P_SSTS: usize = 0x28;
#[allow(missing_docs)]
pub const P_SERR: usize = 0x30;
#[allow(missing_docs)]
pub const P_CI: usize = 0x38;

/// `PxCMD`: start, spin up, power on, FIS receive enable, FIS receive running, command list
/// running.
pub const CMD_ST: u32 = 1;
#[allow(missing_docs)]
pub const CMD_SUD: u32 = 1 << 1;
#[allow(missing_docs)]
pub const CMD_POD: u32 = 1 << 2;
#[allow(missing_docs)]
pub const CMD_FRE: u32 = 1 << 4;
#[allow(missing_docs)]
pub const CMD_FR: u32 = 1 << 14;
#[allow(missing_docs)]
pub const CMD_CR: u32 = 1 << 15;
/// `PxIS`/`PxIE`: task file error.
pub const IS_TFES: u32 = 1 << 30;
/// The port interrupts the driver wants: the four FIS kinds that end a command, and errors.
pub const PORT_IE: u32 = 0b1111 | IS_TFES;
/// `PxSIG` of an ATA drive.
pub const SIG_ATA: u32 = 0x0000_0101;
/// `PxTFD`: busy or data request – the drive takes no command.
pub const TFD_BUSY: u32 = 0x88;

/// Ports a controller can have.
pub const PORTS: usize = 32;
/// Bytes of BAR 5 that hold the registers of all ports.
pub const REG_SPAN: usize = 0x100 + PORTS * 0x80;

/// Offset of the registers of port `i`.
pub fn port(i: usize) -> usize {
    0x100 + i * 0x80
}

/// The driver's DMA memory: a page with the command list and the area for received FISes, a
/// page with the command table, then the data.
pub const PAGES: usize = 2 + BLK_MAX / PAGE;
/// Offsets in it.
pub const LIST: usize = 0;
#[allow(missing_docs)]
pub const RECEIVED: usize = 0x400;
#[allow(missing_docs)]
pub const TABLE: usize = PAGE;
#[allow(missing_docs)]
pub const DATA: usize = 2 * PAGE;
/// Where the one data region stands in the command table.
pub const TABLE_REGION: usize = 0x80;
/// Bytes of the command table the driver writes: the command FIS area and one region.
pub const TABLE_LEN: usize = TABLE_REGION + 16;

const ATA_IDENTIFY: u8 = 0xec;
const ATA_READ_DMA_EXT: u8 = 0x25;
const ATA_WRITE_DMA_EXT: u8 = 0x35;
const ATA_FLUSH_CACHE_EXT: u8 = 0xea;

/// What the drive is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ata {
    /// Its identity: 512 bytes.
    Identify,
    /// A request of the bridge.
    Job(Job),
}

impl Ata {
    /// Bytes of data that move.
    pub fn len(&self) -> usize {
        match self {
            Ata::Identify => SECTOR,
            Ata::Job(j) => j.len,
        }
    }

    /// Whether no data moves (a flush).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn writes(&self) -> bool {
        matches!(self, Ata::Job(j) if j.op == Op::Write)
    }
}

/// The command table for `ata` whose data lies at device address `data`: the register FIS to
/// the drive (48-bit addresses), then the one data region.
pub fn table(ata: &Ata, data: u64) -> [u8; TABLE_LEN] {
    let (cmd, lba, sectors) = match ata {
        Ata::Identify => (ATA_IDENTIFY, 0, 0),
        Ata::Job(j) => match j.op {
            Op::Read => (ATA_READ_DMA_EXT, j.lba, j.len / SECTOR),
            Op::Write => (ATA_WRITE_DMA_EXT, j.lba, j.len / SECTOR),
            Op::Flush => (ATA_FLUSH_CACHE_EXT, 0, 0),
        },
    };
    let mut t = [0u8; TABLE_LEN];
    // host to device, a command; LBA mode
    t[..4].copy_from_slice(&[0x27, 0x80, cmd, 0]);
    let l = lba.to_le_bytes();
    t[4..8].copy_from_slice(&[l[0], l[1], l[2], 1 << 6]);
    t[8..11].copy_from_slice(&l[3..6]);
    t[12..14].copy_from_slice(&(sectors as u16).to_le_bytes());
    if !ata.is_empty() {
        t[TABLE_REGION..TABLE_REGION + 8].copy_from_slice(&data.to_le_bytes());
        t[TABLE_REGION + 12..].copy_from_slice(&(ata.len() as u32 - 1).to_le_bytes());
    }
    t
}

/// The command header of slot 0 for `ata` whose table lies at device address `table`: a FIS of
/// five words, the direction, the number of data regions, no bytes moved yet.
pub fn header(ata: &Ata, table: u64) -> [u32; 4] {
    let regions = !ata.is_empty() as u32;
    [
        5 | (ata.writes() as u32) << 6 | regions << 16,
        0,
        table as u32,
        (table >> 32) as u32,
    ]
}

/// What the drive says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    /// Sectors of 512 bytes.
    pub sectors: u64,
    #[allow(missing_docs)]
    pub model: String,
}

/// Decodes IDENTIFY DEVICE (the device's words: text is cut to printable ASCII). `None`: not an
/// ATA disk with 48-bit addresses and logical sectors of 512 bytes, or without size.
pub fn identity(page: &[u8]) -> Option<Identity> {
    let word = |i: usize| {
        page.get(2 * i..2 * i + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let ata = word(0)? & 1 << 15 == 0;
    let lba48 = word(83)? & 1 << 10 != 0;
    // word 106 valid (bit 14 set, bit 15 clear) and bit 12: logical sectors larger than 512 bytes
    let w106 = word(106)?;
    let big_sectors = w106 & 0xc000 == 0x4000 && w106 & 1 << 12 != 0;
    let sectors = (100..104)
        .rev()
        .try_fold(0u64, |n, i| Some(n << 16 | word(i)? as u64))?;
    if !ata || !lba48 || big_sectors || sectors == 0 {
        return None;
    }
    let model: String = (27..47)
        .filter_map(word)
        .flat_map(|w| [(w >> 8) as u8, w as u8])
        .map(|b| {
            if (0x20..0x7f).contains(&b) {
                b as char
            } else {
                ' '
            }
        })
        .collect();
    Some(Identity {
        sectors,
        model: model.trim().to_string(),
    })
}

/// Where the one command stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The drive has not answered.
    Pending,
    /// Finished; `ok`: without error and with all of `want` bytes moved.
    Done {
        #[allow(missing_docs)]
        ok: bool,
    },
}

/// Judges the port after the command in slot 0 was issued: `PxCI`, `PxIS`, `PxTFD` and the
/// byte count the controller wrote into the command header, against the `want` bytes of data.
pub fn state(ci: u32, is: u32, tfd: u32, moved: u32, want: usize) -> State {
    if is & IS_TFES != 0 {
        return State::Done { ok: false };
    }
    if ci & 1 != 0 {
        return State::Pending;
    }
    State::Done {
        ok: tfd & 1 == 0 && moved as usize == want,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(op: Op, lba: u64, len: usize) -> Ata {
        Ata::Job(Job { op, lba, len })
    }

    #[test]
    fn layout_fits() {
        assert_eq!(port(0), 0x100);
        assert_eq!(port(31) + 0x80, REG_SPAN);
        const { assert!(RECEIVED + 256 <= PAGE && TABLE_LEN <= PAGE) };
        assert_eq!(DATA + BLK_MAX, PAGES * PAGE);
    }

    #[test]
    fn table_names_command_address_and_region() {
        let t = table(&job(Op::Read, 0x0102_0304_0506, 8192), 0x1_0000_2000);
        assert_eq!(
            &t[..14],
            &[0x27, 0x80, 0x25, 0, 6, 5, 4, 0x40, 3, 2, 1, 0, 16, 0]
        );
        assert_eq!(&t[0x80..0x88], &0x1_0000_2000u64.to_le_bytes());
        assert_eq!(&t[0x8c..], &8191u32.to_le_bytes());
        let t = table(&job(Op::Write, 0, BLK_MAX), 0x2000);
        assert_eq!((t[2], t[12], t[13]), (0x35, 0, 1));
        assert_eq!(&t[0x8c..], &(BLK_MAX as u32 - 1).to_le_bytes());
        let t = table(&job(Op::Flush, 0, 0), 0x2000);
        assert_eq!(t[2], 0xea);
        assert!(t[4..].iter().enumerate().all(|(i, b)| *b == 0 || i == 3));
        let t = table(&Ata::Identify, 0x2000);
        assert_eq!((t[2], t[12]), (0xec, 0));
        assert_eq!(&t[0x8c..], &511u32.to_le_bytes());
    }

    #[test]
    fn header_names_direction_and_regions() {
        assert_eq!(
            header(&job(Op::Read, 0, 512), 0x1_0000_1000),
            [5 | 1 << 16, 0, 0x1000, 1]
        );
        assert_eq!(
            header(&job(Op::Write, 0, 512), 0x1000)[0],
            5 | 1 << 6 | 1 << 16
        );
        assert_eq!(header(&job(Op::Flush, 0, 0), 0x1000)[0], 5);
        assert_eq!(header(&Ata::Identify, 0x1000)[0], 5 | 1 << 16);
    }

    fn page(sectors: u64, w83: u16, w106: u16) -> Vec<u8> {
        let mut p = vec![0u8; 512];
        let mut put = |i: usize, w: u16| p[2 * i..2 * i + 2].copy_from_slice(&w.to_le_bytes());
        put(83, w83);
        put(106, w106);
        for i in 0..4 {
            put(100 + i, (sectors >> (16 * i)) as u16);
        }
        put(27, u16::from_be_bytes(*b"QE"));
        put(28, u16::from_be_bytes(*b"MU"));
        put(29, 0x0120);
        p
    }

    #[test]
    fn identity_is_decoded_and_refused() {
        let id = identity(&page(0x1_0000_0001, 1 << 10, 0)).unwrap();
        assert_eq!((id.sectors, id.model.as_str()), (0x1_0000_0001, "QEMU"));
        assert_eq!(identity(&page(0, 1 << 10, 0)), None);
        assert_eq!(identity(&page(100, 0, 0)), None);
        // 4-KiB logical sectors; the same bit in a word that is not valid counts for nothing
        assert_eq!(identity(&page(100, 1 << 10, 0x5000)), None);
        assert!(identity(&page(100, 1 << 10, 0x1000)).is_some());
        assert!(identity(&page(100, 1 << 10, 0x6000)).is_some());
        let mut atapi = page(100, 1 << 10, 0);
        atapi[1] = 0x80;
        assert_eq!(identity(&atapi), None);
        assert_eq!(identity(&page(100, 1 << 10, 0)[..200]), None);
    }

    #[test]
    fn only_a_complete_answer_counts() {
        assert_eq!(state(1, 0, 0x50, 0, 512), State::Pending);
        assert_eq!(state(0, 1, 0x50, 512, 512), State::Done { ok: true });
        assert_eq!(state(0, 1, 0x50, 0, 0), State::Done { ok: true });
        assert_eq!(state(0, 1, 0x50, 256, 512), State::Done { ok: false });
        assert_eq!(state(0, 1, 0x51, 512, 512), State::Done { ok: false });
        assert_eq!(state(1, IS_TFES, 0x51, 0, 512), State::Done { ok: false });
    }
}
