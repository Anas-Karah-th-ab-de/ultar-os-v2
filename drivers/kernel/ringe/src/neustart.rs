//! How often a device that gave up is reset and set up again: [`VERSUCHE`] times within [`FENSTER_MS`], then no
//! more. A device that fails once a day is helped every time, one that fails at once again does not keep the
//! kernel busy.

/// Restarts within the window.
pub const VERSUCHE: usize = 3;
/// The window: ten minutes.
pub const FENSTER_MS: u64 = 600_000;

/// The times (ms since start) of the last restarts of one device.
#[derive(Clone, Copy, Default, Debug)]
pub struct Versuche {
    zeiten: [Option<u64>; VERSUCHE],
}

impl Versuche {
    /// Whether the device may be restarted at `jetzt`; `true` counts as one restart.
    pub fn noch_einmal(&mut self, jetzt: u64) -> bool {
        let frei = |z: &Option<u64>| z.is_none_or(|z| jetzt.saturating_sub(z) >= FENSTER_MS);
        match self.zeiten.iter_mut().find(|z| frei(z)) {
            Some(z) => {
                *z = Some(jetzt);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drei_versuche_dann_schluss() {
        let mut v = Versuche::default();
        assert!((0..VERSUCHE as u64).all(|i| v.noch_einmal(1000 * i)));
        assert!(!v.noch_einmal(4000));
        assert!(!v.noch_einmal(FENSTER_MS - 1));
    }

    #[test]
    fn seltene_ausfaelle_werden_immer_behandelt() {
        let mut v = Versuche::default();
        assert!((0..50).all(|tag| v.noch_einmal(tag * 86_400_000)));
    }

    #[test]
    fn nach_dem_fenster_wird_je_ein_versuch_frei() {
        let mut v = Versuche::default();
        assert!(v.noch_einmal(0) && v.noch_einmal(300_000) && v.noch_einmal(300_001));
        assert!(!v.noch_einmal(599_999));
        assert!(v.noch_einmal(FENSTER_MS));
        assert!(!v.noch_einmal(FENSTER_MS + 1));
    }
}
