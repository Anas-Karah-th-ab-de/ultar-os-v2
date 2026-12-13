//! The sealed control channel of a DL3 dock after the key exchange: the clear arm frames, the
//! first sealed message, and the dock-wide initialisation. Every message takes the next counter
//! and advances the block number by its length; what the dock answers is opened and checked.

use super::super::Hc;
use super::ake::Session;
use super::Link;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_dl3::seal;

/// Connectors of a DL-3x00 chip.
pub(super) const CONNECTORS: u8 = 2;

/// The running state of the channel.
pub(in super::super) struct Channel {
    key: [u8; 16],
    riv: [u8; 8],
    /// Counter of the next message (continues the steps of the key exchange).
    pub counter: u16,
    /// Block number of the next message.
    seq: u32,
    /// How long an answer is waited for after a message (ms).
    pub wait: u64,
    /// Log every answer (while a mode is set).
    pub verbose: bool,
}

/// One opened answer of the dock.
pub(super) struct Answer {
    pub id: u16,
    pub sub: u16,
    pub counter: u16,
    pub body: Vec<u8>,
}

fn token() -> [u8; 10] {
    let (a, b) = (
        crate::arch::zufall().to_le_bytes(),
        crate::arch::zufall().to_le_bytes(),
    );
    core::array::from_fn(|i| if i < 8 { a[i] } else { b[i - 8] })
}

impl Channel {
    pub(super) fn new(session: &Session) -> Self {
        Self {
            key: session.key,
            riv: session.riv_out,
            counter: session.step as u16,
            seq: 0,
            wait: 10,
            verbose: false,
        }
    }

    /// Seal and send `content` (bytes 4..6 get the counter), then take what the dock answers
    /// within a few short waits.
    pub(super) fn send(
        &mut self,
        hc: &mut Hc,
        link: &mut Link,
        content: &mut [u8],
    ) -> Result<Vec<Answer>, String> {
        content[4..6].copy_from_slice(&self.counter.to_le_bytes());
        link.send(hc, &seal::seal(&self.key, &self.riv, self.seq, content))?;
        self.counter = self.counter.wrapping_add(1);
        self.seq = self.seq.wrapping_add(seal::blocks(content.len()));
        let wait = self.wait;
        Ok(self.drain(hc, link, wait))
    }

    /// The usual 32-byte message.
    pub(super) fn say(
        &mut self,
        hc: &mut Hc,
        link: &mut Link,
        id: u16,
        sub: u16,
        fixed: &[u8],
    ) -> Result<Vec<Answer>, String> {
        let mut m = seal::message(id, sub, 0, fixed, &token());
        self.send(hc, link, &mut m)
    }

    /// Everything the dock has to say until it is quiet for `ms`.
    pub(super) fn drain(&mut self, hc: &mut Hc, link: &mut Link, ms: u64) -> Vec<Answer> {
        let mut out = Vec::new();
        for _ in 0..16 {
            let Some(f) = link.recv(hc, ms) else { break };
            match seal::open(&self.key, &self.riv, &f) {
                Some(p) if p.len() >= 6 => {
                    let word = |at: usize| u16::from_le_bytes([p[at], p[at + 1]]);
                    if word(2) == 0x0c {
                        // the dock's own log line: what it does and what it refuses
                        let line: String = p[8..]
                            .iter()
                            .filter(|b| (0x20..0x7f).contains(*b))
                            .map(|b| *b as char)
                            .collect();
                        if line.len() >= 4 {
                            crate::kprintln!("[dl3] dock: {line}");
                        }
                    } else if self.verbose {
                        let mut tail = String::new();
                        for b in p.iter().skip(22).take(14) {
                            tail += &alloc::format!(" {b:02x}");
                        }
                        crate::kprintln!(
                            "[dl3] < {:#x}/{:#x}#{} ({}){tail}",
                            word(0),
                            word(2),
                            word(4),
                            p.len()
                        );
                    }
                    out.push(Answer {
                        id: word(0),
                        sub: word(2),
                        counter: word(4),
                        body: p,
                    });
                }
                _ => crate::kprintln!(
                    "[dl3] a frame of {} bytes (sub {:#x}) does not open",
                    f.len(),
                    f.get(8).copied().unwrap_or(0)
                ),
            }
        }
        out
    }
}

fn note(what: &str, answers: &[Answer]) -> usize {
    let mut line = String::new();
    for a in answers.iter().take(8) {
        line += &alloc::format!(" {:#x}/{:#x}#{}({})", a.id, a.sub, a.counter, a.body.len());
    }
    crate::kprintln!(
        "[dl3] {what}:{}",
        if line.is_empty() { " no answer" } else { &line }
    );
    answers.len()
}

/// Arm the channel and say the first sealed messages; returns how many answers verified.
pub(super) fn open(hc: &mut Hc, link: &mut Link, ch: &mut Channel) -> Result<usize, String> {
    link.send(hc, &seal::ARM)?;
    let mut hello = ch.say(hc, link, 0x14, 0, &[])?;
    // the first answer may take longer than the short waits of a running session
    hello.extend(ch.drain(hc, link, 80));
    let mut n = note("hello", &hello);
    let a = ch.say(hc, link, 0x14, 0x30, &[])?;
    n += note("init 14/30", &a);
    let a = ch.say(hc, link, 0x15, 0x0b, &[1])?;
    n += note("init 15/0b", &a);
    for connector in 0..CONNECTORS {
        let a = ch.say(hc, link, 0x16, 0x2a, &[connector, 1])?;
        n += note("init 16/2a", &a);
    }
    let rest = ch.drain(hc, link, 10);
    n += note("after init", &rest);
    Ok(n)
}
