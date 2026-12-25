//! Target `codes`: QR and bar codes in a camera picture (`platform/ultar-codes`; QR codes through
//! `rqrr`). Whoever holds something before the camera chooses the picture. The input is the width,
//! a mode and pixels: as they are, or – so that the fuzzer reaches the signs behind the edges –
//! runs of dark and light that go down the whole picture.

use ultar_codes::read;

/// Widest picture tried.
const WIDE: usize = 640;

/// One input through the reader.
pub fn run(data: &[u8]) {
    let [wide, mode, rest @ ..] = data else {
        return;
    };
    let w = (usize::from(*wide) * 4).clamp(1, WIDE);
    let picture: Vec<u8> = match mode % 2 {
        0 => rest[..rest.len() / w * w].to_vec(),
        _ => {
            let mut line: Vec<u8> = Vec::new();
            for (i, run) in rest.iter().enumerate() {
                let grey = if i % 2 == 0 { 220 } else { 30 };
                line.extend(std::iter::repeat_n(grey, usize::from(*run % 48)));
            }
            line.resize(w, 220);
            line.repeat(24)
        }
    };
    let h = picture.len() / w;
    if let Some(code) = read(&picture, w, h) {
        assert!(!code.text.is_empty() || code.kind == ultar_codes::Kind::Qr);
        let inside = |(x, y): (f32, f32)| x.is_finite() && y.is_finite();
        assert!(code.corners.into_iter().all(inside));
    }
    // a size that does not fit is refused, not read past the end
    assert_eq!(read(&picture, w, h + 1), None);
}

/// One code of each kind as runs (patterns made with reportlab), and a small grey picture.
pub fn seeds() -> Vec<Vec<u8>> {
    let runs = |pattern: &str| {
        let wide = |c: u8| match c {
            b'b' | b's' | b'i' => 2,
            b'B' | b'S' => 5,
            digit => (digit - b'0') * 2,
        };
        let mut seed = vec![160, 1, 30];
        seed.extend(pattern.bytes().map(wide));
        seed
    };
    vec![
        runs("11132111123111414113121122211111141114111411311214112221111"),
        runs("1111312141112312221111111411123114111312111"),
        runs("2112321122321311233311212411122141211242112331112"),
        runs("bSbsBsBsbiBsbsbSbsBibSBsbsBsbibsBsbSbsBibSbsBsBsb"),
        [vec![16, 0], (0..64 * 40).map(|i| (i % 251) as u8).collect()].concat(),
    ]
}
