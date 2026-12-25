//! Intel-WLAN: kennt der Zugangspunkt diese Station noch? Schützt er seine Verwaltungsrahmen (PMF, WPA3), fragt der
//! Treiber ihn danach, geschützt (SA Query, IEEE 802.11 11.13), und zwar
//!
//! * wenn eine ungeschützte Abmeldung ankommt: Sie kann gefälscht sein, oder der Zugangspunkt hat nach einem Neustart
//!   keinen Schlüssel mehr;
//! * wenn Daten hinausgehen und so lange ([`SILENT_MS`]) nichts mehr zurückkommt. Ein Zugangspunkt, der ohne Abmeldung
//!   neu startet, ist nach einer Sekunde mit derselben Kennung wieder da: Seine Baken kommen an, die Karte gilt als
//!   verbunden, und nichts kommt durch (N-165; am Gerät 65 s lang, bis er selbst etwas sagte);
//! * einmal zu Beginn, wenn die ersten Daten angekommen sind: Beendet wird eine stille Verbindung nur, wenn dieser
//!   Zugangspunkt solche Fragen beantwortet. Einer, der es nie tut, verlöre sonst bei jeder Stille seine Stationen.
//!
//! Bleibt die Antwort aus, endet die Verbindung, und `netd` meldet sich neu an.
//!
//! Ohne PMF gibt es die Frage nicht. Dort gilt die Abmeldung sofort, mit der ein Zugangspunkt Daten einer Station
//! beantwortet, die er nicht kennt. Einen, der auch das nicht tut, verriete nur seine Uhr, die in der Bake zurückspringt;
//! die Baken aber lässt sich der Treiber während einer Verbindung nicht geben (`FILTER_ACCEPT_BEACON`): zehnmal in der
//! Sekunde geweckt zu werden, ist dieser Fall nicht wert.

use crate::dev::{Event, Wlan};
use alloc::format;
use alloc::string::String;
use ultar_iwl::frame;

/// So oft geht eine Frage hinaus, in diesem Abstand; dann gilt sie als unbeantwortet (zusammen eine Sekunde, wie beim
/// eigenen Zugangspunkt, `ultar-netproto`).
const TIMES: u32 = 5;
const AGAIN_MS: u64 = 200;
/// So lange gehen Daten hinaus, ohne dass etwas zurückkommt, bis der Treiber von selbst fragt …
const SILENT_MS: u64 = 4_000;
/// … und so lange fragt er dann nicht wieder von selbst: Wer nur sendet, bekommt nie etwas zurück.
const EVERY_MS: u64 = 10_000;
/// So oft versucht er herauszufinden, ob dieser Zugangspunkt antwortet.
const TRIALS: u32 = 3;

/// Was die Fragen einer Verbindung ergeben haben.
#[derive(Default)]
pub struct SaQuery {
    open: Option<Question>,
    /// Dieser Zugangspunkt beantwortet solche Fragen; wie oft das noch keine Antwort ergab.
    answers: bool,
    trials: u32,
    /// Seit der letzten Frage kamen Daten von ihm.
    heard: bool,
    /// Seit wann Daten hinausgehen, ohne dass etwas zurückkam.
    silent: Option<u64>,
    /// Die letzte Frage, die der Treiber von selbst gestellt hat.
    asked: Option<u64>,
    /// Fragen und Antworten.
    count: (u16, u16),
}

/// Eine Frage, die noch keine Antwort hat.
struct Question {
    id: [u8; 2],
    /// Wie oft sie hinausging, und wann es so weit ist, das wieder zu tun oder aufzugeben.
    sent: u32,
    next: u64,
    /// Ohne Antwort ist die Verbindung zu Ende.
    ends: bool,
}

/// Was zu tun ist.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Nothing,
    /// Die Frage mit dieser Kennung senden.
    Ask([u8; 2]),
    /// Keine Antwort, obwohl er da ist.
    Mute,
    /// Keine Antwort: Er kennt diese Station nicht mehr.
    Gone,
}

impl SaQuery {
    /// Daten gingen verschlüsselt hinaus.
    pub fn sent(&mut self, now: impl FnOnce() -> u64) {
        self.silent = self.silent.or_else(|| Some(now()));
    }

    /// Daten an uns allein kamen an, mit dem Schlüssel dieser Verbindung und einer neuen Paketnummer: Der Zugangspunkt
    /// kennt uns, was immer eine ungeschützte Abmeldung sagt. (Rundrufe zählen nicht: Ihr Schlüssel gilt weiter, wenn er
    /// nur diese Station vergessen hat.)
    pub fn heard(&mut self) {
        (self.heard, self.silent) = (true, None);
        self.open = self.open.take().filter(|q| !q.ends);
    }

    /// Eine geschützte Antwort.
    pub fn answered(&mut self, id: [u8; 2]) {
        let Some(q) = self.open.take_if(|q| q.id == id) else { return };
        (self.answers, self.silent) = (true, None);
        self.count.1 = self.count.1.wrapping_add(1);
        if !q.ends {
            self.asked = None;
        }
    }

    /// Eine ungeschützte Abmeldung: glauben nur, wenn auf die Frage keine Antwort kommt (eine Frage zugleich).
    pub fn doubt(&mut self, now: u64) {
        if !self.open.as_ref().is_some_and(|q| q.ends) {
            self.ask(now, true);
        }
    }

    fn ask(&mut self, now: u64, ends: bool) -> Step {
        self.count.0 = self.count.0.wrapping_add(1);
        let id = self.count.0.to_le_bytes();
        self.open = Some(Question { id, sent: 0, next: now, ends });
        Step::Ask(id)
    }

    fn step(&mut self, now: u64) -> Step {
        if let Some(q) = &self.open {
            return match (now >= q.next, q.sent < TIMES, q.ends) {
                (false, ..) => Step::Nothing,
                (_, true, _) => Step::Ask(q.id),
                (.., ends) => {
                    self.open = None;
                    if ends { Step::Gone } else { Step::Mute }
                }
            };
        }
        if self.asked.is_some_and(|t| now < t + EVERY_MS) {
            return Step::Nothing;
        }
        let trial = !self.answers && self.trials < TRIALS && self.heard;
        if !trial && !(self.answers && self.silent.is_some_and(|t| now >= t + SILENT_MS)) {
            return Step::Nothing;
        }
        (self.asked, self.heard) = (Some(now), false);
        self.trials += u32::from(trial);
        self.ask(now, !trial)
    }

    /// Die Frage ging zur Karte (oder nicht: dann zählt der Versuch nicht).
    fn tried(&mut self, now: u64, out: bool) {
        if let Some(q) = &mut self.open {
            q.next = now + AGAIN_MS;
            q.sent += u32::from(out);
        }
    }

    /// Die Zeile für `/sys/kernel/ultar/wlan`.
    pub fn text(&self) -> String {
        format!("sa query asked {} answered {}\n", self.count.0, self.count.1)
    }
}

impl Wlan {
    /// Aus der Netzabfrage: fragen, noch einmal fragen, oder die Verbindung beenden. Während einer Suche hört der Funk
    /// auch auf anderen Kanälen; so lange wartet beides.
    pub fn sa_query_tick(&mut self) {
        let waits = self.seen.running;
        let Some(ap) = self.ap.as_mut().filter(|a| a.mfp.on && a.authorized && !waits) else { return };
        let (bssid, now) = (ap.bssid, crate::platform().now_ms());
        match ap.mfp.query.step(now) {
            Step::Nothing => {}
            Step::Ask(id) => {
                let seq = self.next_seq();
                let out = self.tx_mgmt(&frame::sa_query_ask(bssid, self.mac, seq, id)).is_ok();
                if let Some(a) = self.ap.as_mut() {
                    a.mfp.query.tried(now, out);
                }
            }
            Step::Mute => self.note("access point does not answer an sa query"),
            Step::Gone => {
                self.note("access point no longer knows this station");
                self.teardown();
                self.events.push_back(Event::Disconnected { reason: 6, by_ap: true });
            }
        }
    }
}

#[cfg(test)]
mod tests;
