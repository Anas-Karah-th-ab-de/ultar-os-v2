use super::*;
use crate::colour::{srgb_light, SRGB};

/// Writes a profile as calibration programs do (test data only).
#[derive(Clone, Default)]
pub(crate) struct Builder {
    tags: Vec<([u8; 4], Vec<u8>)>,
}

fn s15(v: f64) -> [u8; 4] {
    ((v * 65_536.0).round() as i32).to_be_bytes()
}

impl Builder {
    pub(crate) fn tag(mut self, name: &[u8; 4], data: Vec<u8>) -> Self {
        self.tags.retain(|(n, _)| n != name);
        self.tags.push((*name, data));
        self
    }

    fn without(mut self, name: &[u8; 4]) -> Self {
        self.tags.retain(|(n, _)| n != name);
        self
    }

    /// Three colours (columns of `m`).
    fn colours(self, m: &Matrix) -> Self {
        let xyz = |c: usize| {
            let mut t = b"XYZ \0\0\0\0".to_vec();
            (0..3).for_each(|r| t.extend(s15(m.0[r][c])));
            t
        };
        let (r, g, b) = (xyz(0), xyz(1), xyz(2));
        self.tag(b"rXYZ", r).tag(b"gXYZ", g).tag(b"bXYZ", b)
    }

    /// The same curve for the three channels.
    fn curves(self, t: Vec<u8>) -> Self {
        self.tag(b"rTRC", t.clone())
            .tag(b"gTRC", t.clone())
            .tag(b"bTRC", t)
    }

    pub(crate) fn build(&self) -> Vec<u8> {
        let mut out = vec![0u8; HEADER];
        out[8] = 4;
        out[12..16].copy_from_slice(b"mntr");
        out[16..20].copy_from_slice(b"RGB ");
        out[20..24].copy_from_slice(b"XYZ ");
        out[36..40].copy_from_slice(b"acsp");
        out.extend((self.tags.len() as u32).to_be_bytes());
        let mut at = HEADER + 4 + self.tags.len() * 12;
        for (name, data) in &self.tags {
            out.extend(name);
            out.extend((at as u32).to_be_bytes());
            out.extend((data.len() as u32).to_be_bytes());
            at += data.len();
        }
        self.tags.iter().for_each(|(_, data)| out.extend(data));
        let size = (out.len() as u32).to_be_bytes();
        out[..4].copy_from_slice(&size);
        out
    }
}

fn gamma(g: f64) -> Vec<u8> {
    let mut t = b"curv\0\0\0\0\0\0\0\x01".to_vec();
    t.extend(((g * 256.0) as u16).to_be_bytes());
    t
}

fn para(kind: u16, numbers: &[f64]) -> Vec<u8> {
    let mut t = b"para\0\0\0\0".to_vec();
    t.extend(kind.to_be_bytes());
    t.extend([0, 0]);
    numbers.iter().for_each(|n| t.extend(s15(*n)));
    t
}

fn text(name: &str) -> Vec<u8> {
    let mut t = b"desc\0\0\0\0".to_vec();
    t.extend((name.len() as u32 + 1).to_be_bytes());
    t.extend(name.as_bytes());
    t.push(0);
    t
}

/// A display that shows sRGB, gamma 2.2.
pub(crate) fn plain() -> Builder {
    let b = Builder::default().tag(b"desc", text("Test LCD"));
    b.colours(&SRGB).curves(gamma(2.2))
}

#[test]
fn a_matrix_profile_gives_colours_curves_and_name() {
    let p = read(&plain().build()).unwrap();
    assert_eq!(p.name, "Test LCD");
    for (a, b) in p.colours.0.iter().flatten().zip(SRGB.0.iter().flatten()) {
        assert!((a - b).abs() < 1e-4, "{a} {b}");
    }
    // 2.2 is stored as 563/256
    let want = 0.5f64.powf(563.0 / 256.0);
    assert!((p.curves[1].at(0.5) - want).abs() < 1e-4);
    assert_eq!(p.card, None);
}

#[test]
fn every_kind_of_curve_is_read() {
    let of = |t: Vec<u8>| tone(&t).expect("curve");
    assert!((of(b"curv\0\0\0\0\0\0\0\0".to_vec()).at(0.3) - 0.3).abs() < 1e-9);
    // a table of three points
    let mut table = b"curv\0\0\0\0\0\0\0\x03".to_vec();
    [0u16, 16_384, 65_535]
        .iter()
        .for_each(|v| table.extend(v.to_be_bytes()));
    assert!((of(table.clone()).at(0.25) - 0.125).abs() < 1e-4);
    // sRGB's own curve as formula 3, and the same with nothing added as formula 4
    let srgb = [2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.040_45];
    let more = [srgb[0], srgb[1], srgb[2], srgb[3], srgb[4], 0.0, 0.0];
    for c in [of(para(3, &srgb)), of(para(4, &more))] {
        for i in 0..=64 {
            let x = f64::from(i) / 64.0;
            assert!((c.at(x) - srgb_light(x)).abs() < 2e-4, "{x}");
        }
    }
    assert!((of(para(0, &[2.0])).at(0.5) - 0.25).abs() < 1e-4);
    assert!(of(para(1, &[1.0, 2.0, -1.0])).at(0.25).abs() < 1e-4);
    assert!((of(para(2, &[1.0, 1.0, -0.5, 0.25])).at(0.25) - 0.25).abs() < 1e-4);
    // what is none
    for bad in [
        para(5, &[1.0; 7]),
        para(0, &[0.0]),
        para(3, &[2.4, 1.0]),
        table[..15].to_vec(),
        b"text\0\0\0\0".to_vec(),
    ] {
        assert!(tone(&bad).is_none(), "{bad:?}");
    }
}

#[test]
fn the_card_curves_are_read_as_table_and_as_formula() {
    let mut table = b"vcgt\0\0\0\0\0\0\0\0\0\x03\0\x02\0\x02".to_vec();
    for top in [65_535u16, 60_000, 50_000] {
        table.extend(0u16.to_be_bytes());
        table.extend(top.to_be_bytes());
    }
    let p = read(&plain().tag(b"vcgt", table.clone()).build()).unwrap();
    let card = p.card.expect("card");
    assert!((card[0].at(1.0) - 1.0).abs() < 1e-9);
    assert!((card[2].at(1.0) - 50_000.0 / 65_535.0).abs() < 1e-9);
    let mut formula = b"vcgt\0\0\0\0\0\0\0\x01".to_vec();
    for _ in 0..3 {
        [1.0, 0.0, 0.9]
            .iter()
            .for_each(|v| formula.extend(s15(*v)));
    }
    let p = read(&plain().tag(b"vcgt", formula).build()).unwrap();
    assert!((p.card.unwrap()[1].at(1.0) - 0.9).abs() < 1e-4);
    // a damaged correction is left out; the profile stays good without it
    table.truncate(20);
    let p = read(&plain().tag(b"vcgt", table).build()).unwrap();
    assert_eq!(p.card, None);
}

#[test]
fn names_come_in_two_ways() {
    let mut t = b"mluc\0\0\0\0\0\0\0\x01\0\0\0\x0cdeDE".to_vec();
    let name = "Büro – Schirm";
    let units: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
    t.extend((units.len() as u32).to_be_bytes());
    t.extend(28u32.to_be_bytes());
    t.extend(&units);
    let p = read(&plain().tag(b"desc", t).build()).unwrap();
    assert_eq!(p.name, name);
    assert_eq!(read(&plain().without(b"desc").build()).unwrap().name, "");
}

#[test]
fn what_is_no_display_profile_is_refused() {
    let good = plain().build();
    assert_eq!(read(b""), Err(IccError::NoDisplayProfile));
    assert_eq!(read(b"PNG"), Err(IccError::NoDisplayProfile));
    for (at, word) in [(12, b"prtr"), (16, b"CMYK"), (20, b"Lab "), (36, b"xxxx")] {
        let mut p = good.clone();
        p[at..at + 4].copy_from_slice(word);
        assert_eq!(read(&p), Err(IccError::NoDisplayProfile), "{at}");
    }
    let tables = Builder::default().tag(b"A2B0", vec![0; 32]).build();
    assert_eq!(read(&tables), Err(IccError::TablesOnly));
    assert_eq!(read(&Builder::default().build()), Err(IccError::Broken));
    // colours whose sum is no white, colours on a line, a missing curve
    let mut dark = SRGB;
    dark.0[1][1] = 0.2;
    let line = Matrix([[0.3214; 3], [0.3333; 3], [0.275; 3]]);
    for m in [dark, line] {
        let p = plain().colours(&m).build();
        assert_eq!(read(&p), Err(IccError::Broken));
    }
    let p = plain().without(b"gTRC").build();
    assert_eq!(read(&p), Err(IccError::Broken));
    let mut big = good.clone();
    big.resize(MAX_PROFILE_BYTES + 1, 0);
    assert_eq!(read(&big), Err(IccError::NoDisplayProfile));
}

/// Cut off anywhere and with any byte changed: refused or read, never a stop.
#[test]
fn damaged_profiles_stop_nothing() {
    let good = plain().build();
    for end in 0..good.len() {
        assert!(read(&good[..end]).is_err(), "{end}");
    }
    let mut state = 0x2545_f491_4f6c_dd1du64;
    for _ in 0..20_000 {
        let mut p = good.clone();
        for _ in 0..3 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let at = (state >> 8) as usize % p.len();
            p[at] = state as u8;
        }
        if let Ok(p) = read(&p) {
            let _ = crate::colour::Shows::profile(p).map([1.0; 3]);
        }
    }
}
