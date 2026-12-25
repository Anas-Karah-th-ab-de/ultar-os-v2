//! DDC/CI (VESA "Display Data Channel Command Interface" 1.1, controls of MCCS 2.2a): the brightness of a monitor,
//! over the two wires its EDID came from ([`crate::dp::aux`], [`crate::gmbus`]).
//!
//! A monitor answers slowly (40 ms after a question, 50 ms after a change) and some answer wrongly, not at all, or
//! only every other time. So nobody waits here: [`Brightness`] is a state machine that is given the line now and then
//! and does one short transfer at a time. Of many wishes – somebody drags a slider – only the last one is sent. What
//! the monitor answers is checked like any foreign word: lengths, checksum, that it speaks of the control asked for,
//! and that its value lies in its range.
//!
//! Only this one control is ever written. A monitor has others behind the same address (its input, its power, the
//! memory of its firmware); no program gets a way to them.

use crate::error::{DdcError, Result};

/// I2C address of a monitor's command interface (7 bit).
pub const ADDRESS: u8 = 0x37;
/// The sender of our messages, and the address both checksums start with (8 bit).
const HOST: u8 = 0x51;
const TO_DISPLAY: u8 = 0x6e;
const TO_HOST: u8 = 0x50;
/// MCCS control "luminance".
pub const LUMINANCE: u8 = 0x10;
/// Time a monitor has to get its answer ready, and the pause after a change (ms).
const ANSWER_MS: u64 = 45;
const REST_MS: u64 = 55;
/// Pause after a failed question, and how many in a row mean: it has no such control.
const AGAIN_MS: u64 = 250;
const TRIES: u8 = 6;

/// The two ways of the line: plain transfers to and from [`ADDRESS`], no offset.
pub trait Line {
    /// Sends `data`.
    fn send(&mut self, data: &[u8]) -> Result<()>;
    /// Reads `buf.len()` octets.
    fn receive(&mut self, buf: &mut [u8]) -> Result<()>;
}

fn checksum(start: u8, bytes: &[u8]) -> u8 {
    bytes.iter().fold(start, |a, b| a ^ b)
}

/// "Get VCP feature" for `control`.
pub fn question(control: u8) -> [u8; 5] {
    let mut m = [HOST, 0x82, 0x01, control, 0];
    m[4] = checksum(TO_DISPLAY, &m[..4]);
    m
}

/// "Set VCP feature": `control` to `value`.
pub fn change(control: u8, value: u16) -> [u8; 7] {
    let [high, low] = value.to_be_bytes();
    let mut m = [HOST, 0x84, 0x03, control, high, low, 0];
    m[6] = checksum(TO_DISPLAY, &m[..6]);
    m
}

/// Octets of an answer to [`question`].
pub const ANSWER: usize = 11;

/// What a monitor answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The control's value and its largest one.
    Value {
        /// Now.
        now: u16,
        /// At most.
        most: u16,
    },
    /// It has no such control.
    Unknown,
    /// Nothing yet (the "null message", a busy monitor).
    Later,
}

/// Reads an answer to the question for `control`.
pub fn answer(b: &[u8; ANSWER], control: u8) -> Result<Answer> {
    if b[0] == TO_DISPLAY && b[1] == 0x80 && b[2] == checksum(TO_HOST, &b[..2]) {
        return Ok(Answer::Later);
    }
    let whole = b[0] == TO_DISPLAY && b[1] == 0x88 && b[2] == 0x02 && b[10] == checksum(TO_HOST, &b[..10]);
    if !whole || b[4] != control {
        return Err(DdcError::Garbled.into());
    }
    if b[3] != 0 {
        return Ok(Answer::Unknown);
    }
    let (most, now) = (u16::from_be_bytes([b[6], b[7]]), u16::from_be_bytes([b[8], b[9]]));
    // a range of nothing, or a value beyond it: no control anybody could move
    if most == 0 || now > most {
        return Err(DdcError::Garbled.into());
    }
    Ok(Answer::Value { now, most })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// A question is due.
    Ask,
    /// Asked; the answer can be fetched from this time on.
    Asked(u64),
    /// Nothing before this time, then a question or a change.
    Rest(u64),
    /// Everything is known and nothing wished.
    Idle,
    /// The monitor has no such control.
    Without,
}

/// The brightness of one monitor.
#[derive(Clone, Copy, Debug)]
pub struct Brightness {
    step: Step,
    /// Its value and its largest one, once it has said them.
    known: Option<(u16, u16)>,
    wish: Option<u16>,
    failed: u8,
}

impl Default for Brightness {
    fn default() -> Self {
        Brightness { step: Step::Ask, known: None, wish: None, failed: 0 }
    }
}

impl Brightness {
    /// `(now, most)`; `None`: not known yet, or the monitor has no such control.
    pub fn value(&self) -> Option<(u16, u16)> {
        let (now, most) = self.known?;
        Some((self.wish.unwrap_or(now), most))
    }

    /// Whether something is to be sent or fetched.
    pub fn busy(&self) -> bool {
        !matches!(self.step, Step::Idle | Step::Without)
    }

    /// Somebody wants `value` (held to the monitor's range); `false`: this monitor cannot do it.
    pub fn want(&mut self, value: u16) -> bool {
        let Some((_, most)) = self.known.filter(|_| self.step != Step::Without) else { return false };
        self.wish = Some(value.min(most));
        if self.step == Step::Idle {
            self.step = Step::Rest(0);
        }
        true
    }

    /// One turn at `now` (ms): at most one transfer on `line`. `true`: the value everybody sees has changed.
    pub fn turn(&mut self, now: u64, line: &mut impl Line) -> bool {
        let before = self.value();
        match self.step {
            Step::Idle | Step::Without => return false,
            Step::Asked(at) | Step::Rest(at) if now < at => return false,
            Step::Rest(_) | Step::Ask => match self.wish.take() {
                Some(value) => self.set(value, now, line),
                None => {
                    let sent = line.send(&question(LUMINANCE));
                    self.asked(sent.map(|()| Answer::Later), now);
                }
            },
            Step::Asked(_) => {
                let mut b = [0u8; ANSWER];
                let got = line.receive(&mut b).and_then(|()| answer(&b, LUMINANCE));
                self.fetched(got, now);
            }
        }
        self.value() != before
    }

    fn set(&mut self, value: u16, now: u64, line: &mut impl Line) {
        if line.send(&change(LUMINANCE, value)).is_ok() {
            if let Some(k) = self.known.as_mut() {
                k.0 = value;
            }
        }
        // what the monitor made of it says the next question
        self.step = Step::Rest(now + REST_MS);
    }

    fn asked(&mut self, sent: Result<Answer>, now: u64) {
        match sent {
            Ok(_) => self.step = Step::Asked(now + ANSWER_MS),
            Err(_) => self.fail(now),
        }
    }

    fn fetched(&mut self, got: Result<Answer>, now: u64) {
        match got {
            Ok(Answer::Value { now, most }) => {
                (self.known, self.failed) = (Some((now, most)), 0);
                self.step = if self.wish.is_some() { Step::Rest(0) } else { Step::Idle };
            }
            Ok(Answer::Unknown) => (self.step, self.known, self.wish) = (Step::Without, None, None),
            Ok(Answer::Later) | Err(_) => self.fail(now),
        }
    }

    fn fail(&mut self, now: u64) {
        self.failed += 1;
        self.step = if self.failed < TRIES {
            Step::Rest(now + AGAIN_MS)
        } else if self.known.is_some() {
            // it did answer before: it keeps its control, the next wish asks again
            self.failed = 0;
            Step::Idle
        } else {
            Step::Without
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;
    use alloc::vec::Vec;

    /// A monitor: its brightness, how it misbehaves, and what it was sent.
    struct Monitor {
        now: u16,
        most: u16,
        /// It answers a question only after so many attempts (null messages before).
        shy: u8,
        /// Octet of its answers that is wrong.
        wrong: Option<usize>,
        without: bool,
        deaf: bool,
        sent: Vec<Vec<u8>>,
    }

    impl Default for Monitor {
        fn default() -> Self {
            Monitor { now: 50, most: 100, shy: 0, wrong: None, without: false, deaf: false, sent: Vec::new() }
        }
    }

    impl Line for Monitor {
        fn send(&mut self, data: &[u8]) -> Result<()> {
            if self.deaf {
                return Err(DdcError::Nack.into());
            }
            assert_eq!(data[data.len() - 1], checksum(TO_DISPLAY, &data[..data.len() - 1]), "our checksum");
            if data[1..4] == [0x84, 0x03, LUMINANCE] {
                self.now = u16::from_be_bytes([data[4], data[5]]);
            }
            self.sent.push(data.to_vec());
            Ok(())
        }

        fn receive(&mut self, buf: &mut [u8]) -> Result<()> {
            if self.shy > 0 {
                self.shy -= 1;
                buf[..3].copy_from_slice(&[0x6e, 0x80, 0xbe]);
                return Ok(());
            }
            let ([mh, ml], [nh, nl]) = (self.most.to_be_bytes(), self.now.to_be_bytes());
            let mut b = [0x6e, 0x88, 0x02, u8::from(self.without), LUMINANCE, 0, mh, ml, nh, nl, 0];
            b[10] = checksum(TO_HOST, &b[..10]);
            if let Some(i) = self.wrong {
                b[i] ^= 0x04;
            }
            buf.copy_from_slice(&b);
            Ok(())
        }
    }

    /// Turns every 10 ms until nothing is left to do; the time that took.
    fn settle(b: &mut Brightness, m: &mut Monitor, from: u64) -> u64 {
        let mut now = from;
        while b.busy() {
            b.turn(now, m);
            now += 10;
            assert!(now < from + 10_000, "it never ends: {b:?}");
        }
        now
    }

    /// The octets of the messages as monitors and tools in the field exchange them.
    #[test]
    fn the_messages_are_the_ones_of_the_standard() {
        assert_eq!(question(LUMINANCE), [0x51, 0x82, 0x01, 0x10, 0xac]);
        assert_eq!(change(LUMINANCE, 50), [0x51, 0x84, 0x03, 0x10, 0x00, 0x32, 0x9a]);
        let b = [0x6e, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 0x64, 0x00, 0x32, 0xf2];
        assert_eq!(answer(&b, LUMINANCE), Ok(Answer::Value { now: 50, most: 100 }));
        let null = [0x6e, 0x80, 0xbe, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(answer(&null, LUMINANCE), Ok(Answer::Later));
    }

    #[test]
    fn a_wrong_answer_is_no_answer() {
        let good = [0x6e, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 0x64, 0x00, 0x32, 0xf2];
        for i in 0..ANSWER {
            for bit in 0..8 {
                let mut b = good;
                b[i] ^= 1 << bit;
                assert_eq!(answer(&b, LUMINANCE), Err(Error::Ddc(DdcError::Garbled)), "octet {i} bit {bit}");
            }
        }
        // whole, but of another control, of an empty range, or beyond its range
        for (at, v) in [(4, 0x12), (7, 0x00), (9, 0x65)] {
            let mut b = good;
            b[at] = v;
            b[10] = checksum(TO_HOST, &b[..10]);
            assert_eq!(answer(&b, LUMINANCE), Err(Error::Ddc(DdcError::Garbled)), "octet {at}");
        }
    }

    #[test]
    fn the_value_is_learnt_and_only_the_last_wish_is_sent() {
        let (mut b, mut m) = (Brightness::default(), Monitor::default());
        assert!(!b.want(10), "nothing is known yet");
        let at = settle(&mut b, &mut m, 1_000);
        assert_eq!(b.value(), Some((50, 100)));
        // the slider runs over thirty values within 60 ms
        m.sent.clear();
        for i in 0..30 {
            assert!(b.want(40 + i));
            b.turn(at + 1_000 + 2 * u64::from(i), &mut m);
        }
        assert_eq!(b.value(), Some((69, 100)), "everybody sees the wish at once");
        settle(&mut b, &mut m, at + 2_000);
        let changes: Vec<u8> = m.sent.iter().filter(|s| s[1] == 0x84).map(|s| s[5]).collect();
        assert_eq!((m.now, b.value()), (69, Some((69, 100))));
        assert!(changes.len() <= 3 && changes.last() == Some(&69), "{changes:?}");
        // more than the monitor can: its most
        assert!(b.want(5_000));
        settle(&mut b, &mut m, at + 5_000);
        assert_eq!(m.now, 100);
    }

    #[test]
    fn a_slow_or_wrong_monitor_gets_time_and_one_without_the_control_is_left_alone() {
        let (mut b, mut m) = (Brightness::default(), Monitor { shy: 3, ..Monitor::default() });
        settle(&mut b, &mut m, 0);
        assert_eq!(b.value(), Some((50, 100)));
        for m in [
            Monitor { without: true, ..Monitor::default() },
            Monitor { deaf: true, ..Monitor::default() },
            Monitor { wrong: Some(10), ..Monitor::default() },
            Monitor { shy: 200, ..Monitor::default() },
        ] {
            let (mut b, mut m) = (Brightness::default(), m);
            let end = settle(&mut b, &mut m, 0);
            assert!(b.value().is_none() && !b.want(20), "{:?}", b);
            let sent = m.sent.len();
            assert!(!b.turn(end + 100_000, &mut m) && m.sent.len() == sent, "never asked again");
        }
    }

    #[test]
    fn a_monitor_that_fails_later_keeps_its_control() {
        let (mut b, mut m) = (Brightness::default(), Monitor::default());
        let at = settle(&mut b, &mut m, 0);
        m.deaf = true;
        assert!(b.want(20));
        let at = settle(&mut b, &mut m, at);
        assert_eq!(b.value(), Some((50, 100)), "it was never sent");
        m.deaf = false;
        assert!(b.want(20));
        settle(&mut b, &mut m, at + 100);
        assert_eq!((m.now, b.value()), (20, Some((20, 100))));
    }
}
