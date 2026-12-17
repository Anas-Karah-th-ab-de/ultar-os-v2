//! USB mass storage, bulk-only transport (USB MSC BOT 1.0) with the transparent SCSI command set
//! (SBC, SPC): the wrappers, the few commands a disk needs and their answers as plain
//! arithmetic. `speicher.rs` does the I/O.

use crate::Interface;

/// Bytes of a command block wrapper.
pub const CBW_LEN: usize = 31;
/// Bytes of a command status wrapper.
pub const CSW_LEN: usize = 13;
/// Bytes of a block: the bridge to the kernel's block layer speaks 512.
pub const BLOCK: usize = 512;
/// Most bytes one command moves: one page of the driver's memory.
pub const CHUNK: usize = 4096;
/// Most blocks one request of the bridge has (128 KiB).
pub const REQUEST_BLOCKS: u64 = 256;
/// Bytes of the sense data asked for.
pub const SENSE_LEN: usize = 18;
/// Sense key "illegal request": the device does not know the command.
pub const SENSE_ILLEGAL: u8 = 5;
/// Sense key "unit attention": the medium or the device changed, the command is to be repeated.
pub const SENSE_ATTENTION: u8 = 6;

/// The storage function of a configuration: SCSI over bulk-only transport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Function {
    /// Endpoint address and packet size.
    pub bulk_in: (u8, u16),
    #[allow(missing_docs)]
    pub bulk_out: (u8, u16),
}

/// Finds the storage function among `ifs`: class 08, SCSI transparent (06), bulk-only (0x50),
/// with a bulk endpoint in each direction.
pub fn function(ifs: &[Interface]) -> Option<Function> {
    ifs.iter()
        .filter(|i| (i.class, i.sub, i.proto) == (0x08, 0x06, 0x50))
        .find_map(|i| {
            let bulk = |input: bool| {
                i.eps
                    .iter()
                    .find(|e| e.1 & 3 == 2 && (e.0 & 0x80 != 0) == input && e.2 != 0)
                    .map(|e| (e.0, e.2))
            };
            Some(Function {
                bulk_in: bulk(true)?,
                bulk_out: bulk(false)?,
            })
        })
}

/// The wrapper of command `cdb` (at most 16 bytes) for logical unit 0 with `len` bytes of data,
/// read by the host if `input`.
pub fn cbw(tag: u32, len: u32, input: bool, cdb: &[u8]) -> [u8; CBW_LEN] {
    let n = cdb.len().min(16);
    let mut w = [0u8; CBW_LEN];
    w[..4].copy_from_slice(b"USBC");
    w[4..8].copy_from_slice(&tag.to_le_bytes());
    w[8..12].copy_from_slice(&len.to_le_bytes());
    w[12] = (input as u8) << 7;
    w[14] = n as u8;
    w[15..15 + n].copy_from_slice(&cdb[..n]);
    w
}

/// Judges a status wrapper against the command `tag` with `len` bytes of data: whether the
/// command passed and how many bytes did not move. `None`: not the answer to this command, or
/// a phase error – the transport is out of step.
pub fn csw(raw: &[u8], tag: u32, len: u32) -> Option<(bool, u32)> {
    let word = |at: usize| {
        raw.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let residue = word(8)?;
    let status = *raw.get(12)?;
    if raw.len() != CSW_LEN
        || &raw[..4] != b"USBS"
        || word(4)? != tag
        || residue > len
        || status > 1
    {
        return None;
    }
    Some((status == 0, residue))
}

/// TEST UNIT READY.
pub fn test_unit_ready() -> [u8; 6] {
    [0; 6]
}

/// REQUEST SENSE for [`SENSE_LEN`] bytes.
pub fn request_sense() -> [u8; 6] {
    [0x03, 0, 0, 0, SENSE_LEN as u8, 0]
}

/// READ CAPACITY (10): eight bytes.
pub fn read_capacity() -> [u8; 10] {
    [0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0]
}

fn rw(op: u8, lba: u32, blocks: u16) -> [u8; 10] {
    let (l, b) = (lba.to_be_bytes(), blocks.to_be_bytes());
    [op, 0, l[0], l[1], l[2], l[3], 0, b[0], b[1], 0]
}

/// READ (10).
pub fn read10(lba: u32, blocks: u16) -> [u8; 10] {
    rw(0x28, lba, blocks)
}

/// WRITE (10).
pub fn write10(lba: u32, blocks: u16) -> [u8; 10] {
    rw(0x2a, lba, blocks)
}

/// SYNCHRONIZE CACHE (10) for the whole medium.
pub fn synchronize_cache() -> [u8; 10] {
    [0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// The blocks of the medium from the answer to READ CAPACITY (10). `None`: its blocks are not
/// 512 bytes, it is empty, or it is larger than the command can say (2 TiB).
pub fn capacity(raw: &[u8]) -> Option<u64> {
    let word = |at: usize| {
        raw.get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let (last, block) = (word(0)?, word(4)?);
    (block as usize == BLOCK && last != u32::MAX && last != 0).then_some(last as u64 + 1)
}

/// The sense key of fixed-format sense data.
pub fn sense_key(raw: &[u8]) -> Option<u8> {
    matches!(raw.first()? & 0x7f, 0x70 | 0x71).then_some(raw.get(2)? & 0xf)
}

/// What a request of the kernel asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    #[allow(missing_docs)]
    Read,
    #[allow(missing_docs)]
    Write,
    #[allow(missing_docs)]
    Flush,
}

/// Checks a request of the bridge (`op` 0 read, 1 write, 2 flush) against a medium of
/// `capacity` blocks. `None`: refused.
pub fn request(op: u64, lba: u64, blocks: u64, capacity: u64) -> Option<Op> {
    let op = match op {
        0 => Op::Read,
        1 => Op::Write,
        2 => return Some(Op::Flush),
        _ => return None,
    };
    let end = lba.checked_add(blocks)?;
    (blocks != 0 && blocks <= REQUEST_BLOCKS && end <= capacity && end <= 1 << 32).then_some(op)
}

/// The commands a request of `blocks` blocks from `lba` goes in: `(first block, bytes into the
/// request's data, bytes)`.
pub fn chunks(lba: u64, blocks: u64) -> impl Iterator<Item = (u32, usize, usize)> {
    let len = blocks as usize * BLOCK;
    (0..len.div_ceil(CHUNK)).map(move |i| {
        let skip = i * CHUNK;
        (
            (lba + (skip / BLOCK) as u64) as u32,
            skip,
            (len - skip).min(CHUNK),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(class: (u8, u8, u8), eps: &[(u8, u8, u16, u8)]) -> Interface {
        Interface {
            number: 0,
            class: class.0,
            sub: class.1,
            proto: class.2,
            eps: eps.to_vec(),
        }
    }

    #[test]
    fn the_storage_function_is_found() {
        let stick = iface((8, 6, 0x50), &[(0x81, 2, 512, 0), (0x02, 2, 512, 0)]);
        let f = function(&[iface((3, 1, 1), &[(0x83, 3, 8, 10)]), stick.clone()]).unwrap();
        assert_eq!((f.bulk_in, f.bulk_out), ((0x81, 512), (0x02, 512)));
        // another transport (UAS), another command set, an endpoint missing or without size
        assert_eq!(function(&[iface((8, 6, 0x62), &stick.eps)]), None);
        assert_eq!(function(&[iface((8, 2, 0x50), &stick.eps)]), None);
        assert_eq!(function(&[iface((8, 6, 0x50), &[(0x81, 2, 512, 0)])]), None);
        assert_eq!(
            function(&[iface((8, 6, 0x50), &[(0x81, 2, 0, 0), (0x02, 2, 512, 0)])]),
            None
        );
        assert_eq!(
            function(&[iface((8, 6, 0x50), &[(0x81, 3, 64, 1), (0x02, 2, 512, 0)])]),
            None
        );
    }

    #[test]
    fn wrappers() {
        let w = cbw(0x0102_0304, 4096, true, &read10(0x0a0b_0c0d, 8));
        assert_eq!(
            &w[..15],
            &[b'U', b'S', b'B', b'C', 4, 3, 2, 1, 0, 0x10, 0, 0, 0x80, 0, 10]
        );
        assert_eq!(&w[15..25], &[0x28, 0, 0x0a, 0x0b, 0x0c, 0x0d, 0, 0, 8, 0]);
        assert_eq!(cbw(1, 0, false, &test_unit_ready())[12..15], [0, 0, 6]);
        assert_eq!(write10(1, 0x0102)[..9], [0x2a, 0, 0, 0, 0, 1, 0, 1, 2]);

        let s = |tag: u32, residue: u32, status: u8| {
            let mut r = b"USBS".to_vec();
            r.extend_from_slice(&tag.to_le_bytes());
            r.extend_from_slice(&residue.to_le_bytes());
            r.push(status);
            r
        };
        assert_eq!(csw(&s(7, 0, 0), 7, 512), Some((true, 0)));
        assert_eq!(csw(&s(7, 12, 1), 7, 512), Some((false, 12)));
        assert_eq!(csw(&s(8, 0, 0), 7, 512), None);
        assert_eq!(csw(&s(7, 513, 0), 7, 512), None);
        assert_eq!(csw(&s(7, 0, 2), 7, 512), None);
        assert_eq!(csw(&s(7, 0, 0)[..12], 7, 512), None);
        let mut wrong = s(7, 0, 0);
        wrong[3] = b'C';
        assert_eq!(csw(&wrong, 7, 512), None);
    }

    #[test]
    fn capacity_and_sense() {
        assert_eq!(capacity(&[0, 1, 0xff, 0xff, 0, 0, 2, 0]), Some(0x20000));
        assert_eq!(capacity(&[0, 1, 0xff, 0xff, 0, 0, 0x10, 0]), None);
        assert_eq!(capacity(&[0xff, 0xff, 0xff, 0xff, 0, 0, 2, 0]), None);
        assert_eq!(capacity(&[0, 0, 0, 0, 0, 0, 2, 0]), None);
        assert_eq!(capacity(&[0, 1, 0xff]), None);
        assert_eq!(sense_key(&[0x70, 0, 0x05, 0]), Some(5));
        assert_eq!(sense_key(&[0xf0, 0, 0x26]), Some(6));
        assert_eq!(sense_key(&[0x72, 0, 0x05]), None);
        assert_eq!(sense_key(&[0x70]), None);
    }

    #[test]
    fn requests_are_checked_and_cut() {
        assert_eq!(request(0, 8, 8, 16), Some(Op::Read));
        assert_eq!(request(1, 9, 8, 16), None);
        assert_eq!(request(1, 0, 0, 16), None);
        assert_eq!(request(1, 0, 257, 1 << 20), None);
        assert_eq!(request(0, u64::MAX, 2, u64::MAX), None);
        assert_eq!(request(0, (1 << 32) - 1, 2, 1 << 40), None);
        assert_eq!(request(2, 99, 99, 16), Some(Op::Flush));
        assert_eq!(request(3, 0, 1, 16), None);
        let c: Vec<_> = chunks(100, 20).collect();
        assert_eq!(c, [(100, 0, 4096), (108, 4096, 4096), (116, 8192, 2048)]);
        assert_eq!(chunks(0, 256).count(), 32);
        assert_eq!(chunks(5, 1).collect::<Vec<_>>(), [(5, 0, 512)]);
    }
}
