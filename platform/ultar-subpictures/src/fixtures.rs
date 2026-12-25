//! Picture subtitles made in memory as a Blu-ray and a DVD have them: small pictures of up to
//! four colours, packed in runs, in a `.sup` file, in a `.sub` with its `.idx`, or bare as in a
//! Matroska block.

/// A picture of colour numbers (0–3), row by row.
#[derive(Debug, Clone)]
pub struct Spots {
    pub width: u16,
    pub height: u16,
    pub colours: Vec<u8>,
}

impl Spots {
    /// A frame of colour 2 around a field that is 1 in its first half and 3 in the second.
    pub fn framed(width: u16, height: u16) -> Spots {
        let colour = |x, y| match () {
            () if x == 0 || y == 0 || x + 1 == width || y + 1 == height => 2,
            () if x < width / 2 => 1,
            () => 3,
        };
        let rows = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        Spots {
            width,
            height,
            colours: rows.map(|(x, y)| colour(x, y)).collect(),
        }
    }

    /// The runs of each row: how many pixels, which colour.
    fn runs(&self) -> Vec<Vec<(usize, u8)>> {
        let rows = self.colours.chunks(usize::from(self.width.max(1)));
        rows.map(|row| {
            let mut runs: Vec<(usize, u8)> = Vec::new();
            for colour in row {
                match runs.last_mut() {
                    Some((n, last)) if last == colour && *n < 255 => *n += 1,
                    _ => runs.push((1, *colour)),
                }
            }
            runs
        })
        .collect()
    }
}

/// One piece of a Blu-ray's display set: its type and its content.
pub type Piece = (u8, Vec<u8>);

/// Brightness, red and blue difference and opacity of the colours 1, 2 and 3 of [`blu_ray`]: white,
/// black, half a red.
const COLOURS: [[u8; 4]; 3] = [
    [235, 128, 128, 255],
    [16, 128, 128, 255],
    [63, 240, 102, 128],
];

/// A display set on a film of `canvas`: the picture with its place, or nothing (the screen is
/// cleared).
pub fn blu_ray(canvas: (u16, u16), shown: Option<(&Spots, (u16, u16))>) -> Vec<Piece> {
    let words = |words: &[u16]| -> Vec<u8> { words.iter().flat_map(|w| w.to_be_bytes()).collect() };
    let mut composition = words(&[canvas.0, canvas.1]);
    let state = if shown.is_some() { 0x80 } else { 0 };
    composition.extend([0x10, 0, 1, state, 0, 0, u8::from(shown.is_some())]);
    let Some((spots, at)) = shown else {
        return vec![(0x16, composition), (0x80, Vec::new())];
    };
    composition.extend([0, 0, 0, 0]);
    composition.extend(words(&[at.0, at.1]));
    let mut palette = vec![0, 0];
    for (i, colour) in COLOURS.iter().enumerate() {
        palette.push(i as u8 + 1);
        palette.extend(colour);
    }
    let mut runs = Vec::new();
    for row in spots.runs() {
        for (n, colour) in row {
            let long = n as u8;
            match (n, colour) {
                (1, 1..) => runs.push(colour),
                (_, 0) if n < 64 => runs.extend([0, long]),
                (_, 0) => runs.extend([0, 0x40, long]),
                _ if n < 64 => runs.extend([0, 0x80 | long, colour]),
                _ => runs.extend([0, 0xC0, long, colour]),
            }
        }
        runs.extend([0, 0]);
    }
    // in two pieces, as a longer object comes
    let half = runs.len() / 2;
    let long = (runs.len() as u32 + 4).to_be_bytes();
    let mut first = vec![0, 0, 0, 0x80, long[1], long[2], long[3]];
    first.extend(words(&[spots.width, spots.height]));
    first.extend(&runs[..half]);
    let mut second = vec![0, 0, 0, 0x40];
    second.extend(&runs[half..]);
    vec![
        (0x16, composition),
        (0x14, palette),
        (0x15, first),
        (0x15, second),
        (0x80, Vec::new()),
    ]
}

/// A display set as a Matroska block has it.
pub fn bare(set: &[Piece]) -> Vec<u8> {
    let mut out = Vec::new();
    for (kind, content) in set {
        out.push(*kind);
        out.extend((content.len() as u16).to_be_bytes());
        out.extend(content);
    }
    out
}

/// A `.sup` file of display sets, each with its time in milliseconds.
pub fn sup(sets: &[(u32, Vec<Piece>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (millis, set) in sets {
        for piece in set {
            out.extend(b"PG");
            out.extend((millis * 90).to_be_bytes());
            out.extend([0; 4]);
            out.extend(bare(std::slice::from_ref(piece)));
        }
    }
    out
}

/// A line of a DVD: its picture at a place, shown until `stop` (steps of 1024/90 000 s).
pub fn dvd(spots: &Spots, at: (u16, u16), stop: Option<u16>) -> Vec<u8> {
    let mut out = vec![0; 4];
    let mut rows = [0u16; 2];
    let runs = spots.runs();
    for (field, begin) in rows.iter_mut().enumerate() {
        *begin = out.len() as u16;
        for row in runs.iter().skip(field).step_by(2) {
            let mut nibbles = Vec::new();
            for (n, colour) in row {
                let run = (*n as u16) << 2 | u16::from(*colour);
                let long = [16, 64, 256].iter().filter(|most| run >= **most).count();
                nibbles.extend((0..=long).rev().map(|i| (run >> (i * 4) & 15) as u8));
            }
            nibbles.resize(nibbles.len().next_multiple_of(2), 0);
            out.extend(nibbles.chunks(2).map(|n| n[0] << 4 | n[1]));
        }
    }
    let commands = out.len() as u16;
    out[2..4].copy_from_slice(&commands.to_be_bytes());
    let pair = |from: u16, long: u16| {
        let to = from + long - 1;
        [(from >> 4) as u8, (from << 4 | to >> 8) as u8, to as u8]
    };
    let second = commands + 24;
    out.extend([0, 0]);
    out.extend(if stop.is_some() { second } else { commands }.to_be_bytes());
    // the colours 0–3 are those of the film's palette, the ground is clear
    out.extend([3, 0x32, 0x10, 4, 0xFF, 0xF0, 5]);
    out.extend(pair(at.0, spots.width));
    out.extend(pair(at.1, spots.height));
    out.push(6);
    out.extend(rows.iter().flat_map(|r| r.to_be_bytes()));
    out.extend([1, 0xFF]);
    if let Some(stop) = stop {
        out.extend(stop.to_be_bytes());
        out.extend(second.to_be_bytes());
        out.extend([2, 0xFF]);
    }
    let size = (out.len() as u16).to_be_bytes();
    out[..2].copy_from_slice(&size);
    out
}

/// A `.sub` file: lines with the number of their language and their time in milliseconds, in packs
/// of 2048 bytes; and where each line begins.
pub fn sub(lines: &[(u8, u32, Vec<u8>)]) -> (Vec<u8>, Vec<u64>) {
    let (mut out, mut places) = (Vec::new(), Vec::new());
    for (number, millis, line) in lines {
        places.push(out.len() as u64);
        let pts = u64::from(*millis) * 90;
        let time = [
            0x21 | (pts >> 29 & 0x0E) as u8,
            (pts >> 22) as u8,
            1 | (pts >> 14 & 0xFE) as u8,
            (pts >> 7) as u8,
            1 | (pts << 1 & 0xFE) as u8,
        ];
        for (i, part) in line.chunks(2000).enumerate() {
            let time: &[u8] = if i == 0 { &time } else { &[] };
            out.extend([0, 0, 1, 0xBA, 0x44, 0, 4, 0, 4, 1, 0, 0, 3, 0xF8]);
            out.extend([0, 0, 1, 0xBD]);
            out.extend((3 + time.len() as u16 + 1 + part.len() as u16).to_be_bytes());
            out.extend([0x81, if i == 0 { 0x80 } else { 0 }, time.len() as u8]);
            out.extend(time);
            out.push(0x20 + number);
            out.extend(part);
            // what is left of the pack
            let space = out.len().next_multiple_of(2048) - out.len();
            if let Some(fill) = space.checked_sub(6) {
                out.extend([0, 0, 1, 0xBE]);
                out.extend((fill as u16).to_be_bytes());
                out.extend(vec![0xFF; fill]);
            }
        }
    }
    (out, places)
}

/// A language of an `.idx`: its name, its number and its lines (milliseconds, place).
pub type Language<'a> = (&'a str, u8, &'a [(u32, u64)]);

/// The `.idx` of such a file: size, colours (white, black, red as 1, 2 and 3) and its languages.
pub fn idx(size: (u16, u16), languages: &[Language]) -> String {
    let mut out = String::from("# VobSub index file, v7 (do not modify this line!)\n");
    out.push_str(&format!("size: {}x{}\n", size.0, size.1));
    out.push_str("palette: 000000, ffffff, 000000, ff0000\n");
    for (name, number, lines) in languages {
        out.push_str(&format!("\nid: {name}, index: {number}\n"));
        for (at, place) in *lines {
            let (s, ms) = (at / 1000, at % 1000);
            let clock = format!("{:02}:{:02}:{:02}:{ms:03}", s / 3600, s / 60 % 60, s % 60);
            out.push_str(&format!("timestamp: {clock}, filepos: {place:09x}\n"));
        }
    }
    out
}
