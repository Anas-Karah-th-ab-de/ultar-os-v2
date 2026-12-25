//! Reading a display's identification data (EDID 1.x base block): who made
//! it, which product, which unit, its name and size. The bytes come from the
//! display over a cable and are treated as hostile: every field is checked,
//! anything unexpected gives `None` (the display then counts as one without
//! data and is told apart by its connector).

/// Length of the EDID base block.
pub const BLOCK: usize = 128;
const HEADER: [u8; 8] = [0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00];

/// What a display says about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct EdidInfo {
    /// Three capital letters (`DEL`, `BOE`).
    pub manufacturer: String,
    /// Product code.
    pub product: u16,
    /// Serial number from the base block (0 = none).
    pub serial: u32,
    /// Product name from the name descriptor (printable ASCII, ≤ 13 characters).
    pub name: String,
    /// Serial number text from the serial descriptor (printable ASCII, ≤ 13).
    pub serial_text: String,
    /// Image size in millimetres (from the centimetre fields; 0 = unknown).
    pub size_mm: (u32, u32),
    /// Its red, green, blue and white as (x, y) in 1/1024, when they make a triangle around a
    /// white (many displays fill the fields with nonsense).
    pub primaries: Option<[(u16, u16); 4]>,
    /// Its gamma × 100 (0 = not said).
    pub gamma_centi: u16,
    /// It takes HDR pictures with the PQ curve (SMPTE ST 2084; the CTA-861 extension says so).
    pub hdr_pq: bool,
}

fn manufacturer(b0: u8, b1: u8) -> Option<String> {
    let word = u16::from_be_bytes([b0, b1]);
    if word & 0x8000 != 0 {
        return None;
    }
    [(word >> 10) & 0x1f, (word >> 5) & 0x1f, word & 0x1f]
        .iter()
        .map(|&v| {
            (1..=26)
                .contains(&v)
                .then(|| char::from(b'A' + v as u8 - 1))
        })
        .collect()
}

/// Octets 25 to 34: two low bits of each coordinate, then the eight high ones.
fn primaries(block: &[u8]) -> Option<[(u16, u16); 4]> {
    let low = u16::from_be_bytes([block[25], block[26]]);
    let at = |i: usize| u16::from(block[27 + i]) << 2 | low >> (14 - 2 * i) & 3;
    let p: [(u16, u16); 4] = std::array::from_fn(|i| (at(2 * i), at(2 * i + 1)));
    let [r, g, b, w] = p.map(|(x, y)| (i64::from(x), i64::from(y)));
    // which side of the line from `a` to `b` the point `c` lies on
    let side = |a: (i64, i64), b: (i64, i64), c: (i64, i64)| {
        (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
    };
    let sound = p.iter().all(|p| p.1 > 0 && p.0 + p.1 <= 1024)
        && side(r, g, b) > 20_000
        && side(r, g, w) > 0
        && side(g, b, w) > 0
        && side(b, r, w) > 0;
    sound.then_some(p)
}

/// Whether the CTA-861 extension blocks name the PQ curve in an HDR static metadata block.
fn hdr_pq(bytes: &[u8]) -> bool {
    let sum = |b: &[u8]| b.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    let blocks = bytes.chunks_exact(BLOCK).skip(1);
    for b in blocks.filter(|b| b[0] == 0x02 && b[1] >= 3 && sum(b) == 0) {
        let end = usize::from(b[2]).min(BLOCK - 1);
        let mut at = 4;
        while at < end {
            let len = usize::from(b[at] & 0x1f);
            let data = b.get(at + 1..at + 1 + len).unwrap_or_default();
            // an "extended" block (7) of kind 6
            if b[at] >> 5 == 7 && data.first() == Some(&6) {
                return data.get(1).is_some_and(|curves| curves & 1 << 2 != 0);
            }
            at += 1 + len;
        }
    }
    false
}

fn descriptor_text(d: &[u8]) -> String {
    d.iter()
        .take_while(|&&b| b != 0x0a && b != 0)
        .filter(|b| b.is_ascii_graphic() || **b == b' ')
        .map(|&b| char::from(b))
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Parses an EDID base block (longer input: extension blocks are ignored).
/// `None` when the header, the checksum or the manufacturer is wrong.
pub fn parse(bytes: &[u8]) -> Option<EdidInfo> {
    let block = bytes.get(..BLOCK)?;
    if block[..8] != HEADER {
        return None;
    }
    if block.iter().fold(0u8, |sum, b| sum.wrapping_add(*b)) != 0 {
        return None;
    }
    let mut info = EdidInfo {
        manufacturer: manufacturer(block[8], block[9])?,
        product: u16::from_le_bytes([block[10], block[11]]),
        serial: u32::from_le_bytes([block[12], block[13], block[14], block[15]]),
        size_mm: (u32::from(block[21]) * 10, u32::from(block[22]) * 10),
        primaries: primaries(block),
        gamma_centi: match block[23] {
            0xff => 0,
            v => u16::from(v) + 100,
        },
        hdr_pq: hdr_pq(bytes),
        ..EdidInfo::default()
    };
    for start in [54usize, 72, 90, 108] {
        let d = &block[start..start + 18];
        if d[0] != 0 || d[1] != 0 || d[2] != 0 {
            continue; // a timing descriptor
        }
        match d[3] {
            0xfc => info.name = descriptor_text(&d[5..18]),
            0xff => info.serial_text = descriptor_text(&d[5..18]),
            _ => {}
        }
    }
    Some(info)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A valid block for "DEL" 0xa0c4 serial 0x01020304 named "DELL U2422H".
    pub fn sample() -> Vec<u8> {
        let mut b = vec![0u8; BLOCK];
        b[..8].copy_from_slice(&HEADER);
        // D=4 E=5 L=12 -> 00100 00101 01100
        let word: u16 = (4 << 10) | (5 << 5) | 12;
        b[8..10].copy_from_slice(&word.to_be_bytes());
        b[10..12].copy_from_slice(&0xa0c4u16.to_le_bytes());
        b[12..16].copy_from_slice(&0x0102_0304u32.to_le_bytes());
        b[21] = 53;
        b[22] = 30;
        b[54] = 0x01; // a timing descriptor
        b[72..77].copy_from_slice(&[0, 0, 0, 0xfc, 0]);
        b[77..90].copy_from_slice(b"DELL U2422H\n ");
        b[90..95].copy_from_slice(&[0, 0, 0, 0xff, 0]);
        b[95..108].copy_from_slice(b"7Z1XB\n       ");
        let sum = b[..127].iter().fold(0u8, |s, v| s.wrapping_add(*v));
        b[127] = 0u8.wrapping_sub(sum);
        b
    }

    #[test]
    fn a_real_looking_block_is_read() {
        let info = parse(&sample()).unwrap();
        assert_eq!(info.manufacturer, "DEL");
        assert_eq!(info.product, 0xa0c4);
        assert_eq!(info.serial, 0x0102_0304);
        assert_eq!(info.name, "DELL U2422H");
        assert_eq!(info.serial_text, "7Z1XB");
        assert_eq!(info.size_mm, (530, 300));
    }

    fn seal(block: &mut [u8]) {
        let sum = block[..127].iter().fold(0u8, |s, v| s.wrapping_add(*v));
        block[127] = 0u8.wrapping_sub(sum);
    }

    /// The chromaticity octets of an sRGB display (as its makers write them: 0.640/0.330,
    /// 0.300/0.600, 0.150/0.060, 0.313/0.329) and gamma 2.2.
    #[test]
    fn the_colours_of_the_display_are_read_and_nonsense_is_left_out() {
        let mut b = sample();
        assert_eq!(parse(&b).unwrap().primaries, None, "all zero");
        b[23] = 120;
        b[25..35].copy_from_slice(&[0xee, 0x91, 0xa3, 0x54, 0x4c, 0x99, 0x26, 0x0f, 0x50, 0x54]);
        seal(&mut b);
        let info = parse(&b).unwrap();
        assert_eq!(info.gamma_centi, 220);
        let srgb = [(655, 338), (307, 614), (154, 61), (320, 337)];
        assert_eq!(info.primaries, Some(srgb));
        // red and green swapped: no triangle the right way round
        b[27..29].copy_from_slice(&[0x4c, 0x99]);
        b[29..31].copy_from_slice(&[0xa3, 0x54]);
        seal(&mut b);
        assert_eq!(parse(&b).unwrap().primaries, None);
    }

    #[test]
    fn hdr_is_what_the_extension_says() {
        let mut cta = vec![0u8; BLOCK];
        // a video block of 2, then HDR static metadata: SDR, PQ, static type 1
        cta[..4].copy_from_slice(&[0x02, 3, 4 + 3 + 4, 0]);
        cta[4..7].copy_from_slice(&[2 << 5 | 2, 0x10, 0x1f]);
        cta[7..11].copy_from_slice(&[7 << 5 | 3, 6, 0b101, 1]);
        seal(&mut cta);
        let hdr = |cta: &[u8]| parse(&[sample(), cta.to_vec()].concat()).unwrap().hdr_pq;
        assert!(hdr(&cta) && !parse(&sample()).unwrap().hdr_pq);
        let mut sdr = cta.clone();
        sdr[9] = 0b1001; // SDR and HLG only
        seal(&mut sdr);
        assert!(!hdr(&sdr));
        cta[9] = 0b1101; // the checksum no longer fits
        assert!(!hdr(&cta));
        // a block that says it is longer than the extension
        let mut long = vec![0u8; BLOCK];
        long[..5].copy_from_slice(&[0x02, 3, 127, 0, 7 << 5 | 31]);
        long[5] = 6;
        seal(&mut long);
        assert!(!hdr(&long));
    }

    #[test]
    fn broken_blocks_are_refused() {
        let good = sample();
        assert!(parse(&good[..100]).is_none());
        let mut bad = good.clone();
        bad[0] = 1;
        assert!(parse(&bad).is_none());
        let mut bad = good.clone();
        bad[30] ^= 1;
        assert!(parse(&bad).is_none(), "checksum");
        let mut bad = good.clone();
        bad[8] = 0x80;
        bad[127] = bad[127].wrapping_sub(0x80 - good[8]);
        assert!(parse(&bad).is_none(), "reserved bit");
    }

    #[test]
    fn random_bytes_never_panic_and_names_stay_printable() {
        let mut x: u64 = 0x5eed_1234;
        for _ in 0..4000 {
            let mut b = sample();
            for _ in 0..6 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let at = (x % 127) as usize;
                b[at] = (x >> 20) as u8;
            }
            let sum = b[..127].iter().fold(0u8, |s, v| s.wrapping_add(*v));
            b[127] = 0u8.wrapping_sub(sum);
            if let Some(info) = parse(&b) {
                assert!(info.name.len() <= 13 && info.serial_text.len() <= 13);
                assert!(info.name.bytes().all(|c| c.is_ascii_graphic() || c == b' '));
                assert!(info.manufacturer.bytes().all(|c| c.is_ascii_uppercase()));
            }
        }
    }
}
