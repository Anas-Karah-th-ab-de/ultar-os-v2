//! A USB sound card (USB Audio Class 1.0 and 2.0, PCM 16 bit, 2.0 also 24/32 bit: headset, USB
//! speaker, USB DAC, microphone) behind the
//! controller. Its node stays in the kernel (`/dev/ultar/pcm-usb0`, `mic-usb0` without an output)
//! behind the sound bridge of the device handle (`UPCI_SND_*`); this process only moves sound. Up to
//! [`MAX_CARDS`] cards per controller, each under its own number in the bridge's requests (the kernel
//! names the nodes `pcm-usb<N>`; before HW-13 part 2 only the first card was served and a headset
//! behind a webcam stayed without a driver).
//!
//! * Plugged in: the descriptors are read (`ultar_uac::desc`), a class 2.0 card is asked for the
//!   rates of its clocks (RANGE, `ultar_uac::v2`), one that starts muted or at no volume is opened
//!   (`ultar_uac::units`), and the card is announced.
//! * While a program holds a direction of the node (it plays, it records): that isochronous
//!   endpoint is configured, its alternate setting selected, the rate set where the card has a
//!   control for it, and [`TDS`] transfers stay queued. Without sound to play a packet carries
//!   silence. A direction nobody holds is off: no microphone runs for nobody.
//! * Playing: what the program wrote is fetched (48 kHz stereo), converted to the card's rate and
//!   format and waits for its packets, at most [`AHEAD_MS`] ahead.
//! * Recording: every packet is converted to 48 kHz stereo and handed to the kernel once per turn
//!   of the loop.
//! * An asynchronous output of class 2.0 with a feedback endpoint: [`FB_TDS`] feedback transfers
//!   stay queued, and the packets follow the rate the card asks for (`pace::feedback_rate`).

use crate::arena::{Ring, PAGE};
use crate::geraete::{known, Usb, UsbDevice};
use crate::ton_rueck::{Fb, FB_SLOT, FB_TDS};
use crate::xhci::Controller;
use std::collections::VecDeque;
use std::io;
use ultar_hal_pci::{Held, MAX_SOUND_IO};
use ultar_uac::conv::{self, Resampler};
use ultar_uac::desc::{self, Choice, Layout};
use ultar_uac::pace::{interval_us, Pacer};
use ultar_uac::{units, v2, SYSTEM_FRAME, SYSTEM_RATE};
use ultar_usbtreiber::{iso_interval, trb, Event};

#[path = "ton_name.rs"]
mod name;
#[path = "ton_ort.rs"]
mod ort;

/// Isochronous transfer block; its flags: interrupt on completion, interrupt on a short packet,
/// start as soon as possible.
pub(crate) const TRB_ISOCH: u32 = 5;
pub(crate) const IOC: u32 = 1 << 5;
pub(crate) const ISP: u32 = 1 << 2;
pub(crate) const SIA: u32 = 1 << 31;
/// Transfers queued per direction while the node is open (at full speed 32 ms of sound).
const TDS: usize = 32;
/// Most pages of packets per direction.
const PAGES_MAX: usize = 16;
/// How far the sound fetched may run ahead of the card (milliseconds).
const AHEAD_MS: usize = 100;
/// Recorded sound kept for the kernel when it takes none (bytes, ≈ 341 ms).
const KEEP: usize = 64 * 1024;
/// "Set current value" of the sampling frequency control of an endpoint (Audio 1.0 §5.2.3.2.3.1).
const SET_CUR: u8 = 0x01;
const SAMPLING_FREQ: u16 = 0x0100;
/// Completion codes: ring underrun (playing), ring overrun (recording).
const UNDERRUN: u32 = 14;
const OVERRUN: u32 = 15;
/// Sound cards served per controller (the kernel's bridge has four USB places in all).
pub(crate) const MAX_CARDS: u8 = 4;

/// One running direction.
struct Dir {
    choice: Choice,
    dci: u32,
    ring: Ring,
    pacer: Pacer,
    resampler: Resampler,
    /// Pages holding the packets; each packet has `room` bytes in them.
    pages: Vec<usize>,
    room: usize,
    tds: usize,
    /// Queued transfers `(address of the block, packet)`, oldest first.
    inflight: VecDeque<(u64, usize)>,
    /// Playing: sound in the card's format waiting for its packets.
    queue: VecDeque<u8>,
    /// Transfers completed, lost or with an error, packets of silence sent.
    seen: [u32; 3],
    /// For the place of the stream: playing, frames of the card in every packet queued so far and
    /// in each packet; recording, frames (48 kHz) that came so far.
    moved: u64,
    frames: Vec<u32>,
    /// Asynchronous output: the card's feedback endpoint.
    fb: Option<Fb>,
}

impl Dir {
    fn new(ch: &Choice, dci: u32, ring: Ring, speed: u32) -> Dir {
        let records = ch.alt.records();
        let us = interval_us(ch.alt.interval, speed >= 3);
        let (from, to) = if records {
            (ch.rate, SYSTEM_RATE)
        } else {
            (SYSTEM_RATE, ch.rate)
        };
        let packet = Self::packet_of(ch);
        let room = packet.next_power_of_two().min(PAGE);
        let tds = TDS.min(PAGES_MAX * (PAGE / room));
        Dir {
            choice: ch.clone(),
            dci,
            ring,
            pacer: Pacer::new(ch.rate, us),
            resampler: Resampler::new(from, to),
            pages: Vec::new(),
            room,
            tds,
            inflight: VecDeque::new(),
            queue: VecDeque::new(),
            seen: [0; 3],
            moved: 0,
            frames: vec![0; tds],
            fb: None,
        }
    }

    /// Bytes of the largest packet: one per service interval, times the high-speed multiplier.
    fn packet_of(ch: &Choice) -> usize {
        let mps = usize::from(ch.alt.mps);
        ((mps & 0x7ff) * ((mps >> 11 & 3) + 1)).clamp(4, PAGE)
    }

    fn pages_needed(&self) -> usize {
        self.tds.div_ceil(PAGE / self.room)
    }

    /// Arena offset of packet `i`.
    fn place(&self, i: usize) -> usize {
        let per_page = PAGE / self.room;
        self.pages[i / per_page] + i % per_page * self.room
    }

    /// Fills packet `i` with the next piece of sound (silence where none waits) and queues it.
    fn arm_out(&mut self, c: &Controller, i: usize) {
        let frame = self.choice.alt.frame().max(1);
        let most = Self::packet_of(&self.choice) / frame * frame;
        let len = (self.pacer.frames() * frame).min(most);
        let have = self.queue.len().min(len);
        let mut b = [0u8; PAGE];
        for (to, from) in b.iter_mut().zip(self.queue.drain(..have)) {
            *to = from;
        }
        if have < len {
            self.seen[2] += 1;
        }
        self.frames[i] = (len / frame) as u32;
        self.moved += u64::from(self.frames[i]);
        let at = self.place(i);
        c.a.write(at, &b[..len]);
        let control = TRB_ISOCH << 10 | IOC | SIA;
        let t = self.ring.push(&c.a, (c.a.addr(at), len as u32, control));
        self.inflight.push_back((t, i));
    }

    /// Queues packet `i` for recording (a short packet is the normal case).
    fn arm_in(&mut self, c: &Controller, i: usize) {
        let len = Self::packet_of(&self.choice) as u32;
        let control = TRB_ISOCH << 10 | IOC | ISP | SIA;
        let t = self
            .ring
            .push(&c.a, (c.a.addr(self.place(i)), len, control));
        self.inflight.push_back((t, i));
    }

    fn arm(&mut self, c: &Controller, i: usize) {
        if self.choice.alt.records() {
            self.arm_in(c, i)
        } else {
            self.arm_out(c, i)
        }
    }

    /// Converts what packet `i` brought (`got` bytes) to the system's format into `out`.
    fn keep(&mut self, c: &Controller, i: usize, got: usize, out: &mut Vec<u8>) {
        let mut wire = vec![0u8; got.min(Self::packet_of(&self.choice))];
        if !c.a.read(self.place(i), &mut wire) {
            return;
        }
        let mut system = Vec::new();
        self.resampler.run(
            &conv::from_wire_as(&wire, self.choice.alt.channels, self.choice.alt.subslot),
            &mut system,
        );
        let mut bytes = Vec::new();
        conv::bytes_of(&system, &mut bytes);
        self.moved += (bytes.len() / SYSTEM_FRAME) as u64;
        // when the kernel takes nothing the oldest part goes, never the newest
        let over = (out.len() + bytes.len()).saturating_sub(KEEP);
        out.drain(..over.min(out.len()));
        out.extend(bytes.iter().take(KEEP));
    }

    /// Fetches what the program wrote to card `no` until [`AHEAD_MS`] of sound wait.
    fn feed(&mut self, c: &Controller, no: u8) {
        let want = self.choice.rate as usize * self.choice.alt.frame() * AHEAD_MS / 1000;
        let mut buf = [0u8; PAGE];
        while self.queue.len() < want {
            let Ok(Some(n)) = c.dev.snd_fetch_n(no, &mut buf) else {
                break;
            };
            let mut card = Vec::new();
            self.resampler
                .run(&conv::frames_of(&buf[..n.min(PAGE)]), &mut card);
            let mut wire = Vec::new();
            let alt = &self.choice.alt;
            conv::to_wire_as(&card, alt.channels, alt.subslot, &mut wire);
            self.queue.extend(wire);
        }
    }
}

pub(crate) struct Sound {
    /// This process's number of the card in the bridge's requests.
    pub(crate) no: u8,
    layout: Layout,
    play: Option<Dir>,
    record: Option<Dir>,
    /// Recorded sound not yet handed to the kernel.
    recorded: Vec<u8>,
    /// Directions whose start failed while they are held: not tried again before they are let go.
    refused: Held,
}

impl Sound {
    pub(crate) fn has(&self, dci: u32) -> bool {
        self.dirs()
            .any(|d| d.dci == dci || d.fb.as_ref().is_some_and(|f| f.dci == dci))
    }

    fn dirs(&self) -> impl Iterator<Item = &Dir> {
        self.play.iter().chain(self.record.iter())
    }

    fn running(&self) -> bool {
        self.play.is_some() || self.record.is_some()
    }

    /// Every page of the arena the card holds.
    pub(crate) fn pages(&self) -> Vec<usize> {
        let of = |d: &Dir| {
            let fb = d.fb.iter().flat_map(|f| [f.page, f.ring.page]);
            d.pages
                .iter()
                .copied()
                .chain([d.ring.page])
                .chain(fb)
                .collect::<Vec<_>>()
        };
        self.dirs().flat_map(of).collect()
    }

    /// A transfer of one of its endpoints ended: take or refill it and queue it again.
    pub(crate) fn done(&mut self, c: &Controller, slot: u32, e: &Event) {
        if let Some(p) = self.play.as_mut() {
            if p.fb.as_ref().is_some_and(|f| f.dci == e.ep()) {
                return p.feedback(c, slot, e);
            }
        }
        let records = self.record.as_ref().is_some_and(|d| d.dci == e.ep());
        let d = if records {
            self.record.as_mut()
        } else {
            self.play.as_mut().filter(|d| d.dci == e.ep())
        };
        let Some(d) = d else { return };
        let Some(at) = d.inflight.iter().position(|t| t.0 == e.param) else {
            // the ring ran empty before its blocks were queued again: they wait, go on
            if matches!(e.code(), UNDERRUN | OVERRUN) {
                d.seen[1] += 1;
                c.doorbell(slot, d.dci);
            }
            return;
        };
        // blocks before it ended without a report of their own (missed service): queue them again
        for k in 0..=at {
            let Some((_, i)) = d.inflight.pop_front() else {
                break;
            };
            let ok = k == at && e.ok();
            d.seen[if ok { 0 } else { 1 }] += 1;
            if ok && records {
                let got = Dir::packet_of(&d.choice).saturating_sub(e.left() as usize);
                d.keep(c, i, got, &mut self.recorded);
            }
            d.arm(c, i);
        }
        c.doorbell(slot, d.dci);
    }

    /// Hands recorded sound to the kernel and fetches sound to play.
    fn pump(&mut self, c: &Controller) {
        if let Some(d) = self.play.as_mut() {
            d.feed(c, self.no);
        }
        for piece in self.recorded.chunks(MAX_SOUND_IO) {
            if c.dev.snd_deliver_n(self.no, piece).is_err() {
                break;
            }
        }
        self.recorded.clear();
        self.tell_place(c);
    }
}

impl Usb<'_> {
    /// One class request with its data; what the card answers (nothing to data towards it).
    fn class_request(
        &mut self,
        d: &mut UsbDevice,
        req: v2::Request,
        data: &[u8],
    ) -> Option<Vec<u8>> {
        // both pass through the device's page
        self.c.a.write(d.buf, &data[..data.len().min(PAGE)]);
        let got = self.control(d, req)?.min(usize::from(req.4)).min(PAGE);
        let mut answer = vec![0u8; if req.0 & 0x80 != 0 { got } else { 0 }];
        self.c.a.read(d.buf, &mut answer).then_some(answer)
    }

    /// Announces the sound card of the configuration `cd`, if it has one: what to say in the log.
    pub(crate) fn sound_attach(&mut self, d: &mut UsbDevice, cd: &[u8]) -> Option<String> {
        let ask = |clock: &v2::Clock| self.class_request(d, v2::range_request(clock), &[]);
        let layout = desc::layout_with(cd, ask)?;
        let opened = units::open_ways(cd, &layout, |req, data| self.class_request(d, req, data));
        let taken: Vec<u8> = self
            .devs
            .iter()
            .filter_map(|o| o.sound.as_ref().map(|s| s.no))
            .collect();
        let Some(no) = free_number(&taken) else {
            return Some(format!(
                "tonkarte (mehr als {MAX_CARDS} werden nicht bedient)"
            ));
        };
        let rate = |c: &Option<Choice>| c.as_ref().map_or(0, |c| c.rate);
        let (plays, records) = (rate(&layout.play), rate(&layout.record));
        let node = match self.c.dev.snd_attach_usb_n(no, plays > 0, records > 0) {
            Ok(n) => n,
            Err(e) => return Some(format!("tonkarte (nicht angemeldet: {e})")),
        };
        self.sound_name(d, no);
        // the kernel chooses the node's number; its name as the kernel gives it
        let node = format!("{}-usb{node}", if plays > 0 { "pcm" } else { "mic" });
        d.sound = Some(Sound {
            no,
            layout,
            play: None,
            record: None,
            recorded: Vec::new(),
            refused: Held::default(),
        });
        Some(format!(
            "tonkarte {node} (ausgabe {plays} hz, eingabe {records} hz, 0: keine; {opened})"
        ))
    }

    /// Starts or stops the streams as a program opens or closes the node; while they run, moves
    /// sound between the card and the kernel.
    pub fn sound(&mut self) {
        let cards: Vec<u8> = self
            .devs
            .iter()
            .filter_map(|d| d.sound.as_ref().map(|s| s.no))
            .collect();
        for no in cards {
            self.sound_card(no);
        }
    }

    /// [`Self::sound`] for this process's card `no`.
    fn sound_card(&mut self, no: u8) {
        let Some(i) = self
            .devs
            .iter()
            .position(|d| d.sound.as_ref().is_some_and(|s| s.no == no))
        else {
            return;
        };
        let held = self.c.dev.snd_held_n(no).unwrap_or_default();
        let Some(s) = self.devs[i].sound.as_mut() else {
            return;
        };
        s.refused.plays &= held.plays;
        s.refused.records &= held.records;
        // a direction the card does not have, or that did not start, is none to run
        let want = Held {
            plays: held.plays && s.layout.play.is_some() && !s.refused.plays,
            records: held.records && s.layout.record.is_some() && !s.refused.records,
        };
        let runs = Held {
            plays: s.play.is_some(),
            records: s.record.is_some(),
        };
        if want != runs {
            let mut d = self.devs.swap_remove(i);
            self.sound_stop(&mut d, runs, want);
            self.sound_start(&mut d, runs, want);
            self.devs.push(d);
            // what came for its other endpoints meanwhile goes where it belongs
            let devs = &self.devs;
            self.c.reclaim(&|s, e| known(devs, s, e));
        }
        if let Some(s) = self
            .devs
            .iter_mut()
            .find_map(|d| d.sound.as_mut().filter(|s| s.no == no))
        {
            s.pump(&self.c);
        }
    }

    /// Starts the directions of `want` that do not run yet.
    fn sound_start(&mut self, d: &mut UsbDevice, runs: Held, want: Held) {
        let Some(layout) = d.sound.as_ref().map(|s| s.layout.clone()) else {
            return;
        };
        let mut start = |wanted: bool, ch: &Option<Choice>, what: &str| {
            let dir = self.sound_dir(d, ch.as_ref().filter(|_| wanted)?);
            dir.map_err(|e| ultar_hal_pci::meldung!("usbtreiber: tonkarte: {what}: {e}"))
                .ok()
        };
        let (plays, records) = (want.plays && !runs.plays, want.records && !runs.records);
        let mut play = start(plays, &layout.play, "ausgabe");
        let mut record = start(records, &layout.record, "eingabe");
        let Some(s) = d.sound.as_mut() else { return };
        s.refused.plays |= plays && play.is_none();
        s.refused.records |= records && record.is_none();
        if let Some(p) = play.as_mut() {
            p.feed(&self.c, s.no);
        }
        let started = [(play.as_mut(), "ausgabe"), (record.as_mut(), "eingabe")];
        for (dir, what) in started.into_iter().filter_map(|(d, w)| d.map(|d| (d, w))) {
            for i in 0..dir.tds {
                dir.arm(&self.c, i);
            }
            self.c.doorbell(d.slot, dir.dci);
            if let Some(fb) = dir.fb.as_mut() {
                (0..FB_TDS).for_each(|i| fb.arm(&self.c, i));
                self.c.doorbell(d.slot, fb.dci);
            }
            let rate = dir.choice.rate;
            ultar_hal_pci::meldung!("usbtreiber: tonkarte laeuft: {what} {rate} hz");
        }
        if plays {
            s.play = play;
        }
        if records {
            s.record = record;
            s.recorded.clear();
        }
    }

    /// Configures the endpoint of one direction, selects its alternate setting and sets its rate.
    fn sound_dir(&mut self, d: &mut UsbDevice, ch: &Choice) -> io::Result<Dir> {
        let records = ch.alt.records();
        let dci = (ch.alt.ep as u32 & 0xf) * 2 + records as u32;
        let mut dir = Dir::new(ch, dci, Ring::new(&mut self.c.a)?, d.speed);
        for _ in 0..dir.pages_needed() {
            match self.c.a.page() {
                Ok(p) => dir.pages.push(p),
                Err(e) => {
                    self.sound_release(&dir);
                    return Err(e);
                }
            }
        }
        let kind = if records { 5 } else { 1 };
        let iv = iso_interval(d.speed, ch.alt.interval);
        self.endpoint_context(d, (dci, dir.ring.page, iv, ch.alt.mps as u32, kind), None);
        if self
            .command(self.c.a.addr(d.inp), trb::CONFIG_EP << 10 | d.slot << 24)
            .is_none()
        {
            self.sound_release(&dir);
            return Err(io::Error::other("endpunkt einrichten fehlgeschlagen"));
        }
        if !records {
            self.sound_feedback(d, &mut dir);
        }
        let set = (0x01, 11, ch.alt.alt as u16, ch.alt.iface as u16, 0);
        if self.control(d, set).is_none() {
            if let Some(fb) = dir.fb.as_ref() {
                self.drop_endpoint(d, fb.dci);
            }
            self.drop_endpoint(d, dci);
            self.sound_release(&dir);
            return Err(io::Error::other("einstellung waehlen fehlgeschlagen"));
        }
        // class 2.0: the selector on the way, then the clock's rate (a refusal keeps its rate)
        if let Some(clock) = ch.alt.clock {
            if let Some((req, pin)) = v2::selector_request(&clock) {
                self.class_request(d, req, &[pin]);
            }
            if clock.programmable {
                self.class_request(d, v2::set_rate_request(&clock), &v2::rate_bytes(ch.rate));
            }
        } else if ch.alt.rate_control {
            // a card that refuses keeps the rate its descriptor names
            let req = (0x22, SET_CUR, SAMPLING_FREQ, ch.alt.ep as u16, 3);
            self.class_request(d, req, &desc::rate_bytes(ch.rate));
        }
        Ok(dir)
    }

    /// Stops the running directions that are not in `want`.
    fn sound_stop(&mut self, d: &mut UsbDevice, runs: Held, want: Held) {
        let Some(s) = d.sound.as_mut() else { return };
        let play = s.play.take_if(|_| runs.plays && !want.plays);
        let record = s.record.take_if(|_| runs.records && !want.records);
        let dirs: Vec<Dir> = [play, record].into_iter().flatten().collect();
        for dir in dirs {
            ultar_hal_pci::meldung!(
                "usbtreiber: tonkarte endpunkt {} steht: {} uebertragungen, {} verloren oder mit fehler, {} mit stille",
                dir.dci, dir.seen[0], dir.seen[1], dir.seen[2]
            );
            if let Some(fb) = dir.fb.as_ref() {
                self.drop_endpoint(d, fb.dci);
            }
            self.drop_endpoint(d, dir.dci);
            self.control(d, (0x01, 11, 0, dir.choice.alt.iface as u16, 0));
            self.sound_release(&dir);
        }
    }

    /// Stops the endpoint `dci` with what is still queued on it, then Configure Endpoint with only
    /// its drop flag. The device is told afterwards (SET_INTERFACE): it takes the endpoint away.
    pub(crate) fn drop_endpoint(&mut self, d: &UsbDevice, dci: u32) {
        self.command(0, trb::STOP_EP << 10 | dci << 16 | d.slot << 24);
        let a = &self.c.a;
        a.zero(d.inp);
        a.w32(d.inp, 1 << dci);
        a.w32(d.inp + 4, 1);
        let sc = self.ictx(d.inp, 1);
        for w in 0..4 {
            a.w32(sc + w * 4, a.r32(d.out + w * 4));
        }
        self.command(self.c.a.addr(d.inp), trb::CONFIG_EP << 10 | d.slot << 24);
    }

    fn sound_release(&mut self, dir: &Dir) {
        let fb = dir.fb.iter().flat_map(|f| [f.page, f.ring.page]);
        for page in dir.pages.iter().copied().chain([dir.ring.page]).chain(fb) {
            self.c.a.release(page);
        }
    }

    /// Adds the feedback endpoint of an asynchronous output; without it (none named, no memory,
    /// refused) the output runs at the nominal rate.
    fn sound_feedback(&mut self, d: &mut UsbDevice, dir: &mut Dir) {
        let Some((addr, mps, interval)) = dir.choice.alt.feedback else {
            return;
        };
        let dci = (addr as u32 & 0xf) * 2 + 1;
        let Ok(ring) = Ring::new(&mut self.c.a) else {
            return;
        };
        let Ok(page) = self.c.a.page() else {
            return self.c.a.release(ring.page);
        };
        let iv = iso_interval(d.speed, interval);
        self.endpoint_context(d, (dci, ring.page, iv, mps as u32, 5), None);
        let done = self.command(self.c.a.addr(d.inp), trb::CONFIG_EP << 10 | d.slot << 24);
        if done.is_none() {
            ultar_hal_pci::meldung!(
                "usbtreiber: tonkarte: rueckmeldung nicht eingerichtet, ausgabe mit nennrate"
            );
            self.c.a.release(ring.page);
            return self.c.a.release(page);
        }
        dir.fb = Some(Fb {
            dci,
            ring,
            page,
            packet: usize::from(mps & 0x7ff).clamp(3, FB_SLOT),
            high_speed: d.speed >= 3,
            inflight: VecDeque::new(),
        });
    }
}

/// The lowest card number not in `taken`, below [`MAX_CARDS`].
fn free_number(taken: &[u8]) -> Option<u8> {
    (0..MAX_CARDS).find(|n| !taken.contains(n))
}

#[cfg(test)]
mod card_number_tests {
    use super::*;

    #[test]
    fn a_second_and_third_card_get_their_own_numbers_up_to_four() {
        assert_eq!(free_number(&[]), Some(0));
        assert_eq!(free_number(&[0]), Some(1));
        assert_eq!(free_number(&[0, 2]), Some(1));
        assert_eq!(free_number(&[1, 0, 2]), Some(3));
        assert_eq!(free_number(&[0, 1, 2, 3]), None);
    }
}
