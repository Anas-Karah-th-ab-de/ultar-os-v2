//! The voice of a call as Opus: two devices that have it use it, at a fraction of the rate of
//! PCM and close to what was said; one of an older version still gets PCM; what goes over the
//! wire is Opus to another decoder too; missing and broken packets do no harm.

mod common;

use common::World;
use opus_decoder::OpusDecoder;
use std::f64::consts::TAU;
use ultar_bus::messages::mesh::{DeviceKind, Right};
use ultar_bus::messages::mesh_calls::CallAudio;
use ultar_mesh::audio_link::{decode_frame, encode_frame, FRAME_BYTES, FRAME_SAMPLES, RATE};
use ultar_mesh::device;
use ultar_mesh::node::Effect;
use ultar_mesh::voice::{Codec, MAX_PACKET};
use ultar_mesh::wire::{self, Frame};

/// Something like speech: a pitch that wanders between 110 and 150 Hz, overtones as of a vowel,
/// three syllables a second with silence between them.
fn speech(seconds: u32) -> Vec<i16> {
    let rate = f64::from(RATE);
    let mut phase = 0.0;
    let sample = |i: u32| {
        let t = f64::from(i) / rate;
        let pitch = 130.0 + 20.0 * (t * 0.7 * TAU).sin();
        phase += pitch / rate;
        let loud = ((t * 3.0 * TAU).sin() + 0.4).clamp(0.0, 1.0);
        let near = |f: f64, at: f64| 1.0 / (1.0 + ((f - at) / 250.0).powi(2));
        let overtone = |h: u32| {
            let f = pitch * f64::from(h);
            (near(f, 600.0) + 0.5 * near(f, 1500.0)) * (phase * f64::from(h) * TAU).sin()
        };
        let tone: f64 = (1..=14).map(overtone).sum();
        (tone * loud * 6000.0) as i16
    };
    (0..seconds * RATE).map(sample).collect()
}

/// How alike two voices are (1: the same), wherever within 40 ms the second one begins.
fn likeness(said: &[i16], heard: &[i16]) -> f64 {
    let thin = |v: &[i16]| -> Vec<f64> { v.iter().step_by(4).map(|s| f64::from(*s)).collect() };
    let (a, b) = (thin(said), thin(heard));
    let n = a.len().min(b.len()) - 480;
    let dot = |x: &[f64], y: &[f64]| x.iter().zip(y).map(|(p, q)| p * q).sum::<f64>();
    let at = |lag: usize| {
        let (x, y) = (&a[..n], &b[lag..lag + n]);
        dot(x, y) / (dot(x, x) * dot(y, y)).sqrt()
    };
    (0..480).map(at).fold(0.0, f64::max)
}

fn frames(voice: &[i16]) -> impl Iterator<Item = Vec<u8>> + '_ {
    voice.chunks_exact(FRAME_SAMPLES).map(encode_frame)
}

fn samples(heard: &[(u64, Vec<u8>)]) -> Vec<i16> {
    let frames = heard.iter().map(|(_, pcm)| decode_frame(pcm).unwrap());
    frames.flatten().collect()
}

/// A phone and a desk in a call the desk answered; `opus`: which of them have it.
fn in_a_call(tag: &str, opus: [bool; 2]) -> (World, u64) {
    let kinds = [(DeviceKind::Phone, &[][..]), (DeviceKind::Desktop, &[])];
    let mut world = World::new(tag, &kinds);
    world.link(0, 1);
    world.pair(0, 1, None);
    let grant = [Right::Handoff, Right::Files, Right::Clipboard, Right::Call];
    for (at, other) in [(0, 1), (1, 0)] {
        world.nodes[at].set_opus(opus[at]);
        let peer = world.id(other);
        let (ok, effects) = world.nodes[at].set_rights(&peer, &grant);
        assert!(ok);
        world.run(at, effects);
    }
    let desk = world.id(1);
    let (id, effects) = world.nodes[0].call_offer(&desk, "Anas", false);
    world.run(0, effects);
    let effects = world.nodes[1].call_answer(id, true);
    world.run(1, effects);
    (world, id)
}

/// `from` says `voice` to the other one: the frames on the wire and what is heard there.
fn says(
    world: &mut World,
    from: usize,
    id: u64,
    voice: &[i16],
) -> (Vec<Frame>, Vec<(u64, Vec<u8>)>) {
    let to = 1 - from;
    let peer = world.id(to);
    world.take(to);
    let mut wire = Vec::new();
    for (seq, pcm) in frames(voice).enumerate() {
        let effects = world.nodes[from].call_audio(&peer, id, seq as u64, &pcm);
        for effect in &effects {
            let Effect::Send(_, frame) = effect else {
                panic!("{effect:?}");
            };
            wire.push(frame.clone());
        }
        world.run(from, effects);
    }
    let heard = |e: Effect| match e {
        Effect::CallAudio(CallAudio { seq, pcm, .. }) => Some((seq, device::decode(&pcm).unwrap())),
        _ => None,
    };
    let heard = world.take(to).into_iter().filter_map(heard).collect();
    (wire, heard)
}

#[test]
fn two_devices_that_have_opus_talk_at_a_fraction_of_the_rate() {
    let (mut world, id) = in_a_call("voice-opus", [true, true]);
    let voice = speech(4);
    for from in [0, 1] {
        let (wire, heard) = says(&mut world, from, id, &voice);
        assert_eq!(wire.len(), 200);
        assert!(wire.iter().all(|f| matches!(f, Frame::CallVoice { .. })));
        let bytes: usize = wire.iter().map(|f| wire::pack(f).unwrap().len()).sum();
        let kbit = bytes * 8 / 4 / 1000;
        println!("{kbit} kbit/s with its frames, PCM 768 without");
        assert!(kbit <= 77, "{kbit} kbit/s: not a tenth of PCM");
        let numbers: Vec<u64> = heard.iter().map(|(seq, _)| *seq).collect();
        assert_eq!(numbers, (0..200).collect::<Vec<_>>(), "in order, none lost");
        let alike = likeness(&voice, &samples(&heard));
        println!("likeness {alike:.3}");
        assert!(alike > 0.9, "{alike}");
    }
    // the coder goes with the call
    let effects = world.nodes[0].call_end(id);
    world.run(0, effects);
    let desk = world.id(1);
    let after = world.nodes[0].call_audio(&desk, id, 200, &encode_frame(&voice));
    assert_eq!(after, []);
}

/// One side of an older version: no word about codecs from it, so both send PCM, untouched.
#[test]
fn with_a_device_that_has_no_opus_the_voice_stays_pcm() {
    let voice = speech(1);
    for opus in [[true, false], [false, true]] {
        let (mut world, id) = in_a_call(&format!("voice-pcm-{}", opus[0]), opus);
        for from in [0, 1] {
            let (wire, heard) = says(&mut world, from, id, &voice);
            assert!(wire.iter().all(|f| matches!(f, Frame::CallAudio { .. })));
            assert_eq!(samples(&heard), voice, "{opus:?} {from}: every sample");
        }
    }
}

#[test]
fn the_packets_are_opus_to_another_decoder_too() {
    let voice = speech(2);
    let mut codec = Codec::new().unwrap();
    let mut other = OpusDecoder::new(RATE, 1).unwrap();
    let mut heard = Vec::new();
    for pcm in frames(&voice) {
        let packet = codec.pack(&pcm).unwrap();
        assert!(!packet.is_empty() && packet.len() <= MAX_PACKET);
        let mut out = vec![0i16; 5760];
        let n = other.decode(&packet, &mut out, false).unwrap();
        assert_eq!(n, FRAME_SAMPLES);
        heard.extend_from_slice(&out[..n]);
    }
    let alike = likeness(&voice, &heard);
    assert!(alike > 0.9, "{alike}");
}

/// Two packets never come: their places are filled, and the voice behind them is where it
/// belongs. After a long gap it goes on, too.
#[test]
fn a_missing_packet_is_filled_and_the_voice_goes_on() {
    let voice = speech(4);
    let (mut from, mut to) = (Codec::new().unwrap(), Codec::new().unwrap());
    let mut heard = Vec::new();
    for (seq, pcm) in frames(&voice).enumerate() {
        let packet = from.pack(&pcm).unwrap();
        if [60, 61].contains(&seq) || (100..140).contains(&seq) {
            continue;
        }
        heard.extend(to.unpack(seq as u64, &packet));
    }
    let numbers: Vec<u64> = heard.iter().map(|(seq, _)| *seq).collect();
    let expected: Vec<u64> = (0..100).chain(140..200).collect();
    assert_eq!(numbers, expected, "60 and 61 are filled, a long gap stays");
    let heard = samples(&heard);
    let part = |v: &[i16], from: usize| v[from * FRAME_SAMPLES..][..40 * FRAME_SAMPLES].to_vec();
    // behind the two missing ones, and behind the long gap (its frames were never heard)
    let near = likeness(&part(&voice, 62), &part(&heard, 62));
    let far = likeness(&part(&voice, 145), &part(&heard, 105));
    println!("likeness {near:.3} behind two, {far:.3} behind forty");
    assert!(near > 0.8 && far > 0.8, "{near} {far}");
    // late, repeated: over
    let again = from.pack(&encode_frame(&part(&voice, 0))).unwrap();
    assert_eq!(to.unpack(3, &again), []);
}

/// What a device sends is data: no packet, however broken, ends the service or is heard as
/// anything but one frame.
#[test]
fn broken_packets_are_survived() {
    let mut codec = Codec::new().unwrap();
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let voice = speech(1);
    let good = frames(&voice).map(|pcm| codec.pack(&pcm).unwrap());
    let good: Vec<Vec<u8>> = good.collect();
    for seq in 0..30_000u64 {
        let mut packet = good[seq as usize % good.len()].clone();
        match random() % 4 {
            0 => {
                let len = random() as usize % (MAX_PACKET + 40);
                packet = (0..len).map(|_| random() as u8).collect();
            }
            1 => packet.truncate(random() as usize % (packet.len() + 1)),
            2 => {
                let at = random() as usize % packet.len();
                packet[at] ^= random() as u8;
            }
            _ => {}
        }
        for (_, pcm) in codec.unpack(seq + random() % 9, &packet) {
            assert_eq!(pcm.len(), FRAME_BYTES);
        }
        if seq % 64 == 0 {
            codec = Codec::new().unwrap();
        }
    }
    assert_eq!(codec.unpack(u64::MAX, &good[0]), [], "no number after it");
}
