//! VMware vmxnet3 (`15ad:07b0`, also emulated by QEMU): what `vmxnet3.rs` computes without the card.
//! The layout of the kernel driver `drivers/vmxnet3.rs` (VMware's open device interface,
//! `vmxnet3_defs.h`, revision 1): one control page holds the driver-shared area, the two queue
//! descriptors and the small rings; what the card reports in a completion (slot, ring, length) is
//! checked here before the driver touches a buffer with it – a slot outside the ring ends the
//! driver instead of reaching a foreign buffer.

/// Ring sizes (multiples of 32 as the device wants them); the completion ring of the receive
/// queue serves both receive rings.
pub const TXN: usize = 32;
pub const RXN: usize = 32;
pub const RX_COMP: usize = 2 * RXN;
/// Bytes of one buffer and of one entry of the transmit data ring.
pub const BUF: usize = 2048;
pub const DATA_DESC: usize = 128;
/// Bytes of a ring descriptor (all rings).
pub const DESC: usize = 16;

/// Offsets in the control page; every ring starts on 512 bytes (the device's ring alignment).
pub const SHARED: usize = 0;
pub const QUEUE_DESC: usize = 1024;
pub const TX_RING: usize = 1536;
pub const TX_COMP: usize = 2048;
pub const RX_RING: [usize; 2] = [2560, 3072];
pub const RX_COMP_RING: usize = 3584;
/// Bytes of the control area: two pages.
pub const CONTROL: usize = RX_COMP_RING + RX_COMP * DESC;
pub const CONTROL_PAGES: usize = CONTROL.div_ceil(4096);

// the layout fits, every ring starts on 512 bytes and ends before the next one
const _: () = {
    assert!(SHARED + DS_LEN as usize <= QUEUE_DESC && QUEUE_DESC + 512 <= TX_RING);
    assert!(TX_RING + TXN * DESC <= TX_COMP && TX_COMP + TXN * DESC <= RX_RING[0]);
    assert!(RX_RING[0] + RXN * DESC <= RX_RING[1] && RX_RING[1] + RXN * DESC <= RX_COMP_RING);
    assert!(
        TX_RING.is_multiple_of(512)
            && TX_COMP.is_multiple_of(512)
            && RX_COMP_RING.is_multiple_of(512)
    );
    assert!(RX_RING[0].is_multiple_of(512) && RX_RING[1].is_multiple_of(512) && CONTROL_PAGES == 2);
    assert!(DS_ECR + 4 + 20 == DS_LEN as usize);
};

/// Offsets in the driver-shared area (`Vmxnet3_DriverShared`).
pub const DS_MAGIC: usize = 0;
pub const DS_SIZE: usize = 4;
pub const DS_MISC: usize = 8;
pub const DS_INTR: usize = 8 + 72;
pub const DS_RXF: usize = 8 + 72 + 40;
/// Event cause register the device sets (after the device-read part of 688 bytes).
pub const DS_ECR: usize = 8 + 688;
pub const DS_LEN: u32 = 720;
pub const MAGIC: u32 = 0xbabe_fee1;

/// Receive filter: unicast to us, broadcast, all multicast.
pub const RX_MODE: u32 = 1 | 4 | 8;

/// Commands written to the command register; the read back is the result.
pub const CMD_ACTIVATE: u32 = 0xCAFE_0000;
pub const CMD_QUIESCE: u32 = 0xCAFE_0001;
pub const CMD_RESET: u32 = 0xCAFE_0002;
pub const CMD_UPDATE_RX_MODE: u32 = 0xCAFE_0003;
pub const CMD_GET_LINK: u32 = 0xF00D_0002;

/// Event causes: receive queue error, transmit queue error, link change.
pub const ECR_RQERR: u32 = 1;
pub const ECR_TQERR: u32 = 2;
pub const ECR_LINK: u32 = 4;

/// (up, Mbit/s) of the answer to `CMD_GET_LINK`.
pub fn link(v: u32) -> (bool, u32) {
    let up = v & 1 != 0;
    (up, if up { v >> 16 } else { 0 })
}

/// The address of the MAC registers (low four bytes, high two).
pub fn mac(lo: u32, hi: u32) -> [u8; 6] {
    let l = lo.to_le_bytes();
    let h = hi.to_le_bytes();
    [l[0], l[1], l[2], l[3], h[0], h[1]]
}

/// Word 2 of a receive descriptor: buffer length, buffer type (0 head, 1 body), generation bit.
pub fn rx_desc_word(ring: usize, gen: u32) -> u32 {
    BUF as u32 | (ring as u32) << 14 | gen << 31
}

/// Words 2 and 3 of a transmit descriptor: length and generation bit; end of packet and a
/// completion for it.
pub fn tx_desc_words(len: usize, gen: u32) -> (u32, u32) {
    (len as u32 & 0x3fff | gen << 14, 1 << 12 | 1 << 13)
}

/// Whether the completion entry with word 3 `w3` is the device's (its generation bit is ours).
pub fn owned(w3: u32, gen: u32) -> bool {
    w3 >> 31 == gen
}

/// A receive completion, checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RxDone {
    /// Receive ring (0 head buffers, 1 body buffers) and slot whose buffer the card filled.
    pub ring: usize,
    pub slot: usize,
    /// Frame length when the buffer holds a whole frame without error, else `None` (dropped).
    pub frame: Option<usize>,
}

/// Decodes words 0 and 2 of a receive completion. `Err`: the card names a ring or slot that is
/// not there (it is not to be trusted).
pub fn rx_done(w0: u32, w2: u32) -> Result<RxDone, String> {
    let slot = (w0 & 0xfff) as usize;
    // rqID: 0 = ring 0 of queue 0, 1 (= numRxQueues) = its ring 1
    let ring = match (w0 >> 16) & 0x3ff {
        0 => 0,
        1 => 1,
        q => return Err(format!("empfangsring {q}")),
    };
    if slot >= RXN {
        return Err(format!("empfangsplatz {slot}"));
    }
    let (sop, eop) = (w0 & 1 << 14 != 0, w0 & 1 << 15 != 0);
    let len = (w2 & 0x3fff) as usize;
    let err = w2 & 1 << 14 != 0;
    let whole = sop && eop && !err && (14..=crate::MAX_FRAME.min(BUF)).contains(&len);
    Ok(RxDone {
        ring,
        slot,
        frame: whole.then_some(len),
    })
}

/// Transmit slots a completion for slot `idx` frees, when `busy` slots from `oldest` on are in the
/// card's hands. `Err`: the card completes a slot it does not hold.
pub fn tx_done(idx: u32, oldest: usize, busy: usize) -> Result<usize, String> {
    let idx = (idx & 0xfff) as usize;
    if idx >= TXN {
        return Err(format!("sendeplatz {idx}"));
    }
    let done = (idx + TXN - oldest) % TXN + 1;
    if done > busy {
        return Err(format!(
            "sendeplatz {idx} nicht vergeben ({busy} ab {oldest})"
        ));
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_mac_and_descriptors() {
        assert_eq!(link(0), (false, 0));
        assert_eq!(link(10000 << 16), (false, 0));
        assert_eq!(link(10000 << 16 | 1), (true, 10000));
        assert_eq!(
            mac(0x1200_5452, 0x5634),
            [0x52, 0x54, 0x00, 0x12, 0x34, 0x56]
        );
        assert_eq!(rx_desc_word(0, 1), 2048 | 1 << 31);
        assert_eq!(rx_desc_word(1, 0), 2048 | 1 << 14);
        assert_eq!(tx_desc_words(60, 1), (60 | 1 << 14, 0x3000));
        assert!(owned(1 << 31, 1));
        assert!(!owned(1 << 31, 0));
        assert!(owned(0x7fff_ffff, 0));
    }

    #[test]
    fn receive_completion_checked() {
        let whole = |ring: u32, slot: u32| slot | ring << 16 | 1 << 14 | 1 << 15;
        assert_eq!(
            rx_done(whole(0, 5), 60),
            Ok(RxDone {
                ring: 0,
                slot: 5,
                frame: Some(60)
            })
        );
        assert_eq!(rx_done(whole(1, 31), 1514).unwrap().ring, 1);
        // error bit, too short, too long, not a whole frame: dropped, the buffer goes back
        assert_eq!(rx_done(whole(0, 1), 60 | 1 << 14).unwrap().frame, None);
        assert_eq!(rx_done(whole(0, 1), 13).unwrap().frame, None);
        assert_eq!(rx_done(whole(0, 1), 1519).unwrap().frame, None);
        assert_eq!(rx_done(whole(0, 1) & !(1 << 15), 60).unwrap().frame, None);
        // a slot or ring that is not there
        assert!(rx_done(whole(0, 32), 60).is_err());
        assert!(rx_done(whole(0, 0xfff), 60).is_err());
        assert!(rx_done(whole(2, 0), 60).is_err());
        assert!(rx_done(whole(0x3ff, 0), 60).is_err());
    }

    #[test]
    fn transmit_completion_checked() {
        assert_eq!(tx_done(3, 3, 1), Ok(1));
        assert_eq!(tx_done(5, 3, 4), Ok(3));
        // wraps around the ring
        assert_eq!(tx_done(1, 30, 4), Ok(4));
        // a slot not in the card's hands, or outside the ring
        assert!(tx_done(5, 3, 2).is_err());
        assert!(tx_done(3, 3, 0).is_err());
        assert!(tx_done(32, 0, 31).is_err());
        assert_eq!(tx_done(1, 3, 31), Ok(31));
        assert!(tx_done(2, 3, 31).is_err());
    }
}
