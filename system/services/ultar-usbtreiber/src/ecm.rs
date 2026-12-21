//! Rules of a USB network adapter of the standard classes CDC-ECM (Ethernet Networking Control
//! Model) and CDC-NCM (Network Control Model: the same descriptors, frames in transfer blocks,
//! `ultar_usbnetz::ncm`): where its endpoints are in a configuration descriptor, its address, what it reports and
//! how long a frame may be. Everything here reads bytes a device wrote, so every length is checked
//! and nothing is taken on trust.

/// Packet filter set at the adapter: frames to its own address, broadcast and all multicast.
pub const FILTER: u16 = 0b1110;
/// Shortest and longest Ethernet frame taken from or given to an adapter (header .. VLAN frame).
pub const FRAME_MIN: usize = 14;
pub const FRAME_MAX: usize = 1518;
/// Bytes asked for in one transfer from the adapter (a frame ends with a short packet).
pub const RX_LEN: u32 = 2048;

/// A bulk endpoint: `(address, packet size)`.
pub type End = (u8, u16);

/// A network function in a configuration: which configuration, its two interfaces and endpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Function {
    /// `bConfigurationValue` of the configuration that holds the function.
    pub config: u8,
    pub control: u8,
    pub data: u8,
    /// Alternate setting of the data interface that has the two bulk endpoints.
    pub alt: u8,
    pub bulk_in: End,
    pub bulk_out: End,
    /// Interrupt endpoint of the control interface `(address, packet size, interval)`.
    pub notify: Option<(u8, u16, u8)>,
    /// Index of the string that holds the address (12 hexadecimal digits); 0 for RNDIS, which is asked.
    pub mac_string: u8,
    /// The function speaks RNDIS (see `rndis`) instead of CDC-ECM.
    pub rndis: bool,
    /// The function is CDC-NCM (subclass 0x0D): frames travel in NTB16 transfer blocks.
    pub ncm: bool,
}

/// What the walk through a configuration has seen so far.
#[derive(Default)]
struct Walk {
    rndis: bool,
    ncm: bool,
    control: Option<u8>,
    data: Option<u8>,
    mac_string: u8,
    notify: Option<(u8, u16, u8)>,
    /// `(alternate setting, bulk in, bulk out)` of the data interface, the first complete one.
    pair: Option<(u8, End, End)>,
    /// The interface the walk is in: `(number, alternate setting, class, subclass)`.
    at: (u8, u8, u8, u8),
    cur_in: Option<End>,
    cur_out: Option<End>,
}

impl Walk {
    fn in_control(&self) -> bool {
        self.control == Some(self.at.0) && self.at.2 != 0x0a
    }

    fn in_data(&self) -> bool {
        let wanted = self.data.or(self.control.map(|c| c.wrapping_add(1)));
        self.at.2 == 0x0a && wanted == Some(self.at.0)
    }

    fn interface(&mut self, d: &[u8]) {
        self.at = (d[2], d[3], d[5], d[6]);
        (self.cur_in, self.cur_out) = (None, None);
        let control = if self.rndis {
            // RNDIS as Microsoft, Android tethering and the "wireless" class name it
            matches!(
                (d[5], d[6], d[7]),
                (2, 2, 0xff) | (0xe0, 1, 3) | (0xef, 4, 1)
            )
        } else {
            d[5] == 2 && (d[6] == 6 || d[6] == ultar_usbnetz::ncm::UNTERKLASSE)
        };
        if self.control.is_none() && control {
            self.control = Some(d[2]);
            self.ncm = !self.rndis && d[6] == ultar_usbnetz::ncm::UNTERKLASSE;
        }
    }

    fn functional(&mut self, d: &[u8]) {
        if !self.in_control() {
            return;
        }
        match d[2] {
            // union: the data interface that belongs to this control interface
            6 if d.len() >= 5 && d[3] == self.at.0 => self.data = Some(d[4]),
            // Ethernet networking: the string with the address
            0x0f if d.len() >= 4 => self.mac_string = d[3],
            _ => {}
        }
    }

    fn endpoint(&mut self, d: &[u8]) {
        let (addr, kind) = (d[2], d[3] & 3);
        let packet = u16::from_le_bytes([d[4], d[5]]) & 0x7ff;
        if addr & 0xf == 0 || packet == 0 {
            return;
        }
        if self.in_control() && kind == 3 && addr & 0x80 != 0 && self.notify.is_none() {
            self.notify = Some((addr, packet.min(64), d[6]));
        }
        if !self.in_data() || kind != 2 || self.pair.is_some() {
            return;
        }
        if addr & 0x80 != 0 {
            self.cur_in.get_or_insert((addr, packet.min(1024)));
        } else {
            self.cur_out.get_or_insert((addr, packet.min(1024)));
        }
        if let (Some(i), Some(o)) = (self.cur_in, self.cur_out) {
            self.pair = Some((self.at.1, i, o));
        }
    }
}

/// The CDC-ECM function of the configuration descriptor `cd`, if it has a complete one.
pub fn find(cd: &[u8]) -> Option<Function> {
    walk(cd, false)
}

/// The RNDIS function of the configuration descriptor `cd`, if it has a complete one.
pub fn find_rndis(cd: &[u8]) -> Option<Function> {
    walk(cd, true)
}

/// The network function of `cd` this driver would use: the standard class, or RNDIS first if
/// `rndis_first` says so.
pub fn function(cd: &[u8], rndis_first: bool) -> Option<Function> {
    if rndis_first {
        find_rndis(cd).or_else(|| find(cd))
    } else {
        find(cd).or_else(|| find_rndis(cd))
    }
}

/// Which of a device's configurations to use: the first one with the preferred kind of network
/// function, else the first with the other kind, else the first.
pub fn choose(configs: &[Vec<u8>], rndis_first: bool) -> usize {
    let has = |rndis: bool| configs.iter().position(|cd| walk(cd, rndis).is_some());
    has(rndis_first).or_else(|| has(!rndis_first)).unwrap_or(0)
}

fn walk(cd: &[u8], rndis: bool) -> Option<Function> {
    let config = *cd.get(5).filter(|_| cd.get(1) == Some(&2))?;
    let mut w = Walk {
        rndis,
        ..Walk::default()
    };
    let mut o = 0;
    while let Some(&[len, kind]) = cd.get(o..o + 2).and_then(|h| <&[u8; 2]>::try_from(h).ok()) {
        let l = len as usize;
        let d = cd.get(o..o + l).filter(|_| l >= 2)?;
        match kind {
            4 if l >= 9 => w.interface(d),
            0x24 if l >= 3 => w.functional(d),
            5 if l >= 7 => w.endpoint(d),
            _ => {}
        }
        o += l;
    }
    let (alt, bulk_in, bulk_out) = w.pair?;
    Some(Function {
        config,
        control: w.control?,
        data: w.data.unwrap_or(w.control?.wrapping_add(1)),
        alt,
        bulk_in,
        bulk_out,
        notify: w.notify,
        mac_string: Some(w.mac_string).filter(|i| rndis || *i != 0)?,
        rndis,
        ncm: w.ncm,
    })
}

/// The address in a string descriptor: 12 hexadecimal digits in UTF-16. A group address or all
/// zeroes is nobody's own address.
pub fn mac(string: &[u8]) -> Option<[u8; 6]> {
    let len = (*string.first()? as usize).min(string.len());
    if string.get(1) != Some(&3) || len != 26 {
        return None;
    }
    let mut digits = [0u8; 12];
    for (i, c) in string[2..26].chunks_exact(2).enumerate() {
        digits[i] = char::from_u32(u16::from_le_bytes([c[0], c[1]]) as u32)?.to_digit(16)? as u8;
    }
    let mut out = [0u8; 6];
    for (i, b) in out.iter_mut().enumerate() {
        *b = digits[i * 2] << 4 | digits[i * 2 + 1];
    }
    (out[0] & 1 == 0 && out != [0; 6]).then_some(out)
}

/// What the adapter says on its interrupt endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The cable (or the other side) is there or gone.
    Link(bool),
    /// Speed towards the host in Mbit/s.
    Speed(u32),
}

/// A notification of the control interface `control`; anything else is ignored.
pub fn notice(control: u8, b: &[u8]) -> Option<Notice> {
    if b.len() < 8 || b[0] != 0xa1 || u16::from_le_bytes([b[4], b[5]]) != control as u16 {
        return None;
    }
    match b[1] {
        0x00 => Some(Notice::Link(u16::from_le_bytes([b[2], b[3]]) != 0)),
        0x2a if b.len() >= 16 => {
            let down = u32::from_le_bytes([b[8], b[9], b[10], b[11]]);
            Some(Notice::Speed(down / 1_000_000))
        }
        _ => None,
    }
}

/// Bytes sent for a frame of `len` bytes: one more if it would end on a packet boundary, so that
/// the adapter sees the end of the frame (what Linux' `cdc_ether` does).
pub fn sent_len(len: usize, packet: u16) -> usize {
    if packet != 0 && len.is_multiple_of(packet as usize) {
        len + 1
    } else {
        len
    }
}

/// Upper bound of the link speed by the speed of the USB port (xHCI speed id), in Mbit/s.
pub fn port_mbit(speed: u32) -> u32 {
    match speed {
        1 => 12,
        2 => 1,
        3 => 480,
        4 => 5000,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// QEMU's `usb-net`, configuration 2 (CDC Ethernet), shortened to what matters.
    fn config() -> Vec<u8> {
        let mut c = vec![9, 2, 80, 0, 2, 2, 0, 0xc0, 0x32];
        c.extend([9, 4, 0, 0, 1, 2, 6, 0, 0]);
        c.extend([5, 0x24, 0, 0x10, 1]);
        c.extend([5, 0x24, 6, 0, 1]);
        c.extend([13, 0x24, 0x0f, 5, 0, 0, 0, 0, 0xea, 5, 0, 0, 0]);
        c.extend([7, 5, 0x81, 3, 16, 0, 9]);
        c.extend([9, 4, 1, 0, 0, 0x0a, 0, 0, 0]);
        c.extend([9, 4, 1, 1, 2, 0x0a, 0, 0, 0]);
        c.extend([7, 5, 0x82, 2, 0x40, 0, 0]);
        c.extend([7, 5, 0x02, 2, 0x40, 0, 0]);
        c
    }

    #[test]
    fn function_is_found_with_its_alternate_setting() {
        let e = find(&config()).expect("ecm");
        assert_eq!((e.config, e.control, e.data, e.alt), (2, 0, 1, 1));
        assert_eq!((e.bulk_in, e.bulk_out), ((0x82, 64), (0x02, 64)));
        assert_eq!((e.notify, e.mac_string), (Some((0x81, 16, 9)), 5));
    }

    #[test]
    fn an_ncm_function_is_found_like_ecm_and_marked() {
        let mut c = config();
        // gegenprobe: the ECM function is not NCM
        assert!(!find(&c).unwrap().ncm);
        c[15] = 0x0d;
        let n = find(&c).expect("ncm");
        assert!(n.ncm && !n.rndis);
        assert_eq!((n.control, n.data, n.alt, n.mac_string), (0, 1, 1, 5));
        assert_eq!(find_rndis(&c), None);
    }

    #[test]
    fn incomplete_or_cut_descriptors_give_nothing() {
        let c = config();
        for cut in 0..c.len() - 1 {
            assert_eq!(find(&c[..cut]), None, "cut at {cut}");
        }
        // an RNDIS control interface (02/02/ff) is not this class
        let mut r = c.clone();
        r[15] = 2;
        assert_eq!(find(&r), None);
        r[16] = 0xff;
        let f = find_rndis(&r).expect("rndis");
        assert_eq!((f.rndis, f.control, f.data, f.alt), (true, 0, 1, 1));
        assert_eq!(find_rndis(&c), None);
        // a device with both (QEMU's adapter): the standard class unless RNDIS is asked for
        let both = [r.clone(), c.clone()];
        assert_eq!((choose(&both, false), choose(&both, true)), (1, 0));
        assert_eq!(choose(&[r.clone()], false), 0);
        assert_eq!(choose(&[vec![9, 2], c.clone()], true), 1);
        assert_eq!(choose(&[vec![9, 2]], true), 0);
        assert!(function(&r, false).is_some_and(|f| f.rndis));
        // no address string
        let mut m = c.clone();
        m[31] = 0;
        assert_eq!(find(&m), None);
        // a length of zero must not hang the walk
        let mut z = c;
        z[9] = 0;
        assert_eq!(find(&z), None);
    }

    fn string(text: &str) -> Vec<u8> {
        let mut s = vec![(2 + text.len() * 2) as u8, 3];
        s.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        s
    }

    #[test]
    fn address_is_twelve_digits_of_a_single_station() {
        assert_eq!(
            mac(&string("405400123456")),
            Some([0x40, 0x54, 0, 0x12, 0x34, 0x56])
        );
        assert_eq!(mac(&string("40540012345")), None);
        assert_eq!(mac(&string("40540012345g")), None);
        assert_eq!(mac(&string("010000000000")), None);
        assert_eq!(mac(&string("000000000000")), None);
        assert_eq!(mac(&[26, 3, 0x34]), None);
    }

    #[test]
    fn notices_and_lengths() {
        let up = [0xa1, 0, 1, 0, 0, 0, 0, 0];
        assert_eq!(notice(0, &up), Some(Notice::Link(true)));
        assert_eq!(notice(1, &up), None);
        assert_eq!(notice(0, &up[..7]), None);
        let mut speed = vec![0xa1, 0x2a, 0, 0, 0, 0, 8, 0];
        speed.extend(100_000_000u32.to_le_bytes());
        speed.extend(100_000_000u32.to_le_bytes());
        assert_eq!(notice(0, &speed), Some(Notice::Speed(100)));
        assert_eq!(notice(0, &speed[..12]), None);
        assert_eq!(
            (sent_len(64, 64), sent_len(65, 64), sent_len(60, 0)),
            (65, 65, 60)
        );
        assert_eq!((port_mbit(1), port_mbit(3), port_mbit(9)), (12, 480, 0));
    }
}
