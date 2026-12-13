//! The key exchange with a DL3 dock (HDCP 2.2 in the vendor's framing): our random numbers, the
//! dock's certificate, the master key under its public key, and the three checks (H', L', V')
//! that show both ends hold the same keys. The result keys the sealed control channel.

use super::super::Hc;
use super::Link;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_dl3::wire::{self, id};
use ultar_dl3::{hdcp, rsa};

/// What the exchange leaves behind.
pub(in super::super) struct Session {
    /// Key of the sealed control channel.
    pub key: [u8; 16],
    /// Counter start of what we send on it.
    pub riv_out: [u8; 8],
    /// The next step number of the exchange channel.
    pub step: u32,
    pub repeater: bool,
    /// The receiver id list of a repeater (without its V').
    pub receivers: Vec<u8>,
    /// The dock's public key (the keys of the connectors are sent under it as well).
    pub modulus: [u8; rsa::K],
    pub exponent: [u8; 3],
}

pub(super) fn random<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    for chunk in out.chunks_mut(8) {
        let v = crate::arch::zufall().to_le_bytes();
        chunk.copy_from_slice(&v[..chunk.len()]);
    }
    out
}

/// The next key-exchange message from the dock; status and capability frames in between are
/// passed over.
fn reply(hc: &mut Hc, link: &mut Link, want: u8, least: usize) -> Result<Vec<u8>, String> {
    for _ in 0..24 {
        let f = link
            .recv(hc, 1000)
            .ok_or_else(|| format!("no answer while waiting for message {want}"))?;
        if let Some((got, payload)) = wire::exchange_reply(&f) {
            if want != 0 && (got != want || payload.len() < least) {
                return Err(format!(
                    "message {got} with {} bytes instead of message {want}",
                    payload.len()
                ));
            }
            return Ok(payload.to_vec());
        }
    }
    Err(format!("message {want} did not come"))
}

/// Wait for the dock's echo of step `step` (it paces the exchange); returns whether the dock
/// said meanwhile that it has sent all its capabilities.
fn echo(hc: &mut Hc, link: &mut Link, step: u32) -> bool {
    let mut complete = false;
    for _ in 0..8 {
        let Some(f) = link.recv(hc, 30) else { break };
        let Some(h) = wire::head(&f) else { continue };
        complete |= h.inner_id == 0x0b && h.inner_sub == 0x84;
        if h.sub == wire::SUB_HDCP_IN && h.inner_id == 0x14 && u32::from(h.inner_step) == step {
            break;
        }
    }
    complete
}

/// What [`authenticate`] establishes: the derived key, whether the dock is a repeater, and the
/// key and counter start of the sealed channel.
struct Keys {
    modulus: [u8; rsa::K],
    exponent: [u8; 3],
    kd: [u8; 32],
    repeater: bool,
    key: [u8; 16],
    riv: [u8; 8],
}

/// Certificate to the delivery of the session key.
fn authenticate(
    hc: &mut Hc,
    link: &mut Link,
    step: &mut u32,
    rtx: &[u8; 8],
) -> Result<Keys, String> {
    link.send(hc, &wire::ake_init(*step, rtx))?;
    *step += 1;
    let cert = reply(hc, link, id::AKE_SEND_CERT, 1 + 5 + rsa::K + 3)?;
    let repeater = cert[0] != 0;
    let modulus: [u8; rsa::K] = core::array::from_fn(|i| cert[6 + i]);
    let exponent = [cert[6 + rsa::K], cert[7 + rsa::K], cert[8 + rsa::K]];
    link.send(hc, &wire::transmitter_info(*step))?;
    *step += 1;
    reply(hc, link, 0, 0)?;
    let km: [u8; 16] = random();
    let encrypted = rsa::oaep(&km, &random(), &modulus, &exponent)
        .ok_or("the dock's public key does not take the master key")?;
    link.send(hc, &wire::no_stored_km(*step, &encrypted))?;
    *step += 1;
    let r = reply(hc, link, id::AKE_SEND_RRX, 8)?;
    let rrx: [u8; 8] = core::array::from_fn(|i| r[i]);
    let h = reply(hc, link, id::AKE_SEND_H_PRIME, 32)?;
    let kd = hdcp::kd(&km, rtx, &rrx);
    if hdcp::h(&kd, rtx, repeater)[..] != h[..32] {
        return Err(String::from(
            "H' does not match: the dock holds another master key",
        ));
    }
    // the pairing message that follows is not used: every session exchanges a new master key
    reply(hc, link, 0, 0)?;
    let rn: [u8; 8] = random();
    link.send(hc, &wire::lc_init(*step, &rn))?;
    *step += 1;
    let l = reply(hc, link, id::LC_SEND_L_PRIME, 32)?;
    if hdcp::l(&kd, &rrx, &rn)[..] != l[..32] {
        return Err(String::from("L' does not match"));
    }
    let ks: [u8; 16] = random();
    let riv: [u8; 8] = random();
    link.send(
        hc,
        &wire::send_eks(*step, &hdcp::masked_ks(&km, rtx, &rrx, &rn, &ks), &riv),
    )?;
    *step += 1;
    Ok(Keys {
        modulus,
        exponent,
        kd,
        repeater,
        key: hdcp::control_key(&ks),
        riv,
    })
}

/// The repeater part: the dock's list of receivers with V', our acknowledgment, the streams.
fn repeater(
    hc: &mut Hc,
    link: &mut Link,
    step: &mut u32,
    kd: &[u8; 32],
    mut complete: bool,
) -> Result<Vec<u8>, String> {
    let list = reply(hc, link, id::RECEIVER_ID_LIST, 16)?;
    let split = list.len() - 16;
    let v = hdcp::v(kd, &list[..split]);
    if v[..16] != list[split..] {
        return Err(String::from("V' does not match"));
    }
    let second: [u8; 16] = core::array::from_fn(|i| v[16 + i]);
    link.send(hc, &wire::repeater_ack(*step, &second))?;
    complete |= echo(hc, link, *step);
    *step += 1;
    link.send(hc, &wire::stream_manage(*step))?;
    complete |= echo(hc, link, *step);
    *step += 1;
    // the dock goes on pushing capabilities; the sealed channel opens once it is quiet
    let mut quiet = 0;
    for _ in 0..48 {
        match link.recv(hc, 5) {
            Some(f) => {
                quiet = 0;
                complete |=
                    wire::head(&f).is_some_and(|h| h.inner_id == 0x0b && h.inner_sub == 0x84);
            }
            None if complete => {
                quiet += 1;
                if quiet >= 3 {
                    break;
                }
            }
            None => {}
        }
    }
    Ok(list[..split].to_vec())
}

/// Run the exchange on a link whose session the dock has acknowledged.
pub(super) fn run(hc: &mut Hc, link: &mut Link) -> Result<Session, String> {
    // what the dock pushed on its own after the acknowledgment
    for _ in 0..32 {
        if link.recv(hc, 3).is_none() {
            break;
        }
    }
    let mut step = 1u32;
    link.send(hc, &wire::session_ack(step))?;
    let complete = echo(hc, link, step);
    step += 1;
    let rtx: [u8; 8] = random();
    let Keys {
        modulus,
        exponent,
        kd,
        repeater: is_repeater,
        key,
        riv: mut riv_out,
    } = authenticate(hc, link, &mut step, &rtx)?;
    // what we send is counted from the delivered start with one bit of its last byte turned
    riv_out[7] ^= 0x04;
    let receivers = if is_repeater {
        repeater(hc, link, &mut step, &kd, complete)?
    } else {
        Vec::new()
    };
    Ok(Session {
        key,
        riv_out,
        step,
        repeater: is_repeater,
        receivers,
        modulus,
        exponent,
    })
}
