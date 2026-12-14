//! ggml-Quantisierungsformate: Blockgroessen und Dequantisierung auf dem Prozessor (Referenz).
//! Die Grafik-Kerne (shaders/) muessen bitgenau dieselbe Auslegung verwenden.

use half::{bf16, f16};

pub const QK_K: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GgmlType {
    F32,
    F16,
    Q4_0,
    Q4_1,
    Q5_0,
    Q5_1,
    Q8_0,
    Q2K,
    Q3K,
    Q4K,
    Q5K,
    Q6K,
    BF16,
    /// IQ4_NL: 32er-Bloecke, f16-Skala, 4-Bit-Indizes in eine feste Wertetabelle (Qwen4-Einbettungen)
    IQ4NL,
}

impl GgmlType {
    pub fn from_u32(v: u32) -> Option<Self> {
        Some(match v {
            0 => Self::F32,
            1 => Self::F16,
            2 => Self::Q4_0,
            3 => Self::Q4_1,
            6 => Self::Q5_0,
            7 => Self::Q5_1,
            8 => Self::Q8_0,
            10 => Self::Q2K,
            11 => Self::Q3K,
            12 => Self::Q4K,
            13 => Self::Q5K,
            14 => Self::Q6K,
            20 => Self::IQ4NL,
            30 => Self::BF16,
            _ => return None,
        })
    }
    pub fn id(self) -> u32 {
        match self {
            Self::F32 => 0,
            Self::F16 => 1,
            Self::Q4_0 => 2,
            Self::Q4_1 => 3,
            Self::Q5_0 => 6,
            Self::Q5_1 => 7,
            Self::Q8_0 => 8,
            Self::Q2K => 10,
            Self::Q3K => 11,
            Self::Q4K => 12,
            Self::Q5K => 13,
            Self::Q6K => 14,
            Self::IQ4NL => 20,
            Self::BF16 => 30,
        }
    }
    /// (Elemente je Block, Bytes je Block)
    pub fn block(self) -> (usize, usize) {
        match self {
            Self::F32 => (1, 4),
            Self::F16 | Self::BF16 => (1, 2),
            Self::Q4_0 => (32, 18),
            Self::Q4_1 => (32, 20),
            Self::Q5_0 => (32, 22),
            Self::Q5_1 => (32, 24),
            Self::Q8_0 => (32, 34),
            Self::Q2K => (QK_K, 84),
            Self::Q3K => (QK_K, 110),
            Self::Q4K => (QK_K, 144),
            Self::Q5K => (QK_K, 176),
            Self::Q6K => (QK_K, 210),
            Self::IQ4NL => (32, 18),
        }
    }
    pub fn row_bytes(self, n: usize) -> usize {
        let (be, bb) = self.block();
        assert!(
            n.is_multiple_of(be),
            "Zeilenlaenge {n} kein Vielfaches von {be} ({self:?})"
        );
        n / be * bb
    }
    /// Bits je Gewicht (fuer Bandbreitenrechnung)
    pub fn bpw(self) -> f64 {
        let (be, bb) = self.block();
        bb as f64 * 8.0 / be as f64
    }
}

#[inline]
fn h(b: &[u8], i: usize) -> f32 {
    f16::from_le_bytes([b[i], b[i + 1]]).to_f32()
}

#[inline]
fn scale_min_k4(j: usize, q: &[u8]) -> (u8, u8) {
    if j < 4 {
        (q[j] & 63, q[j + 4] & 63)
    } else {
        (
            (q[j + 4] & 0xF) | ((q[j - 4] >> 6) << 4),
            (q[j + 4] >> 4) | ((q[j] >> 6) << 4),
        )
    }
}

impl GgmlType {
    /// Ob [`dequant_row`] dieses Format kennt (Pruefung beim Laden: `ModelDesc::from_gguf`)
    pub fn can_dequant(self) -> bool {
        matches!(
            self,
            Self::F32
                | Self::F16
                | Self::BF16
                | Self::Q8_0
                | Self::Q4K
                | Self::Q5K
                | Self::Q6K
                | Self::IQ4NL
        )
    }
}

/// Dequantisiert eine Zeile `src` (n Elemente) nach `dst`.
///
/// Formate ohne Dequantisierung ([`GgmlType::can_dequant`] falsch) lehnt schon das Laden des Modells
/// ab (`ModelDesc::from_gguf`); kommt trotzdem eines an, wird `dst` mit NaN gefuellt statt abzubrechen.
pub fn dequant_row(ty: GgmlType, src: &[u8], dst: &mut [f32]) {
    match ty {
        GgmlType::F32 => {
            for (d, c) in dst.iter_mut().zip(src.chunks_exact(4)) {
                *d = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
            }
        }
        GgmlType::F16 => {
            for (i, d) in dst.iter_mut().enumerate() {
                *d = h(src, i * 2);
            }
        }
        GgmlType::BF16 => {
            for (i, d) in dst.iter_mut().enumerate() {
                *d = bf16::from_le_bytes([src[i * 2], src[i * 2 + 1]]).to_f32();
            }
        }
        GgmlType::Q8_0 => deq_q8_0(src, dst),
        GgmlType::Q4K => deq_q4k(src, dst),
        GgmlType::Q5K => deq_q5k(src, dst),
        GgmlType::Q6K => deq_q6k(src, dst),
        GgmlType::IQ4NL => deq_iq4nl(src, dst),
        _ => dst.fill(f32::NAN),
    }
}

/// Wertetabelle von IQ4_NL (ggml `kvalues_iq4nl`)
const KVALUES_IQ4NL: [i8; 16] = [
    -127, -104, -83, -65, -49, -35, -22, -10, 1, 13, 25, 38, 53, 69, 89, 113,
];

/// IQ4_NL: je Block d (f16) und 16 Bytes; untere Haelfte = Elemente 0..16, obere = 16..32
fn deq_iq4nl(src: &[u8], dst: &mut [f32]) {
    for (bi, out) in dst.chunks_mut(32).enumerate() {
        let b = &src[bi * 18..bi * 18 + 18];
        let d = h(b, 0);
        for j in 0..16 {
            let x = b[2 + j];
            out[j] = d * KVALUES_IQ4NL[(x & 0xF) as usize] as f32;
            out[j + 16] = d * KVALUES_IQ4NL[(x >> 4) as usize] as f32;
        }
    }
}

fn deq_q8_0(src: &[u8], dst: &mut [f32]) {
    for (bi, out) in dst.chunks_mut(32).enumerate() {
        let b = &src[bi * 34..bi * 34 + 34];
        let d = h(b, 0);
        for (l, o) in out.iter_mut().enumerate() {
            *o = d * (b[2 + l] as i8) as f32;
        }
    }
}

fn deq_q4k(src: &[u8], dst: &mut [f32]) {
    for (bi, y) in dst.chunks_mut(QK_K).enumerate() {
        let b = &src[bi * 144..bi * 144 + 144];
        let d = h(b, 0);
        let dmin = h(b, 2);
        let sc = &b[4..16];
        let qs = &b[16..144];
        let mut is = 0;
        for j in 0..4 {
            let q = &qs[j * 32..j * 32 + 32];
            let (s1, m1) = scale_min_k4(is, sc);
            let (s2, m2) = scale_min_k4(is + 1, sc);
            let (d1, mm1) = (d * s1 as f32, dmin * m1 as f32);
            let (d2, mm2) = (d * s2 as f32, dmin * m2 as f32);
            for l in 0..32 {
                y[j * 64 + l] = d1 * (q[l] & 0xF) as f32 - mm1;
                y[j * 64 + 32 + l] = d2 * (q[l] >> 4) as f32 - mm2;
            }
            is += 2;
        }
    }
}

fn deq_q5k(src: &[u8], dst: &mut [f32]) {
    for (bi, y) in dst.chunks_mut(QK_K).enumerate() {
        let b = &src[bi * 176..bi * 176 + 176];
        let d = h(b, 0);
        let dmin = h(b, 2);
        let sc = &b[4..16];
        let qh = &b[16..48];
        let qs = &b[48..176];
        let mut is = 0;
        let (mut u1, mut u2) = (1u8, 2u8);
        for j in 0..4 {
            let ql = &qs[j * 32..j * 32 + 32];
            let (s1, m1) = scale_min_k4(is, sc);
            let (s2, m2) = scale_min_k4(is + 1, sc);
            let (d1, mm1) = (d * s1 as f32, dmin * m1 as f32);
            let (d2, mm2) = (d * s2 as f32, dmin * m2 as f32);
            for l in 0..32 {
                let hi1 = if qh[l] & u1 != 0 { 16 } else { 0 };
                let hi2 = if qh[l] & u2 != 0 { 16 } else { 0 };
                y[j * 64 + l] = d1 * ((ql[l] & 0xF) + hi1) as f32 - mm1;
                y[j * 64 + 32 + l] = d2 * ((ql[l] >> 4) + hi2) as f32 - mm2;
            }
            is += 2;
            u1 <<= 2;
            u2 <<= 2;
        }
    }
}

fn deq_q6k(src: &[u8], dst: &mut [f32]) {
    for (bi, y) in dst.chunks_mut(QK_K).enumerate() {
        let b = &src[bi * 210..bi * 210 + 210];
        let d = h(b, 208);
        for half in 0..2 {
            let ql = &b[half * 64..half * 64 + 64];
            let qh = &b[128 + half * 32..128 + half * 32 + 32];
            let sc = &b[192 + half * 8..192 + half * 8 + 8];
            let yy = &mut y[half * 128..half * 128 + 128];
            for l in 0..32 {
                let is = l / 16;
                let q1 = ((ql[l] & 0xF) | ((qh[l] & 3) << 4)) as i32 - 32;
                let q2 = ((ql[l + 32] & 0xF) | (((qh[l] >> 2) & 3) << 4)) as i32 - 32;
                let q3 = ((ql[l] >> 4) | (((qh[l] >> 4) & 3) << 4)) as i32 - 32;
                let q4 = ((ql[l + 32] >> 4) | (((qh[l] >> 6) & 3) << 4)) as i32 - 32;
                yy[l] = d * (sc[is] as i8) as f32 * q1 as f32;
                yy[l + 32] = d * (sc[is + 2] as i8) as f32 * q2 as f32;
                yy[l + 64] = d * (sc[is + 4] as i8) as f32 * q3 as f32;
                yy[l + 96] = d * (sc[is + 6] as i8) as f32 * q4 as f32;
            }
        }
    }
}

/// Skalarprodukt einer quantisierten Zeile mit x (Referenz, langsam aber genau).
pub fn dot_row(ty: GgmlType, row: &[u8], x: &[f32], scratch: &mut Vec<f32>) -> f32 {
    scratch.resize(x.len(), 0.0);
    dequant_row(ty, row, scratch);
    scratch.iter().zip(x).map(|(a, b)| a * b).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn q8_0_roundtrip() {
        let mut b = vec![0u8; 34];
        b[0..2].copy_from_slice(&f16::from_f32(0.5).to_le_bytes());
        for l in 0..32 {
            b[2 + l] = (l as i8 - 16) as u8;
        }
        let mut y = vec![0.0; 32];
        dequant_row(GgmlType::Q8_0, &b, &mut y);
        assert_eq!(y[0], -8.0);
        assert_eq!(y[31], 7.5);
    }

    #[test]
    fn row_bytes() {
        assert_eq!(GgmlType::Q4K.row_bytes(2048), 8 * 144);
        assert_eq!(GgmlType::Q6K.row_bytes(512), 2 * 210);
        assert_eq!(GgmlType::Q8_0.row_bytes(2048), 64 * 34);
    }
}
