//! Pictures of codes as a camera sees them. The patterns come from another program
//! (`samples.txt`), not from the tables of the reader.
#![allow(dead_code)]

use ultar_codes::Kind;

/// A code: its kind, what it says, and its runs, dark first.
pub type Sample = (Kind, String, &'static str);

/// The samples of `samples.txt`.
pub fn samples() -> Vec<Sample> {
    let lines = include_str!("samples.txt").lines();
    let one = |line: &'static str| {
        let mut parts = line.split('|');
        let kind = match parts.next().unwrap() {
            "Ean13" => Kind::Ean13,
            "Ean8" => Kind::Ean8,
            "UpcA" => Kind::UpcA,
            "Code128" => Kind::Code128,
            "Code39" => Kind::Code39,
            other => panic!("{other}"),
        };
        let text = parts.next().unwrap().replace("\\t", "\t");
        (kind, text, parts.next().unwrap())
    };
    lines.filter(|l| !l.starts_with('#')).map(one).collect()
}

/// The runs of a pattern in modules.
pub fn runs(pattern: &str) -> Vec<f32> {
    let one = |c: char| match c {
        'b' | 's' => 1.0,
        'B' | 'S' => 2.5,
        'i' => 1.2,
        digit => digit.to_digit(10).unwrap() as f32,
    };
    pattern.chars().map(one).collect()
}

/// How the code is held and what the camera makes of it.
#[derive(Clone, Copy)]
pub struct Shot {
    pub w: usize,
    pub h: usize,
    /// Pixels of one module.
    pub module: f32,
    /// Height of the bars in pixels.
    pub high: f32,
    /// Turned by so many degrees.
    pub turned: f32,
    /// Pixels the picture is out of focus (half the width of the box).
    pub blur: usize,
    /// Uneven grey levels.
    pub noise: f32,
    /// The left edge gets this share of the light of the right one.
    pub shadow: f32,
    /// Dark runs are this many modules wider, light ones narrower.
    pub ink: f32,
    pub seed: u64,
}

pub const PLAIN: Shot = Shot {
    w: 640,
    h: 360,
    module: 3.0,
    high: 160.0,
    turned: 0.0,
    blur: 0,
    noise: 0.0,
    shadow: 1.0,
    ink: 0.0,
    seed: 1,
};

/// A small generator of numbers (xorshift): the same picture on every run.
pub struct Numbers(pub u64);

impl Numbers {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Between -1 and 1.
    pub fn around(&mut self) -> f32 {
        (self.next() % 2001) as f32 / 1000.0 - 1.0
    }
}

/// The code `pattern` in the middle of a light picture.
pub fn shot(pattern: &str, s: Shot) -> Vec<u8> {
    let runs = runs(pattern);
    let mut edges = vec![0.0];
    for (i, run) in runs.iter().enumerate() {
        let ink = if i.is_multiple_of(2) { s.ink } else { -s.ink };
        edges.push(edges[i] + (run + ink) * s.module);
    }
    let long = edges[edges.len() - 1];
    let (sin, cos) = s.turned.to_radians().sin_cos();
    let dark = |x: f32, y: f32| {
        let (x, y) = (x - s.w as f32 / 2.0, y - s.h as f32 / 2.0);
        let (along, up) = (x * cos + y * sin + long / 2.0, y * cos - x * sin);
        let run = edges.partition_point(|e| *e <= along);
        up.abs() < s.high / 2.0 && along >= 0.0 && along < long && run % 2 == 1
    };
    let mut paper = vec![0.0f32; s.w * s.h];
    for (i, p) in paper.iter_mut().enumerate() {
        let (x, y) = ((i % s.w) as f32, (i / s.w) as f32);
        // four by two points of a pixel: the edge of a bar lies between pixels
        let point = |n: &i32| {
            let (right, down) = ((n % 4) as f32 / 4.0, (n / 4) as f32 / 2.0);
            dark(x + right + 0.125, y + down + 0.25)
        };
        *p = 215.0 - (0..8).filter(point).count() as f32 * 23.0;
    }
    let mut numbers = Numbers(s.seed.max(1));
    let blurred = blur(&paper, s.w, s.h, s.blur);
    let one = |(i, p): (usize, &f32)| {
        let light = s.shadow + (1.0 - s.shadow) * (i % s.w) as f32 / s.w as f32;
        (p * light + numbers.around() * s.noise).clamp(0.0, 255.0) as u8
    };
    blurred.iter().enumerate().map(one).collect()
}

/// The mean of the pixels up to `by` away, along and across.
fn blur(of: &[f32], w: usize, h: usize, by: usize) -> Vec<f32> {
    if by == 0 {
        return of.to_vec();
    }
    let along = |from: &[f32], at: &dyn Fn(usize, usize) -> usize, i: usize, n: usize| {
        let (a, b) = (i.saturating_sub(by), (i + by).min(n - 1));
        (a..=b).map(|k| from[at(i, k)]).sum::<f32>() / (b - a + 1) as f32
    };
    let level: Vec<f32> = (0..w * h)
        .map(|p| along(of, &|_, k| p / w * w + k, p % w, w))
        .collect();
    (0..w * h)
        .map(|p| along(&level, &|_, k| k * w + p % w, p / w, h))
        .collect()
}

/// The picture upside down.
pub fn over(gray: &[u8]) -> Vec<u8> {
    gray.iter().rev().copied().collect()
}

/// The picture on its side; its width is the height of the old one.
pub fn side(gray: &[u8], w: usize, h: usize) -> Vec<u8> {
    let at = |i: usize| gray[(h - 1 - i % h) * w + i / h];
    (0..w * h).map(at).collect()
}
