//! Was zwischen `netd` und der Karte als Zugangspunkt hin- und hergeht.

use alloc::vec::Vec;
use ultar_iwl::Mac;

/// Was `netd` von der Karte als Zugangspunkt verlangt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// Ein Netz auf `channel` mit dieser Bake (vor und hinter der Belegungskarte).
    Start { channel: u8, interval: u16, dtim: u8, head: Vec<u8>, tail: Vec<u8> },
    /// Das Netz endet, die Karte ist wieder Station.
    Stop,
    /// Diesen Verwaltungsrahmen senden. Ob er unter dem Schlüssel des Gastes geht, entscheidet wie bei
    /// Linux der Treiber: wenn der Schutz vereinbart und der Schlüssel da ist.
    Frame { frame: Vec<u8> },
    /// Platz für eine Station, die sich angemeldet hat; ihre Daten gehen noch nicht durch.
    Station(Asked),
    /// Ein Schlüssel: eines Gastes oder für alle (Nummer 1–2 Daten, 4–5 Verwaltungsrahmen).
    Key { station: Option<Mac>, idx: u8, key: [u8; 16] },
    /// Die Daten des Gastes gehen durch.
    Open { station: Mac },
    /// Der Gast ist weg.
    Gone { station: Mac },
}

/// Eine Station mit dem, was ihre Anmeldung sagte.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Asked {
    pub mac: Mac,
    pub aid: u16,
    pub qos: bool,
    pub protects: bool,
    pub rates: Vec<u8>,
    pub ht: Option<[u8; 26]>,
    pub vht: Option<[u8; 12]>,
}

/// Ein Gast, wie ihn `netd` sieht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub mac: Mac,
    /// Seit wann nichts mehr von ihm kam (ms).
    pub idle_ms: u32,
    pub signal_dbm: i8,
    pub open: bool,
}
