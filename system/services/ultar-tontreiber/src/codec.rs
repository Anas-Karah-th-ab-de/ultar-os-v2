//! The HDA card: the controller and the ways through its codec (`ultar_hda::ways`, the same as the
//! kernel driver's). What is plugged into the socket decides where it plays and what it hears, until
//! somebody chooses.

use crate::hda::{untrusted, Controller, TAG_IN, TAG_OUT};
use crate::Card;
use std::io;
use std::time::{Duration, Instant};
use ultar_hda::digital::Codec;
use ultar_hda::ways::{Chosen, Streams, Ways};
use ultar_tontreiber::FORMAT;

/// How often the socket is asked while something runs: not every codec says by itself that something
/// was plugged in.
const LOOK: Duration = Duration::from_secs(1);

impl Codec for Controller<'_> {
    fn ask(&mut self, node: u8, verb: u32) -> Option<u32> {
        self.cmd(node, verb).ok()
    }

    fn pause(&mut self, ms: u32) {
        std::thread::sleep(Duration::from_millis(ms.into()));
    }
}

/// The controller with the ways through its codec.
pub struct Hda<'a> {
    pub c: Controller<'a>,
    pub ways: Ways,
    /// Number of the choice it follows (`Chosen::number`).
    choice: u8,
    looked: Instant,
}

impl<'a> Hda<'a> {
    /// The first codec with a way out; its way in where the controller has an input stream.
    pub fn new(mut c: Controller<'a>) -> io::Result<Self> {
        let (codecs, streams) = (c.codecs, streams(&c));
        for codec in (0..15u8).filter(|n| codecs & 1 << n != 0) {
            c.codec = codec;
            if let Some(ways) = Ways::find(&mut c, streams) {
                return Ok(Self {
                    c,
                    ways,
                    choice: 0,
                    looked: Instant::now(),
                });
            }
        }
        Err(untrusted("kein codec mit ausgabeweg"))
    }

    /// Whether it records.
    pub fn records(&self) -> bool {
        self.ways.adc.is_some()
    }
}

fn streams(c: &Controller<'_>) -> Streams {
    Streams {
        format: FORMAT,
        out: TAG_OUT,
        inn: c.inn.as_ref().map(|_| TAG_IN),
    }
}

impl Card for Hda<'_> {
    fn alive(&self) -> bool {
        self.c.alive()
    }

    fn acknowledge(&self) {
        self.c.acknowledge()
    }

    fn play(&mut self, on: bool) {
        self.c.play(on)
    }

    fn record(&mut self, on: bool) {
        self.c.record(on)
    }

    fn out_room(&mut self) -> usize {
        self.c.out_room()
    }

    fn out_write(&mut self, data: &[u8]) {
        self.c.out_write(data)
    }

    fn in_read(&mut self, out: &mut [u8]) -> usize {
        self.c.in_read(out)
    }

    fn played(&self) -> u64 {
        self.c.out.pos.hw
    }

    fn place(&self) -> [u64; 4] {
        let inn = self.c.inn.as_ref().map(|s| s.pos).unwrap_or_default();
        ultar_tontreiber::place(self.c.out.pos, inn)
    }

    fn ends(&mut self, chosen: u16) -> Option<String> {
        let chosen = Chosen::of_bits(chosen);
        let mut news = false;
        if chosen.number != self.choice {
            self.choice = chosen.number;
            let (out, inn) = (Some(chosen.out), Some(chosen.inn));
            news = self.ways.choose(&mut self.c, out, inn);
        }
        // (one that does not answer is left alone: every silence holds the sound up)
        let due = self.looked.elapsed() >= LOOK && !self.c.deaf;
        if self.c.said() || due {
            self.looked = Instant::now();
            news |= self.ways.look(&mut self.c);
        }
        news.then(|| self.ways.about())
    }
}
