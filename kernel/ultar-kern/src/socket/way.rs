//! What a TCP connection knows of the way to its peer (OFFEN-PLAN 8.3): what is in flight and what
//! of it is lost, what it holds itself ahead of a gap, the timestamps and the round trip. The rules
//! are in `ultar-tcp` (`loss`, `report`, `options`, `stamp`: RFC 2018, RFC 6675, RFC 7323, RFC
//! 6298), tested there with played transfers; here are the buffer and the segments.

use super::*;
use alloc::boxed::Box;
use ultar_tcp::loss::{Flight, Loss};
use ultar_tcp::options::{self, Offer, Options, Written, MAX_BLOCKS, STAMP_LEN};
use ultar_tcp::ranges::Block;
use ultar_tcp::report::Report;
use ultar_tcp::stamp::{RoundTrip, Stamps, RTO_MIN};

/// Boxed: the table of sockets stays small, and one that only answers (a cookie, a reset) needs
/// none.
pub(super) struct Way {
    loss: Loss,
    report: Report,
    /// the timestamps, as long as both sides carry them
    stamps: Option<Stamps>,
    trip: RoundTrip,
    /// up to where we acknowledged last
    told: u32,
    widest: ultar_tcp::Widest,
}

impl Way {
    /// A new connection to `peer`. `offers`: the handshake offers SACK and timestamps.
    pub(super) fn new(peer: Ip, offers: bool) -> Option<Box<Way>> {
        let mut loss = Loss::new(SND_MAX as u32);
        loss.agree(offers);
        // the clock starts somewhere else for every peer, always at the same place for one: nobody
        // reads how long this device runs, and a peer that still remembers an earlier connection
        // sees no older time
        let stamps = offers.then(|| Stamps::new(cookie(peer, 0, 0, u64::MAX)));
        let way = Way { loss, report: Report::default(), stamps, trip: RoundTrip::default(), told: 0, widest: Default::default() };
        Some(crate::heap::kernel(|| Box::new(way)))
    }
}

impl Sock {
    /// The peer's SYN or SYN-ACK carried the options `o` (`raw`: their bytes): what both offer
    /// holds from now on.
    pub(super) fn agree(&mut self, o: &Options, raw: &[u8]) {
        self.scale = Scale::agreed(Some(RCV_SHIFT), o.scale);
        if let Some(w) = self.way.as_deref_mut() {
            w.loss.agree(o.sack_ok);
            w.stamps = w.stamps.zip(o.stamp).map(|(mut s, heard)| {
                s.start(heard.value, crate::arch::uptime_ms());
                s
            });
        }
        self.smss = self.payload(family::segment(self.rip, raw));
    }

    /// Payload of a segment that is `mss` long without its header: the timestamps take their part
    /// of it (RFC 6691).
    pub(super) fn payload(&self, mss: u32) -> u32 {
        let stamps = self.way.as_ref().is_some_and(|w| w.stamps.is_some());
        mss - if stamps { STAMP_LEN } else { 0 }
    }

    /// The options of a segment with `flags` and `data` bytes of payload that leaves now.
    pub(super) fn options(&mut self, flags: u8, data: usize) -> Written {
        let mss = family::own_mss(self.rip);
        let now = crate::arch::uptime_ms();
        let stamp = self.way.as_ref().and_then(|w| w.stamps.as_ref()).map(|s| s.out(now));
        if let Some(w) = self.way.as_deref_mut() {
            w.told = self.rcv_nxt;
        }
        if flags & SYN != 0 {
            // our SYN offers the window scale always, a SYN-ACK only when the peer's SYN did
            let scale = if flags & ACK == 0 { Some(RCV_SHIFT) } else { (self.scale != Scale::default()).then_some(self.scale.rcv) };
            let sack = self.way.as_ref().is_some_and(|w| w.loss.reports());
            return options::syn(&Offer { mss, scale, sack, stamp });
        }
        let (mut blocks, mut n) = ([(0, 0); MAX_BLOCKS], 0);
        if let Some(w) = self.way.as_deref_mut().filter(|w| w.loss.reports() && !w.report.is_empty()) {
            n = w.report.blocks(&mut blocks);
        }
        options::segment(stamp, &blocks[..n], (mss as usize).saturating_sub(data))
    }

    /// Whether a segment with `flags` that acknowledges `ack` comes from somebody who does not know
    /// where this connection stands: a SYN, or none or no possible acknowledgement (RFC 5961 §4,
    /// §5).
    pub(super) fn strange(&mut self, flags: u8, ack: u32) -> bool {
        let stands = !matches!(self.st, Tcp::SynSent | Tcp::SynRcvd | Tcp::Closed);
        let (una, nxt, window) = (self.snd_una, self.snd_nxt, self.peer_win);
        let known = self.way.as_deref_mut().is_none_or(|w| w.widest.knows(ack, una, nxt, window));
        stands && (flags & (SYN | ACK) != ACK || !known)
    }

    /// Whether a segment with the options `o` is one from an old round of the sequence numbers
    /// (PAWS); of a current one the time is remembered. `place`: where it begins and ends.
    pub(super) fn outdated(&mut self, o: &Options, place: (u32, u32)) -> bool {
        let Some(w) = self.way.as_deref_mut().filter(|_| self.st != Tcp::SynSent) else { return false };
        let (Some(s), Some(heard)) = (&mut w.stamps, o.stamp) else { return false };
        let now = crate::arch::uptime_ms();
        let old = s.old(heard.value, now);
        if !old {
            s.take(heard.value, place, w.told, now);
        }
        old
    }

    /// The segment `b` was kept ahead of the gap (`true`) or came although it was here already.
    pub(super) fn arrived(&mut self, b: Block, kept: bool) {
        if let Some(w) = self.way.as_deref_mut() {
            if kept {
                w.report.kept(self.rcv_nxt, b);
            } else {
                w.report.twice(b);
            }
        }
    }

    /// The stream reaches `rcv_nxt` now.
    pub(super) fn in_order(&mut self) {
        if let Some(w) = self.way.as_deref_mut() {
            w.report.upto(self.rcv_nxt);
        }
    }

    fn flight(&self) -> Flight {
        Flight { una: self.snd_una, end: self.snd_una.wrapping_add(self.unacked.len() as u32), smss: self.smss }
    }

    /// Bytes a write may send now: the congestion window less what is on the path, the peer's
    /// window and the send buffer less everything in flight. Nothing in flight: at least one byte,
    /// which probes a closed window (RFC 9293 §3.8.6.1). Less than a segment while data is in
    /// flight: nothing, the writer waits for the acknowledgement (no small segments, RFC 9293
    /// §3.8.6.2.1).
    pub(super) fn send_room(&self) -> usize {
        let room = self.way.as_ref().map_or(0, |w| w.loss.room(&self.flight(), self.peer_win)) as usize;
        match self.unacked.len() {
            0 => room.max(1),
            _ if room < self.smss as usize => 0,
            _ => room,
        }
    }

    /// An acknowledgement `ack` with the options `o` came in (`old_win`: the peer's window before
    /// this segment; `pure`: no data, no SYN or FIN). Frees what it acknowledges and sends again
    /// what is lost. Whether a writer has something new to see (room).
    pub(super) fn acked(&mut self, ack: u32, old_win: u32, pure: bool, o: &Options) -> bool {
        let acked = ack.wrapping_sub(self.snd_una);
        let flight = self.snd_nxt.wrapping_sub(self.snd_una);
        if acked > flight {
            return self.peer_win > old_win; // overtaken by a later one
        }
        let had_room = self.send_room() > 0;
        if acked > 0 {
            let n = (acked as usize).min(self.unacked.len());
            self.unacked.drain(..n);
            self.snd_una = ack;
            self.measured(ack, o, flight);
            self.tries = 0;
            // the retransmission timer starts again for what is still unacknowledged
            self.last_tx = crate::arch::uptime_ms();
            if self.fin_sent && self.snd_una == self.snd_nxt && self.st == Tcp::LastAck {
                self.st = Tcp::Closed;
            }
        } else if self.peer_win == 0 && !self.unacked.is_empty() {
            // the peer answers our probes of its closed window: it is alive, keep probing (at most
            // every 6.4 s) instead of giving up after eight repetitions
            self.tries = self.tries.min(4);
        }
        let duplicate = acked == 0 && pure && !self.unacked.is_empty() && self.peer_win == old_win && old_win != 0;
        let f = self.flight();
        if let Some(w) = self.way.as_deref_mut() {
            w.loss.ack(&f, acked, duplicate, o.blocks());
        }
        self.repeat();
        acked > 0 || self.peer_win > old_win || !had_room && self.send_room() > 0
    }

    /// `ack` acknowledges something for the first time: how long that took (RFC 6298 §2). With
    /// timestamps every such acknowledgement says it; without them it is the segment being timed,
    /// and an answer to a repeated one says nothing (Karn). `flight`: bytes in flight before.
    pub(super) fn measured(&mut self, ack: u32, o: &Options, flight: u32) {
        let now = crate::arch::uptime_ms();
        let timed = self.timed.filter(|t| !ultar_tcp::before(ack, t.0));
        if timed.is_some() {
            self.timed = None;
        }
        let Some(w) = self.way.as_deref_mut() else { return };
        if let (Some(s), Some(heard)) = (&w.stamps, o.stamp) {
            if let Some(ms) = s.round_trip(heard.echo, now) {
                w.trip.sample(ms, flight / (2 * self.smss.max(1)));
            }
        } else if let Some((_, sent)) = timed {
            w.trip.sample(now.saturating_sub(sent).min(60_000) as u32, 1);
        }
    }

    /// Time until the first repetition.
    pub(super) fn rto(&self) -> u64 {
        self.way.as_ref().map_or(RTO_MIN, |w| w.trip.timeout())
    }

    /// Sends again what is lost, as far as the congestion window has room.
    fn repeat(&mut self) {
        let f = self.flight();
        while let Some((from, to)) = self.way.as_deref_mut().and_then(|w| w.loss.next(&f)) {
            self.send_again(from, to.wrapping_sub(from) as usize);
        }
    }

    /// `n` bytes from sequence number `from` once more.
    fn send_again(&mut self, from: u32, n: usize) {
        let at = from.wrapping_sub(self.snd_una) as usize;
        if at + n > self.unacked.len() {
            return;
        }
        self.timed = None;
        if at == 0 {
            self.last_tx = crate::arch::uptime_ms();
        }
        let d: Vec<u8> = self.unacked.range(at..at + n).copied().collect();
        tcp_out(self, from, ACK | PSH, &d);
    }

    /// The retransmission timer ran out with data in flight: the way is congested – unless the
    /// peer's window is closed, then this is a probe of it.
    pub(super) fn timed_out(&mut self) {
        if self.peer_win == 0 {
            return self.send_again(self.snd_una, self.unacked.len().min(self.smss as usize));
        }
        let f = self.flight();
        if let Some(w) = self.way.as_deref_mut() {
            w.loss.timeout(&f);
        }
        self.repeat();
    }

    /// The segments go on with at most `mss` bytes (without header), those in flight at once.
    pub(super) fn send_smaller(&mut self, mss: u32) {
        self.smss = self.payload(mss);
        let f = self.flight();
        if let Some(w) = self.way.as_deref_mut().filter(|_| f.una != f.end) {
            w.loss.too_big(&f);
        }
        self.repeat();
    }
}
