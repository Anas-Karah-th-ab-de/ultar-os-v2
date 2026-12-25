//! The microphone side of the engine: who records, and one round of reading the card and
//! handing the microphone (and the echo-cancelled copy) to every recorder.

use super::{sides, Engine, Event, CHUNK, LINGER, REOPEN};
use crate::align::Ear;
use crate::capture::mono_of;
use crate::conn::{Conn, Phase};
use crate::device::Listen;
use crate::nodecards::BUILT_IN;
use crate::resample::to_i16;
use std::time::Instant;
use ultar_hal_linux::sound::node::Position;

impl Engine {
    pub(super) fn recorders(&self) -> impl Iterator<Item = &Conn> {
        self.conns.iter().filter(|c| c.records())
    }

    pub(super) fn publish_mic(&mut self) {
        let off = self.echo.mic_off;
        let mut users: Vec<String> = self
            .recorders()
            .filter(|_| !off)
            .map(|c| c.identity.clone())
            .chain(self.echo.bus_users.iter().cloned())
            .chain(self.echo.level.users.iter().cloned())
            .collect();
        users.sort();
        users.dedup();
        if users != self.echo.mic_now {
            self.echo.mic_now.clone_from(&users);
            self.events.push(Event::Mic(users));
        }
    }

    /// One round of the microphone; `far`: what the speakers played meanwhile by the clock (cards
    /// that say where they are know it better).
    pub(super) fn record(&mut self, far: Vec<f32>, now: Instant) {
        self.end_revoked();
        let any = self.recorders().next().is_some()
            || !self.echo.bus_users.is_empty()
            || self.level_watched();
        self.run_microphones(any, now);
        if !any {
            self.card.fresh = true;
            self.outs.close_call_mic();
            return;
        }
        if self.echo.mic_off {
            // what the card hears meanwhile is thrown away when the switch is on again
            self.card.fresh = true;
            self.outs.close_call_mic();
            self.feed_silence(far.len());
            return;
        }
        let Some(mic48) = self.read_card() else {
            self.lose_card(self.card.last.unwrap_or_else(Instant::now));
            return;
        };
        self.measure(&mic48);
        let echo = self.recorders().any(|c| match &c.phase {
            Phase::Open(o) => o.rec.as_ref().is_some_and(|r| r.wants_echo_path()),
            _ => false,
        });
        let (mut m16, mut f16, mut paired) = (Vec::new(), Vec::new(), false);
        if echo || !self.echo.bus_users.is_empty() {
            self.echo.mic16.process(&mic48, &mut m16);
        }
        if echo {
            let at = self.card.device.as_mut().and_then(|d| d.position());
            let played = self.far_end(Ear::Own, at, mic48.len());
            paired = played.is_some();
            let played = played.as_ref().unwrap_or(&far);
            self.echo.far16.process(played, &mut f16);
        }
        // a call may have a microphone of its own (a headset)
        let call = self.call_sound(&far, now);
        for c in &mut self.conns {
            let own = call.as_ref().filter(|_| sides::is_call(c));
            if let Phase::Open(o) = &mut c.phase {
                if let Some(rec) = o.rec.as_mut() {
                    rec.set_paired(own.map_or(paired, |s| s.paired));
                    match own {
                        Some(s) => rec.feed(&s.mic48, &s.mic16, &s.far16),
                        None => rec.feed(&mic48, &m16, &f16),
                    }
                }
            }
        }
        self.bus_chunks(&m16);
    }

    /// Runs the microphones somebody hears (`any`: the default one), and no other: the others are
    /// off, and with the person's master switch off all of them are.
    fn run_microphones(&mut self, any: bool, now: Instant) {
        let on = !self.echo.mic_off;
        if any && on {
            self.card.heard = Some(now);
        }
        let lingers = |t: Instant| now.saturating_duration_since(t) < LINGER;
        self.card.heard = self.card.heard.filter(|t| on && lingers(*t));
        let call = self.call_mic_id().filter(|_| on);
        let main_id = self.output.as_deref().unwrap_or(BUILT_IN);
        let who = Listen {
            main: self.card.heard.is_some() && self.card.deaf.is_none_or(|t| now >= t),
            own: call.as_deref() == Some(main_id),
        };
        if let Some(dev) = self.card.device.as_mut() {
            let started = dev.listen(who);
            if who.main {
                self.card.deaf = started.err().map(|_| now + REOPEN);
            }
        }
        self.outs.listen_sides(call.as_deref());
    }

    /// What the speakers of all outputs played while the microphone `ear` heard the `n` frames just
    /// read, frame for frame, found by the numbers of the cards (`mic`: where that microphone was
    /// right after). `None`: one of them does not say where it is.
    pub(super) fn far_end(
        &mut self,
        ear: Ear,
        mic: Option<Position>,
        n: usize,
    ) -> Option<Vec<f32>> {
        let mic = mic?;
        let mut far = vec![0.0; n];
        let main = self.card.device.as_mut();
        let queue = &mut self.card.queue;
        let told = main.is_none_or(|dev| queue.heard(dev.as_mut(), ear, &mic, &mut far))
            && self.outs.sides_heard(ear, &mic, &mut far);
        told.then_some(far)
    }

    /// The microphone `ear` is another one, or is read again after a pause.
    pub(super) fn forget_ear(&mut self, ear: Ear) {
        self.card.queue.forget(ear);
        self.outs.sides_forget(ear);
    }

    /// What the card heard since the last round (48 kHz, mono; empty without a card); `None`
    /// when the card is lost.
    fn read_card(&mut self) -> Option<Vec<f32>> {
        if self.card.fresh {
            self.forget_ear(Ear::Own);
        }
        let mut mic48 = Vec::new();
        let Some(dev) = self.card.device.as_mut() else {
            return Some(mic48);
        };
        let mut buf = vec![0i16; 9600];
        if self.card.fresh {
            // what piled up while nobody listened is old: it is thrown away
            for _ in 0..64 {
                if !matches!(dev.read(&mut buf), Ok(n) if n > 0) {
                    break;
                }
            }
            self.card.fresh = false;
        }
        for _ in 0..4 {
            match dev.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => mic48.extend(mono_of(&buf[..n])),
                Err(_) => return None,
            }
        }
        Some(mic48)
    }

    /// A call whose microphone is switched off sends silence, so that it does not end.
    fn feed_silence(&mut self, frames: usize) {
        let (mic48, mic16) = (vec![0.0; frames], vec![0.0; frames / 3]);
        for c in &mut self.conns {
            if let Phase::Open(o) = &mut c.phase {
                if let Some(rec) = o.rec.as_mut() {
                    rec.feed(&mic48, &mic16, &mic16);
                }
            }
        }
    }

    /// The microphone (16 kHz) in chunks for the bus topic, while somebody asked for it.
    fn bus_chunks(&mut self, m16: &[f32]) {
        if self.echo.bus_users.is_empty() {
            return;
        }
        self.echo.bus_acc.extend(to_i16(m16));
        while self.echo.bus_acc.len() >= CHUNK {
            let chunk: Vec<i16> = self.echo.bus_acc.drain(..CHUNK).collect();
            self.events.push(Event::Chunk(chunk));
        }
    }
}
