//! The register writes of the paths that existed before the Thunderbolt branch of the Type-C
//! ports, as fingerprints taken before that branch was added (commit 11cbf57): DisplayPort on a
//! legacy connector, its training fallback and HDMI must write exactly what they wrote then.

use super::tests::{engine, request, TC4};
use super::*;
use crate::modeset_hdmi::{self, HdmiModeset};

/// FNV-1a over every write (register, value) in order.
fn fingerprint(writes: &[(u32, u32)]) -> (usize, u64) {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (reg, val) in writes {
        for b in reg.to_le_bytes().into_iter().chain(val.to_le_bytes()) {
            h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    (writes.len(), h)
}

#[test]
fn legacy_dp_writes_are_unchanged() {
    let (mut s, _sink) = engine();
    let caps = read_caps(&mut s, TC4, 14).unwrap();
    let m = request(caps);
    enable_dp(&mut s, &m).unwrap();
    let _ = disable(&mut s, m.pipe, m.port);
    tc_disconnect(&mut s, m.port);
    assert_eq!(fingerprint(&s.writes), GOLDEN_DP);
}

#[test]
fn legacy_dp_fallback_writes_are_unchanged() {
    let (mut s, sink) = engine();
    let caps = read_caps(&mut s, TC4, 14).unwrap();
    sink.borrow_mut().fail_lanes = Some(4);
    let m = request(caps);
    enable_dp(&mut s, &m).unwrap();
    let _ = disable(&mut s, m.pipe, m.port);
    tc_disconnect(&mut s, m.port);
    assert_eq!(fingerprint(&s.writes), GOLDEN_DP_FALLBACK);
}

#[test]
fn hdmi_writes_are_unchanged() {
    let (mut s, _sink) = engine();
    let r = request(read_caps(&mut s, TC4, 14).unwrap());
    let m = HdmiModeset {
        pipe: r.pipe,
        port: r.port,
        timing: r.timing,
        plane: r.plane,
        dvi: false,
        avi: None,
    };
    let lit = modeset_hdmi::enable_hdmi(&mut s, &m);
    let _ = modeset_hdmi::disable(&mut s, m.pipe, m.port);
    assert_eq!((lit.is_ok(), fingerprint(&s.writes)), GOLDEN_HDMI);
}

const GOLDEN_DP: (usize, u64) = (731, 16_484_760_152_248_075_168);
const GOLDEN_DP_FALLBACK: (usize, u64) = (1326, 1_467_468_290_213_123_865);
const GOLDEN_HDMI: (bool, (usize, u64)) = (true, (615, 8_690_145_656_660_194_951));
