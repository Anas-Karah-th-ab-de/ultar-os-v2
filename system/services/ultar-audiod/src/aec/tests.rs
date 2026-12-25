//! What the canceller takes out: noise in synthetic rooms, and the sentences of the voice
//! service's fixtures (eSpeak NG) with pauses between them, two clocks, both sides talking,
//! a speaker that distorts and a card whose queue fills up.

use super::*;

/// Plain noise, repeatable.
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as f32 / (1u64 << 31) as f32) * 2.0 - 1.0
    }
}

/// Speech-like far end: noise with a steep spectrum (first-order low pass).
fn far_end(n: usize, seed: u64) -> Vec<f32> {
    let mut r = Noise(seed);
    let mut y = 0.0f32;
    (0..n)
        .map(|_| {
            y = 0.9 * y + 0.3 * r.next();
            y
        })
        .collect()
}

/// A room: 40 ms of delay, then 60 ms of a decaying tail; the echo is about 10 dB
/// weaker than the far end (the usual loudspeaker and microphone of a desk).
fn room(seed: u64) -> Vec<f32> {
    let mut r = Noise(seed);
    let mut h = vec![0.0f32; 640];
    for i in 0..960 {
        h.push(0.05 * r.next() * (-(i as f32) / 250.0).exp());
    }
    h
}

fn convolve(x: &[f32], h: &[f32]) -> Vec<f32> {
    (0..x.len())
        .map(|n| {
            h.iter()
                .enumerate()
                .take(n + 1)
                .map(|(k, hk)| hk * x[n - k])
                .sum()
        })
        .collect()
}

fn power(x: &[f32]) -> f32 {
    x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32
}

fn erle_db(echo: &[f32], residual: &[f32]) -> f32 {
    10.0 * (power(echo) / power(residual).max(1e-12)).log10()
}

#[test]
fn echo_is_cancelled_by_more_than_30_db() {
    let n = 16_000 * 6;
    let far = far_end(n, 7);
    let echo = convolve(&far, &room(3));
    let mut noise = Noise(11);
    let near: Vec<f32> = echo.iter().map(|e| e + 0.0005 * noise.next()).collect();
    let mut aec = Aec::new();
    let mut out = Vec::new();
    for (f, d) in far.chunks(160).zip(near.chunks(160)) {
        aec.process(f, d, &mut out);
    }
    let tail = out.len() - 16_000;
    let erle = erle_db(&echo[tail..out.len()], &out[tail..]);
    println!("ERLE after 5 s, speech-like far end: {erle:.1} dB");
    assert!(erle > 30.0, "ERLE {erle} dB");
    // it learned in the first seconds already
    let early = erle_db(&echo[16_000 * 2..16_000 * 3], &out[16_000 * 2..16_000 * 3]);
    println!("ERLE in second 3: {early:.1} dB");
    assert!(early > 15.0, "ERLE in second 3: {early} dB");
}

#[test]
fn the_person_on_this_side_is_heard_during_double_talk() {
    let n = 16_000 * 8;
    let far = far_end(n, 21);
    let echo = convolve(&far, &room(5));
    // converge first, then the near person speaks (a loud tone burst train)
    let voice: Vec<f32> = (0..n)
        .map(|i| {
            if i > 16_000 * 5 && (i / 2000) % 2 == 0 {
                0.6 * (2.0 * std::f32::consts::PI * 300.0 * i as f32 / 16_000.0).sin()
            } else {
                0.0
            }
        })
        .collect();
    let near: Vec<f32> = echo.iter().zip(&voice).map(|(e, v)| e + v).collect();
    let mut aec = Aec::new();
    let mut out = Vec::new();
    for (f, d) in far.chunks(160).zip(near.chunks(160)) {
        aec.process(f, d, &mut out);
    }
    // what comes out is the voice, with the echo far below it
    let from = 16_000 * 6;
    let to = out.len();
    let gaps: Vec<usize> = (from..to).filter(|i| voice[*i] == 0.0).collect();
    let g_echo: Vec<f32> = gaps.iter().map(|&i| echo[i]).collect();
    let g_out: Vec<f32> = gaps.iter().map(|&i| out[i]).collect();
    let gap_erle = erle_db(&g_echo, &g_out);
    println!("echo removed in the pauses of the near talker: {gap_erle:.1} dB");
    assert!(gap_erle > 15.0, "pauses only {gap_erle} dB");
    let err: Vec<f32> = (from..to).map(|i| out[i] - voice[i]).collect();
    let ser = 10.0 * (power(&voice[from..to]) / power(&err)).log10();
    println!("near speech over what is left, during double talk: {ser:.1} dB");
    assert!(ser > 12.0, "near speech only {ser} dB over the rest");
}

#[test]
fn nothing_is_removed_when_the_far_end_is_silent_and_a_changed_room_is_learned_again() {
    let mut r = Noise(1);
    let near: Vec<f32> = (0..16_000).map(|_| 0.1 * r.next()).collect();
    let mut aec = Aec::new();
    let mut out = Vec::new();
    aec.process(&vec![0.0; near.len()], &near, &mut out);
    assert_eq!(out.len(), near.len() / BLOCK * BLOCK);
    assert!(out.iter().zip(&near).all(|(a, b)| (a - b).abs() < 1e-6));
    // the room changes after four seconds
    let far = far_end(16_000 * 10, 33);
    let mut echo = convolve(&far[..16_000 * 4], &room(8));
    echo.extend(&convolve(&far, &room(9))[16_000 * 4..]);
    let mut aec = Aec::new();
    let mut out = Vec::new();
    for (f, d) in far.chunks(160).zip(echo.chunks(160)) {
        aec.process(f, d, &mut out);
    }
    let end = out.len();
    let erle = erle_db(&echo[end - 16_000..end], &out[end - 16_000..]);
    println!("ERLE 6 s after a room change: {erle:.1} dB");
    assert!(erle > 25.0, "ERLE {erle} dB after a room change");
    assert!(aec.blocks() > 1000);
}

/// What is left of the echo behind the last word is less than the error of a filter that still
/// learns: that is no reason to throw it away (the canceller before did, found 25.12.2026).
#[test]
fn a_pause_of_the_far_end_is_no_reason_to_forget_the_room() {
    let mut far = far_end(16_000 * 5, 51);
    // from the second on: 0.7 s of sound, 0.3 s of silence
    for (i, v) in far.iter_mut().enumerate() {
        if i > 16_000 && i % 16_000 < 4_800 {
            *v = 0.0;
        }
    }
    let echo = convolve(&far, &room(3));
    let mut aec = Aec::new();
    let mut out = Vec::new();
    for (f, d) in far.chunks(160).zip(echo.chunks(160)) {
        aec.process(f, d, &mut out);
    }
    for second in 1..4 {
        let part = 16_000 * second + 6_000..16_000 * (second + 1);
        let erle = erle_db(&echo[part.clone()], &out[part]);
        println!("ERLE after pause {second}: {erle:.1} dB");
        assert!(
            erle > 8.0 + 6.0 * second as f32,
            "pause {second}: {erle} dB"
        );
    }
}

/// A room of single reflections (delay in samples, gain): the first after 40 ms, a decaying
/// tail of 60 ms behind it.
fn reflections(seed: u64, gain: f32) -> Vec<(usize, f32)> {
    let mut r = Noise(seed);
    let tail = (1..60).map(|i| (640 + 16 * i, 0.3 * r.next() * (-(i as f32) / 16.0).exp()));
    std::iter::once((640, 0.3))
        .chain(tail)
        .map(|(at, v)| (at, gain * v))
        .collect()
}

fn echo_of(x: &[f32], room: &[(usize, f32)]) -> Vec<f32> {
    let mut y = vec![0.0f32; x.len()];
    for (at, gain) in room {
        for (out, v) in y[*at..].iter_mut().zip(x) {
            *out += gain * v;
        }
    }
    y
}

/// One of the sentences the voice service is tested with (16 kHz, mono, 16 bit).
fn sentence(name: &str) -> Vec<f32> {
    let tests = concat!(env!("CARGO_MANIFEST_DIR"), "/../ultar-voiced/tests");
    let file = format!("{tests}/fixtures/{name}.wav");
    let bytes = std::fs::read(file).expect("a fixture of ultar-voiced");
    let at = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
    let samples = bytes[at..].chunks_exact(2);
    let x: Vec<f32> = samples
        .map(|s| f32::from(i16::from_le_bytes([s[0], s[1]])) / 32_768.0)
        .collect();
    let top = x.iter().fold(0.0f32, |a, v| a.max(v.abs()));
    x.iter().map(|v| v / top).collect()
}

/// `seconds` of somebody talking: sentence after sentence with pauses of 0.3 to 0.6 s.
fn talk(names: &[&str], seconds: usize, peak: f32) -> Vec<f32> {
    let mut out = Vec::new();
    for (i, name) in names.iter().cycle().enumerate() {
        out.extend(sentence(name).iter().map(|v| peak * v));
        out.resize(out.len() + 4_800 + (i * 1_777) % 4_800, 0.0);
        if out.len() >= 16_000 * seconds {
            break;
        }
    }
    out.truncate(16_000 * seconds);
    out
}

fn far_talk(seconds: usize) -> Vec<f32> {
    talk(&["s1", "s2", "arab", "s3", "req", "reqC"], seconds, 0.6)
}

/// `x` as a clock hears it that runs `ppm` faster (windowed sinc).
fn at_clock(x: &[f32], ppm: f64) -> Vec<f32> {
    let step = 1.0 / (1.0 + ppm * 1e-6);
    let n = ((x.len() - 20) as f64 / step) as usize;
    let read = |p: f64| -> f32 {
        let from = (p.floor() as usize).saturating_sub(11);
        let sum: f64 = (from..=p.floor() as usize + 12)
            .map(|k| {
                let a = std::f64::consts::PI * (p - k as f64);
                let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
                sinc * (0.5 + 0.5 * (a / 12.5).cos()) * f64::from(x[k])
            })
            .sum();
        sum as f32
    };
    (0..n).map(|i| read(i as f64 * step)).collect()
}

/// Feeds a call in steps of 5 ms: the microphone's card delivers periods of 10 ms by its own
/// clock.
fn call(far: &[f32], near: &[f32], ppm: f64) -> (Vec<f32>, Aec) {
    let mut aec = Aec::new();
    let mut out = Vec::new();
    let mut heard = 0;
    for (step, f) in far.chunks_exact(80).enumerate() {
        let due = ((step + 1) as f64 * 80.0 * (1.0 + ppm * 1e-6)) as usize / 160 * 160;
        let due = due.min(near.len()).max(heard);
        aec.process(f, &near[heard..due], &mut out);
        heard = due;
    }
    (out, aec)
}

/// How much quieter the echo is in `out` (dB), in the seconds `from` to `to`.
fn removed(echo: &[f32], out: &[f32], from: usize, to: usize) -> f32 {
    let range = 16_000 * from..(16_000 * to).min(out.len());
    erle_db(&echo[range.clone()], &out[range])
}

fn with_noise(x: &[f32]) -> Vec<f32> {
    let mut noise = Noise(11);
    x.iter().map(|v| v + 0.0003 * noise.next()).collect()
}

/// Speech is not noise: words, pauses, another pitch with every syllable. (The canceller
/// before took a word for somebody on this side as soon as it had learned a little, and
/// stopped learning: 1 to 3 dB of a talker's echo were removed.)
#[test]
fn the_echo_of_a_talker_is_removed_within_seconds() {
    let far = far_talk(16);
    let echo = echo_of(&far, &reflections(3, 1.0));
    let (out, _) = call(&far, &with_noise(&echo), 0.0);
    let steps: Vec<f32> = [(0, 1), (1, 3), (3, 8), (8, 15)]
        .iter()
        .map(|(a, b)| removed(&echo, &out, *a, *b))
        .collect();
    println!("speech, second 1, 2-3, 4-8, 9-15: {steps:.1?} dB");
    assert!(steps[0] > 12.0 && steps[1] > 15.0, "{steps:?}");
    assert!(steps[2] > 25.0 && steps[3] > 35.0, "{steps:?}");
}

/// The speakers of one card and the microphone of another.
#[test]
fn two_clocks_are_followed() {
    let far = far_talk(24);
    let played = echo_of(&far, &reflections(4, 1.0));
    for ppm in [100.0, -100.0] {
        let echo = at_clock(&played, ppm);
        let (out, aec) = call(&far, &with_noise(&echo), ppm);
        let steps = [(4, 8), (16, 23)].map(|(a, b)| removed(&echo, &out, a, b));
        println!("{ppm} ppm: found {:.1}, {steps:.1?} dB", aec.drift_ppm());
        assert!((aec.drift_ppm() - ppm).abs() < 10.0, "{}", aec.drift_ppm());
        assert!(steps[0] > 12.0 && steps[1] > 30.0, "{steps:?}");
    }
}

/// Both sides talk, as loud as the echo: the voice on this side stays, the other side does
/// not hear itself in its pauses.
#[test]
fn both_sides_talk() {
    let far = far_talk(24);
    let echo = echo_of(&far, &reflections(5, 1.0));
    let mut voice = talk(&["reqF", "wakeF", "reqM2", "wake3"], 24, 0.25);
    voice[..16_000 * 8].fill(0.0);
    let both: Vec<f32> = echo.iter().zip(&voice).map(|(e, v)| e + v).collect();
    let (out, aec) = call(&far, &with_noise(&both), 0.0);
    // in pieces of 20 ms: where the voice talks, how much of it comes through and how much
    // else; where it pauses, the echo before and after
    let (mut kept, mut said, mut cross) = (0.0f32, 0.0f32, 0.0f32);
    let (mut loud, mut left) = (0.0f32, 0.0f32);
    for from in (16_000 * 8..out.len() - 320).step_by(320) {
        let piece = from..from + 320;
        let (e, v, o) = (&echo[piece.clone()], &voice[piece.clone()], &out[piece]);
        if power(v) > 1e-5 {
            said += power(v);
            kept += power(o);
            cross += o.iter().zip(v).map(|(a, b)| a * b).sum::<f32>() / 320.0;
        } else if power(v) == 0.0 {
            loud += power(e);
            left += power(o);
        }
    }
    let through = cross * cross / said;
    let level = 20.0 * (cross / said).log10();
    let clean = 10.0 * (through / (kept - through)).log10();
    let pauses = 10.0 * (loud / left).log10();
    println!("voice {level:.1} dB, {clean:.1} dB over the rest; in its pauses -{pauses:.1} dB");
    assert!(level > -3.5, "the voice is turned down by {level} dB");
    assert!(clean > 6.0 && pauses > 20.0, "{clean} dB, {pauses} dB");
    let drift = aec.drift_ppm();
    assert!(drift.abs() < 5.0, "one clock: {drift} ppm");
}

/// A small speaker at full volume distorts: the filter cannot know that part, the damper
/// turns it down.
#[test]
fn a_speaker_that_distorts_is_turned_down() {
    let far = far_talk(12);
    let bent: Vec<f32> = far.iter().map(|x| (2.5 * x).tanh() / 2.5).collect();
    let echo = echo_of(&bent, &reflections(6, 1.0));
    let (out, _) = call(&far, &with_noise(&echo), 0.0);
    let late = removed(&echo, &out, 6, 11);
    println!("distorted: {late:.1} dB");
    assert!(late > 25.0, "{late} dB");
}

/// The system's clock runs a little faster than the card's: the card's queue fills up to its
/// 200 ms, and what is played is heard later and later. The pairs stay the pairs.
#[test]
fn a_card_whose_queue_fills_keeps_its_pairs() {
    let far = far_talk(12);
    let echo = echo_of(&far, &reflections(7, 1.0));
    let near = with_noise(&echo);
    let mut aec = Aec::new();
    let (mut out, mut given) = (Vec::new(), 0);
    for (i, d) in near.chunks_exact(80).enumerate() {
        let ahead = (i * 4).min(3_200);
        let until = (80 * (i + 1) + ahead).min(far.len());
        aec.process(&far[given..until], d, &mut out);
        given = until;
    }
    assert!(near.len() - out.len() < 2 * BLOCK, "nothing is lost");
    let late = removed(&echo, &out, 6, 11);
    println!("full queue: {late:.1} dB");
    assert!(late > 30.0, "{late} dB");
}

/// The card had nothing to play for a while (or the far end is late): the microphone goes on.
#[test]
fn the_microphone_never_waits_for_the_speaker() {
    let mut aec = Aec::new();
    let mut out = Vec::new();
    let near: Vec<f32> = (0..16_000).map(|i| 0.2 * (i as f32 * 0.05).sin()).collect();
    for d in near.chunks_exact(80) {
        aec.process(&[], d, &mut out);
    }
    assert!(near.len() - out.len() < MAX_LAG, "{}", out.len());
    assert!(out.iter().zip(&near).all(|(a, b)| (a - b).abs() < 1e-6));
}
