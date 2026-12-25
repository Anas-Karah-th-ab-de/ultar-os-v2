//! What both shells show of the helper over everything (OFFEN-PLAN 5.4): when the edges of the
//! screen glow, and where its figure is. The compositor draws the glow
//! (`ultar_surface::proto::HelperSign`); the figure is a popup of a panel.

use std::collections::BTreeMap;
use ultar_bus::messages::voice::Phase;
use ultar_surface::proto::Glow;
use ultar_ui::geom::Size;
use ultar_ui::widgets::FIGURE_EDGE;

/// A request asked elsewhere of whose end nothing was heard for this long no longer counts
/// (milliseconds): the helper that worked on it is gone.
pub const FORGOTTEN_MS: u64 = 15 * 60_000;

/// What the glow is decided from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Glowing {
    /// The person switched it off (`assistant.glow`).
    hidden: bool,
    /// Voice control records a request, or writes it down.
    voice: Glow,
    /// Requests asked elsewhere (by voice, on another device) that run, and since when.
    elsewhere: BTreeMap<u64, u64>,
    /// What the compositor was told last.
    told: Option<Glow>,
}

impl Glowing {
    /// `assistant.glow`.
    pub fn set_on(&mut self, on: bool) {
        self.hidden = !on;
    }

    /// What voice control does now (`voice.state`): it records a request, or writes it down;
    /// waiting for the wake word is no glow.
    pub fn set_voice(&mut self, phase: Phase) {
        self.voice = match phase {
            Phase::Recording => Glow::Listens,
            Phase::Thinking => Glow::Works,
            _ => Glow::Off,
        };
    }

    /// The request `id` of the helper runs, or ended.
    pub fn request(&mut self, id: u64, runs: bool, now: u64) {
        if runs {
            self.elsewhere.entry(id).or_insert(now);
        } else {
            self.elsewhere.remove(&id);
        }
    }

    /// The glow at `now`; `own`: the helper works on a request of this shell.
    pub fn at(&self, own: bool, now: u64) -> Glow {
        let runs = |since: &u64| now < since.saturating_add(FORGOTTEN_MS);
        if self.hidden {
            Glow::Off
        } else if self.voice == Glow::Listens {
            Glow::Listens
        } else if own || self.voice == Glow::Works || self.elsewhere.values().any(runs) {
            Glow::Works
        } else {
            Glow::Off
        }
    }

    /// What the compositor has to be told now (`None`: it knows).
    pub fn change(&mut self, own: bool, now: u64) -> Option<Glow> {
        let glow = self.at(own, now);
        (self.told != Some(glow)).then(|| {
            self.told = Some(glow);
            glow
        })
    }

    /// The word did not reach the compositor: it is told again.
    pub fn not_told(&mut self) {
        self.told = None;
    }
}

/// Distance of the figure from the screen's edges and from the panels.
pub const INSET: f32 = 16.0;

/// What the shell's panels take at the top and at the bottom of the screen (points).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Panels {
    /// At the top.
    pub top: f32,
    /// At the bottom.
    pub bottom: f32,
}

/// The area the figure may be in: the screen without the panels.
fn area(screen: Size, panels: Panels) -> (f32, f32, f32, f32) {
    let top = panels.top.max(0.0);
    let bottom = (screen.h - panels.bottom.max(0.0)).max(top);
    (0.0, top, screen.w, bottom)
}

/// Keeps `at` so that the whole figure stays in the area.
fn clamp(at: (f32, f32), screen: Size, panels: Panels) -> (f32, f32) {
    let (x0, y0, x1, y1) = area(screen, panels);
    let x = at.0.clamp(x0, (x1 - FIGURE_EDGE).max(x0));
    let y = at.1.clamp(y0, (y1 - FIGURE_EDGE).max(y0));
    (x.round(), y.round())
}

/// Where the figure is (top-left corner, screen points): where the person put it, else its
/// corner at the end of the bottom edge (left in a right-to-left language).
pub fn place(at: Option<(i32, i32)>, screen: Size, panels: Panels, rtl: bool) -> (f32, f32) {
    let corner = || {
        let (x0, _, x1, y1) = area(screen, panels);
        let x = if rtl {
            x0 + INSET
        } else {
            x1 - INSET - FIGURE_EDGE
        };
        (x, y1 - INSET - FIGURE_EDGE)
    };
    let at = at.map(|(x, y)| (x as f32, y as f32));
    clamp(at.unwrap_or_else(corner), screen, panels)
}

/// Where the figure goes after it was dragged by `delta` from `from`.
pub fn moved(from: (f32, f32), delta: (f32, f32), screen: Size, panels: Panels) -> (f32, f32) {
    clamp((from.0 + delta.0, from.1 + delta.1), screen, panels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edges_glow_while_the_helper_listens_or_works_and_the_compositor_hears_it_once() {
        let mut g = Glowing::default();
        assert_eq!(
            g.change(false, 0),
            Some(Glow::Off),
            "said once at the start"
        );
        assert_eq!(g.change(false, 1), None);
        // a request of this shell, then one asked elsewhere
        assert_eq!(g.change(true, 2), Some(Glow::Works));
        g.request(7, true, 3);
        g.request(7, true, 4);
        assert_eq!(g.change(false, 5), None, "it still works");
        g.request(7, false, 6);
        assert_eq!(g.change(false, 7), Some(Glow::Off));
        // the person speaks: listening goes before working
        g.set_voice(Phase::Recording);
        assert_eq!(g.at(true, 8), Glow::Listens);
        g.set_voice(Phase::Thinking);
        assert_eq!(g.at(false, 9), Glow::Works);
        g.set_voice(Phase::Listening);
        // the helper died while it worked: the glow does not stay for good
        g.request(8, true, 10);
        assert_eq!(g.at(false, 10 + FORGOTTEN_MS - 1), Glow::Works);
        assert_eq!(g.at(false, 10 + FORGOTTEN_MS), Glow::Off);
        g.set_on(false);
        assert_eq!(g.at(true, 11), Glow::Off, "switched off");
        g.set_on(true);
        assert_eq!(g.change(true, 12), Some(Glow::Works));
        g.not_told();
        assert_eq!(g.change(true, 13), Some(Glow::Works), "told again");
    }
}
