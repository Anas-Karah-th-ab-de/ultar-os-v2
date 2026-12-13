//! Auswahl des nächsten Tokens aus den Logits für den Rechenkern `infer` (Temperatur > 0): Wiederholungsstrafe
//! über die letzten 64 Token, Top-k, Zulassung (Grammatik), Temperatur, Top-p, Min-p, Ziehen mit festem Startwert
//! – dieselbe Kette wie beim Rechenkern llama.cpp (`llama.rs`, `sample_loop`).

use std::collections::VecDeque;

use crate::engine::GenParams;

/// So viele letzte Token zählen für die Wiederholungsstrafe (wie llama.rs)
const PENALTY_LAST: usize = 64;

pub struct Sampler {
    temp: f32,
    top_k: usize,
    top_p: f32,
    min_p: f32,
    penalty: f32,
    rng: u64,
    recent: VecDeque<u32>,
}

impl Sampler {
    pub fn new(p: &GenParams) -> Self {
        Sampler {
            temp: p.temperature,
            top_k: p.top_k.max(1) as usize,
            top_p: p.top_p.clamp(0.01, 1.0),
            min_p: p.min_p.max(0.0),
            penalty: p.repeat_penalty,
            rng: (p.seed as u64) ^ 0x9E37_79B9_7F4A_7C15,
            recent: VecDeque::new(),
        }
    }

    pub fn accept(&mut self, t: u32) {
        if self.recent.len() == PENALTY_LAST {
            self.recent.pop_front();
        }
        self.recent.push_back(t);
    }

    fn next_f64(&mut self) -> f64 {
        // splitmix64
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Ein Token ziehen; nur `ok`-Token. `None`: keines zugelassen.
    pub fn choose(&mut self, logits: &[f32], ok: &dyn Fn(u32) -> bool) -> Option<u32> {
        let mut l: Vec<(u32, f32)> = top_n(logits, self.top_k.max(64), &|_| true);
        if self.penalty > 1.0 {
            for (t, v) in l.iter_mut() {
                if self.recent.contains(t) {
                    *v = if *v > 0.0 {
                        *v / self.penalty
                    } else {
                        *v * self.penalty
                    };
                }
            }
            l.sort_by(|a, b| b.1.total_cmp(&a.1));
        }
        l.truncate(self.top_k);
        l.retain(|(t, _)| ok(*t));
        if l.is_empty() {
            // unter den besten keines zugelassen: über alle suchen
            l = top_n(logits, self.top_k, ok);
        }
        if l.is_empty() {
            return None;
        }
        if self.temp <= 0.0 {
            return Some(l[0].0);
        }
        let mx = l[0].1;
        let mut p: Vec<(u32, f64)> = l
            .iter()
            .map(|&(t, v)| (t, (((v - mx) / self.temp) as f64).exp()))
            .collect();
        normalize(&mut p);
        // Top-p: kleinste Spitze mit Summe >= p (mindestens ein Token)
        let mut acc = 0.0;
        let mut keep = p.len();
        for (i, (_, q)) in p.iter().enumerate() {
            acc += q;
            if acc >= self.top_p as f64 {
                keep = i + 1;
                break;
            }
        }
        p.truncate(keep);
        if self.min_p > 0.0 {
            let lim = p[0].1 * self.min_p as f64;
            p.retain(|&(_, q)| q >= lim);
        }
        normalize(&mut p);
        let mut r = self.next_f64();
        for &(t, q) in &p {
            if r < q {
                return Some(t);
            }
            r -= q;
        }
        p.last().map(|&(t, _)| t)
    }
}

fn normalize(p: &mut [(u32, f64)]) {
    let s: f64 = p.iter().map(|x| x.1).sum();
    if s > 0.0 {
        for x in p.iter_mut() {
            x.1 /= s;
        }
    }
}

/// Die `n` größten zugelassenen Logits, absteigend (bei Gleichstand kleinerer Index zuerst)
pub fn top_n(logits: &[f32], n: usize, ok: &dyn Fn(u32) -> bool) -> Vec<(u32, f32)> {
    let mut v: Vec<(u32, f32)> = Vec::with_capacity(n + 1);
    // erst eine grobe Vorauswahl ohne Zulassung (billig), dann prüfen; reicht das nicht, alles prüfen
    let mut idx: Vec<u32> = (0..logits.len() as u32).collect();
    let pre = (n * 4).max(256).min(idx.len());
    if pre < idx.len() {
        idx.select_nth_unstable_by(pre, |&a, &b| cmp(logits, a, b));
    }
    let (head, tail) = idx.split_at_mut(pre);
    head.sort_unstable_by(|&a, &b| cmp(logits, a, b));
    for &t in head.iter() {
        if ok(t) {
            v.push((t, logits[t as usize]));
            if v.len() == n {
                return v;
            }
        }
    }
    tail.sort_unstable_by(|&a, &b| cmp(logits, a, b));
    for &t in tail.iter() {
        if ok(t) {
            v.push((t, logits[t as usize]));
            if v.len() == n {
                break;
            }
        }
    }
    v
}

fn cmp(l: &[f32], a: u32, b: u32) -> std::cmp::Ordering {
    l[b as usize].total_cmp(&l[a as usize]).then(a.cmp(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(temp: f32) -> GenParams {
        GenParams {
            temperature: temp,
            ..Default::default()
        }
    }

    #[test]
    fn top_n_beachtet_zulassung_und_reihenfolge() {
        let l: Vec<f32> = (0..1000).map(|i| ((i * 7919) % 1000) as f32).collect();
        let best = top_n(&l, 3, &|_| true);
        assert_eq!(
            best.iter().map(|x| x.1).collect::<Vec<_>>(),
            vec![999.0, 998.0, 997.0]
        );
        // zugelassen nur ein Token weit hinten: wird trotzdem gefunden
        let only = top_n(&l, 1, &|t| t == 5);
        assert_eq!(only, vec![(5, l[5])]);
        assert!(top_n(&l, 1, &|_| false).is_empty());
    }

    #[test]
    fn temperatur_null_ist_argmax_und_ziehen_ist_wiederholbar() {
        let l = vec![0.1, 3.0, 2.9, -1.0];
        assert_eq!(Sampler::new(&params(0.0)).choose(&l, &|_| true), Some(1));
        assert_eq!(Sampler::new(&params(0.0)).choose(&l, &|t| t != 1), Some(2));
        let a: Vec<u32> = {
            let mut s = Sampler::new(&params(1.0));
            (0..20).filter_map(|_| s.choose(&l, &|_| true)).collect()
        };
        let b: Vec<u32> = {
            let mut s = Sampler::new(&params(1.0));
            (0..20).filter_map(|_| s.choose(&l, &|_| true)).collect()
        };
        assert_eq!(a, b);
        assert!(
            a.iter().all(|&t| t == 1 || t == 2),
            "Top-p/Min-p schneiden die schwachen ab: {a:?}"
        );
        assert!(a.contains(&1) && a.contains(&2));
    }

    #[test]
    fn strafe_senkt_wiederholte_token() {
        let l = vec![2.0, 1.95];
        let mut s = Sampler::new(&GenParams {
            temperature: 0.0,
            repeat_penalty: 1.1,
            ..Default::default()
        });
        assert_eq!(s.choose(&l, &|_| true), Some(0));
        s.accept(0);
        assert_eq!(s.choose(&l, &|_| true), Some(1));
    }
}
