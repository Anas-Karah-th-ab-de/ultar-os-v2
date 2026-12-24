//! The volume of each app (Settings › Sound): a gain per app on top of each stream's own
//! volume. The service names the holders of an app (its own socket, or its user id on a
//! profile's socket); streams opened later get the gain as well.

use super::{Engine, Holder};

impl Engine {
    /// The volume of the app behind `holders` in per mille (1000: as it plays).
    pub fn set_app_volume(&mut self, holders: &[Holder], per_mille: u16) {
        let per_mille = per_mille.min(1000);
        self.echo.app_gain.retain(|(h, _)| !holders.contains(h));
        if per_mille < 1000 {
            self.echo
                .app_gain
                .extend(holders.iter().map(|h| (h.clone(), per_mille)));
        }
        for c in self.conns.iter().filter(|c| c.voice) {
            if c.holder.as_ref().is_some_and(|h| holders.contains(h)) {
                let mix = self.outs.mix_of(&mut self.mix, c.id);
                mix.set_app_gain(c.id, per_mille);
            }
        }
    }

    /// The gain of the app `holder` (1000 for a program that is no app).
    pub(super) fn app_gain_of(&self, holder: Option<&Holder>) -> u16 {
        let Some(h) = holder else { return 1000 };
        (self.echo.app_gain.iter())
            .find(|(of, _)| of == h)
            .map_or(1000, |(_, g)| *g)
    }
}
