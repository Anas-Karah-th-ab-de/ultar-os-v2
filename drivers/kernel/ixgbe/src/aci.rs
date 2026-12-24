//! E610: the commands its firmware takes (Admin Command Interface). A command is eight words, its data up to 4 KiB; the
//! answer comes at once or as a late event. The firmware's answer is a claim like every other the device makes: its
//! length, number and status are checked.

use crate::regs::{PF_HIBA, PF_HICR, PF_HIDA, PF_HIDA_2};
use crate::{gone, Card};

/// Version of the firmware.
pub const GET_VER: u16 = 0x0001;
/// Negotiate the link again.
pub const RESTART_AN: u16 = 0x0605;
/// State of the link.
pub const GET_LINK: u16 = 0x0607;
/// Bytes of the answer to [`GET_LINK`].
pub const LINK_LEN: usize = 56;

const EN: u32 = 1;
const RUNS: u32 = 1 << 1;
const ANSWER: u32 = 1 << 2;
const LATER: u32 = 1 << 3;
/// Flags of a command: started by the driver, with data, data for the firmware, more than 512 bytes of it.
const SI: u32 = 0x2000;
const DATA: u32 = 0x1000;
const FOR_FIRMWARE: u32 = 0x400;
const LARGE: u32 = 0x200;

/// Why a command has no answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The interface is off.
    Off,
    /// Another command runs.
    Busy,
    /// No answer in time.
    Late,
    /// The answer belongs to another command.
    Other(u16),
    /// The firmware refused it with this number.
    Status(u16),
    /// The card is gone.
    Gone,
}

impl Refusal {
    /// For the log.
    pub fn text(self) -> &'static str {
        match self {
            Refusal::Off => "ACI ausgeschaltet",
            Refusal::Busy => "ACI belegt",
            Refusal::Late => "ACI: keine Antwort",
            Refusal::Other(_) => "ACI: Antwort auf einen anderen Befehl",
            Refusal::Status(_) => "ACI: Firmware meldet einen Fehler",
            Refusal::Gone => "karte antwortet nicht",
        }
    }
}

/// Data that goes with a command.
pub enum Data<'a> {
    /// None.
    None,
    /// Filled by the firmware.
    Answer(&'a mut [u8]),
    /// For the firmware.
    Command(&'a [u8]),
}

/// Runs the command `op`; its answer words.
pub fn command(c: &mut impl Card, op: u16, params: [u32; 4], data: Data<'_>) -> Result<[u32; 8], Refusal> {
    let state = c.read(PF_HICR);
    if state == u32::MAX && gone(c) {
        return Err(Refusal::Gone);
    }
    if state & EN == 0 {
        return Err(Refusal::Off);
    }
    if state & RUNS != 0 {
        return Err(Refusal::Busy);
    }
    let (len, flags) = match &data {
        Data::None => (0, 0),
        Data::Answer(b) => (b.len().min(4096), DATA),
        Data::Command(b) => (b.len().min(4096), DATA | FOR_FIRMWARE),
    };
    if let Data::Command(b) = &data {
        for (i, w) in b[..len].chunks(4).enumerate() {
            let mut x = [0u8; 4];
            x[..w.len()].copy_from_slice(w);
            c.write(PF_HIBA + i as u32 * 4, u32::from_le_bytes(x));
        }
    }
    let flags = SI | flags | if len > 512 { LARGE } else { 0 };
    let words = [flags | (op as u32) << 16, len as u32, 0, 0, params[0], params[1], params[2], params[3]];
    words.iter().zip(0..).for_each(|(w, i)| c.write(PF_HIDA + i * 4, *w));
    c.change(PF_HICR, ANSWER | LATER, RUNS);
    let answer = answered(c)?;
    let mut a = [0u32; 8];
    a.iter_mut().zip(0..).for_each(|(v, i)| *v = c.read(answer + i * 4));
    if (a[0] >> 16) as u16 != op {
        return Err(Refusal::Other((a[0] >> 16) as u16));
    }
    if a[1] >> 16 != 0 {
        return Err(Refusal::Status((a[1] >> 16) as u16));
    }
    if let (Data::Answer(b), true) = (data, a[0] & DATA != 0) {
        for (i, part) in b[..len].chunks_mut(4).enumerate() {
            let v = c.read(PF_HIBA + i as u32 * 4).to_le_bytes();
            part.copy_from_slice(&v[..part.len()]);
        }
    }
    Ok(a)
}

/// Waits for the answer: at once (1 s), or announced and later (3 s more). Where its words stand.
fn answered(c: &mut impl Card) -> Result<u32, Refusal> {
    let mut at = 0;
    for (ms, bit, words) in [(1000, ANSWER, PF_HIDA), (3000, LATER, PF_HIDA_2)] {
        let mut left = ms * 10;
        loop {
            let v = c.read(PF_HICR);
            if v == u32::MAX && gone(c) {
                return Err(Refusal::Gone);
            }
            if v & bit != 0 {
                at = words;
            }
            // (the first answer may only say that a later one follows: the command still runs)
            if v & RUNS == 0 {
                return if at != 0 { Ok(at) } else { Err(Refusal::Late) };
            }
            if v & bit != 0 || left == 0 {
                break;
            }
            c.wait_us(100);
            left -= 1;
        }
    }
    Err(Refusal::Late)
}

/// Link and speed (Mbit/s) in the answer to [`GET_LINK`].
pub fn link(b: &[u8; LINK_LEN]) -> (bool, u32) {
    let speed = u16::from_le_bytes([b[10], b[11]]);
    let mbit = [10, 100, 1_000, 2_500, 5_000, 10_000];
    let best = (0..6).rev().find(|i| speed & 1 << i != 0).map_or(0, |i: usize| mbit[i]);
    (b[2] & 1 != 0, best)
}

/// Asks for the link.
pub fn ask_link(c: &mut impl Card) -> Result<[u8; LINK_LEN], Refusal> {
    let mut b = [0u8; LINK_LEN];
    command(c, GET_LINK, [0; 4], Data::Answer(&mut b)).map(|_| b)
}

/// Negotiates the link again and turns it on.
pub fn restart_link(c: &mut impl Card) -> Result<(), Refusal> {
    command(c, RESTART_AN, [0x06 << 16, 0, 0, 0], Data::None).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Bad, Sim};

    #[test]
    fn version_and_link() {
        let mut s = Sim::new(true);
        let a = command(&mut s, GET_VER, [0; 4], Data::None).unwrap();
        assert_eq!(a[6].to_le_bytes(), [0, 1, 2, 3]);
        assert_eq!(link(&ask_link(&mut s).unwrap()), (false, 0));
        restart_link(&mut s).unwrap();
        assert_eq!(link(&ask_link(&mut s).unwrap()), (true, 10_000));
    }

    #[test]
    fn a_late_answer_counts() {
        let mut s = Sim::new(true);
        s.bad = Bad::FirmwareLater;
        assert!(command(&mut s, GET_VER, [0; 4], Data::None).is_ok());
    }

    #[test]
    fn a_firmware_that_fails_is_an_error_in_bounded_time() {
        for (bad, e) in [
            (Bad::FirmwareSilent, Refusal::Late),
            (Bad::FirmwareOff, Refusal::Off),
            (Bad::FirmwareRefuses, Refusal::Status(9)),
            (Bad::FirmwareConfused, Refusal::Other(0x0607 ^ 1)),
        ] {
            let mut s = Sim::new(true);
            s.bad = bad;
            assert_eq!(ask_link(&mut s), Err(e));
            assert!(s.waited_us <= 4_100_000, "{}", s.waited_us);
            // the command that never ended keeps the interface busy until the reset
            let again = ask_link(&mut s).unwrap_err();
            assert_eq!(again, if bad == Bad::FirmwareSilent { Refusal::Busy } else { e });
            s.bad = Bad::Nothing;
            crate::halt::reset(&mut s).unwrap();
            assert!(ask_link(&mut s).is_ok());
        }
    }

    #[test]
    fn pulled_at_any_moment_a_command_ends() {
        let mut whole = Sim::new(true);
        ask_link(&mut whole).unwrap();
        for n in 0..whole.accesses {
            let mut s = Sim::new(true);
            s.pull_after(n);
            let r = ask_link(&mut s);
            assert!(r.is_err() || r.is_ok_and(|b| b.contains(&0xff)), "after {n} accesses");
            assert!(s.waited_us <= 4_100_000);
        }
    }

    #[test]
    fn data_for_the_firmware_and_large_buffers() {
        let mut s = Sim::new(true);
        let sent: std::vec::Vec<u8> = (0..700u32).map(|i| i as u8).collect();
        command(&mut s, 0x0a0a, [1, 2, 3, 4], Data::Command(&sent)).unwrap();
        assert_eq!(s.taken, sent);
        assert_eq!(s.flags, SI | DATA | FOR_FIRMWARE | LARGE);
    }
}
