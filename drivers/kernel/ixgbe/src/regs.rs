//! Registers (byte offsets in BAR 0) and their bits, as far as the driver uses them.
#![allow(missing_docs)] // the names are those of the datasheets

pub const CTRL: u32 = 0x00000;
/// No new requests on PCI Express.
pub const CTRL_GIO_DIS: u32 = 1 << 2;
pub const CTRL_RST: u32 = 1 << 26;
pub const STATUS: u32 = 0x00008;
/// Requests of the card are still under way.
pub const STATUS_GIO: u32 = 1 << 19;
pub const CTRL_EXT: u32 = 0x00018;
pub const CTRL_EXT_NS_DIS: u32 = 1 << 16;
/// A driver holds the card; without it the card's firmware has it.
pub const CTRL_EXT_DRV_LOAD: u32 = 1 << 28;
pub const EICR: u32 = 0x00800;
pub const EIAC: u32 = 0x00810;
pub const EITR0: u32 = 0x00820;
pub const EIMS: u32 = 0x00880;
pub const EIMC: u32 = 0x00888;
pub const EIAM: u32 = 0x00890;
pub const GPIE: u32 = 0x00898;
pub const IVAR0: u32 = 0x00900;
pub const EIMC_EX: [u32; 2] = [0x00ab0, 0x00ab4];
pub const RDBAL: u32 = 0x01000;
pub const RDBAH: u32 = 0x01004;
pub const RDLEN: u32 = 0x01008;
pub const RDH: u32 = 0x01010;
pub const RDT: u32 = 0x01018;
pub const RXDCTL: u32 = 0x01028;
/// Enable bit of RXDCTL and TXDCTL.
pub const QUEUE_ON: u32 = 1 << 25;
/// TXDCTL: what waits in the queue is thrown away.
pub const QUEUE_FLUSH: u32 = 1 << 26;
pub const SRRCTL: u32 = 0x02100;
pub const SRRCTL_DROP: u32 = 1 << 28;
pub const RDRXCTL: u32 = 0x02f00;
pub const RDRXCTL_CRC_STRIP: u32 = 1 << 1;
pub const RXCTRL: u32 = 0x03000;
pub const RXCTRL_ON: u32 = 1;
pub const HLREG0: u32 = 0x04240;
/// CRC added when sending, stripped when receiving, short frames filled up.
pub const HLREG0_NORMAL: u32 = 1 | 1 << 1 | 1 << 10;
pub const HLREG0_LOOP: u32 = 1 << 15;
pub const LINKS: u32 = 0x042a4;
pub const MACC: u32 = 0x04330;
pub const DMATXCTL: u32 = 0x04a80;
pub const FCTRL: u32 = 0x05080;
/// All groups, broadcasts.
pub const FCTRL_GROUPS: u32 = 1 << 8 | 1 << 10;
/// Every frame, whomever it is for.
pub const FCTRL_ALL: u32 = 1 << 9;
pub const MTA: u32 = 0x05200;
pub const TDBAL: u32 = 0x06000;
pub const TDBAH: u32 = 0x06004;
pub const TDLEN: u32 = 0x06008;
pub const TDH: u32 = 0x06010;
pub const TDT: u32 = 0x06018;
pub const TXDCTL: u32 = 0x06028;
pub const RAL0: u32 = 0x0a200;
pub const RAH0: u32 = 0x0a204;
pub const EEC: u32 = 0x10010;
/// The card read its memory after the reset.
pub const EEC_READ: u32 = 1 << 9;
pub const GCR_EXT: u32 = 0x11050;
/// The buffers towards PCI Express are emptied.
pub const GCR_EXT_CLEAR: u32 = 1 << 30;

/// E610: command words, answer words (at once, later), data.
pub const PF_HIBA: u32 = 0x84000;
pub const PF_HIDA: u32 = 0x85000;
pub const PF_HIDA_2: u32 = 0x85020;
pub const PF_HICR: u32 = 0x82048;
