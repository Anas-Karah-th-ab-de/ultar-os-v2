//! The helper's figure above every window (HL-1, plan H1): shown while the helper's service
//! runs and the person did not hide it (`assistant.figure`); in its corner – bottom left in
//! Arabic, bottom right otherwise, as the helper's cards – until the person drags it
//! elsewhere; how it looks says how the helper is.

use super::helper::{Helper, Live};
use super::Desktop;
use std::path::Path;
use ultar_ui::geom::Size;
use ultar_ui::widgets::{FigureMood, FIGURE_EDGE};

/// Distance from the screen's edges and from the bar.
pub const INSET: f32 = 16.0;

/// The figure shows: the helper runs, the person did not hide it, and the helper's sheet is
/// closed (open, the sheet stands where the figure would, and shows the same state).
pub fn shown(d: &Desktop) -> bool {
    d.overview.sources.helper
        && !d.overview.helper.figure_hidden
        && d.open != super::Open::Helper
        && thinks(&d.overview.helper)
}

/// The helper can do more than its fixed commands – a model on this device, on a paired one or
/// in the internet – or a request of the person runs. Without a model the figure stays away:
/// it promised a helper that was not there (DEMO-1, G1 20.12.2026); the sheet still opens from
/// the bar and says how to get a model.
fn thinks(helper: &Helper) -> bool {
    use ultar_bus::messages::agent::Brain;
    matches!(
        helper.brain,
        Some(Brain::Local | Brain::Mesh(_) | Brain::Cloud)
    ) || helper.turns.last().and_then(Helper::live).is_some()
}

/// How the helper is, as the figure shows it.
pub fn mood(d: &Desktop) -> FigureMood {
    let helper: &Helper = &d.overview.helper;
    if !d.overview.sources.helper {
        return FigureMood::Off;
    }
    match helper.turns.last().and_then(Helper::live) {
        Some(Live::Waiting(_)) => FigureMood::Waiting,
        Some(Live::Running) => FigureMood::Working,
        None if helper.incognito => FigureMood::Incognito,
        None => FigureMood::Rest,
    }
}

/// What the shell's panels take at the top and at the bottom of the screen (points).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Panels {
    /// At the top (the top bar).
    pub top: f32,
    /// At the bottom (the bar, or the dock).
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

/// The person's file beside the shell.
const FILE: &str = "figure.json";

/// Where the person put the figure (`None`: never moved, or the file cannot be read – then it is
/// in its corner). A place that is off the screen by now is brought back by [`place`].
pub fn load(dir: Option<&Path>, user: &str) -> Option<(i32, i32)> {
    let file = super::history::person_file(dir, user, FILE)?;
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

/// Keeps where the person put it; `false` when it could not be written.
pub fn save(at: (i32, i32), dir: Option<&Path>, user: &str) -> bool {
    let Some(file) = super::history::person_file(dir, user, FILE) else {
        return false;
    };
    super::history::write_atomic(&file, &serde_json::to_string(&at).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Size = Size::new(1280.0, 800.0);
    const BAR: Panels = Panels {
        top: 0.0,
        bottom: 48.0,
    };

    #[test]
    fn the_figure_sits_in_the_end_corner_above_the_bar() {
        let ltr = place(None, SCREEN, BAR, false);
        assert_eq!(
            ltr,
            (
                1280.0 - 16.0 - FIGURE_EDGE,
                800.0 - 48.0 - 16.0 - FIGURE_EDGE
            )
        );
        let rtl = place(None, SCREEN, BAR, true);
        assert_eq!(rtl, (16.0, ltr.1));
        // with the bar at the top and the dock at the bottom, it sits above the dock
        let top = Panels {
            top: 32.0,
            bottom: 64.0,
        };
        assert_eq!(
            place(None, SCREEN, top, false).1,
            800.0 - 64.0 - 16.0 - FIGURE_EDGE
        );
    }

    #[test]
    fn a_dragged_figure_stays_whole_on_the_screen_and_off_the_panels() {
        let from = place(None, SCREEN, BAR, false);
        assert_eq!(
            moved(from, (-100.0, -200.0), SCREEN, BAR),
            (from.0 - 100.0, from.1 - 200.0)
        );
        assert_eq!(
            moved(from, (900.0, 900.0), SCREEN, BAR),
            (1280.0 - FIGURE_EDGE, 800.0 - 48.0 - FIGURE_EDGE)
        );
        assert_eq!(moved(from, (-5000.0, -5000.0), SCREEN, BAR), (0.0, 0.0));
        let top = Panels {
            top: 32.0,
            bottom: 0.0,
        };
        assert_eq!(moved(from, (0.0, -5000.0), SCREEN, top).1, 32.0);
        // a place kept from a larger screen is brought back onto a smaller one
        let small = Size::new(800.0, 600.0);
        assert_eq!(
            place(Some((1200, 700)), small, BAR, false),
            (800.0 - FIGURE_EDGE, 600.0 - 48.0 - FIGURE_EDGE)
        );
    }

    /// OFFEN-PLAN 5.4: the place outlives the shell, per person; a broken file is none.
    #[test]
    fn the_place_is_kept_for_each_person() {
        let dir = std::env::temp_dir().join(format!("ultar-figure-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(load(Some(&dir), "amal"), None);
        assert!(save((40, 200), Some(&dir), "amal"));
        assert_eq!(load(Some(&dir), "amal"), Some((40, 200)));
        assert_eq!(load(Some(&dir), "badr"), None);
        assert!(!save((1, 2), None, "amal"));
        let file = super::super::history::person_file(Some(&dir), "amal", FILE).unwrap();
        std::fs::write(file, "[1").unwrap();
        assert_eq!(load(Some(&dir), "amal"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_figure_shows_how_the_helper_is() {
        let mut d = Desktop::new(ultar_i18n::Lang::En);
        assert!(!shown(&d), "no helper service: no figure");
        assert_eq!(mood(&d), FigureMood::Off);
        d.overview.sources.helper = true;
        assert!(!shown(&d), "no model anywhere: no figure");
        d.overview.helper.brain = Some(ultar_bus::messages::agent::Brain::Minimal);
        assert!(!shown(&d), "fixed commands only: no figure");
        d.overview.helper.brain = Some(ultar_bus::messages::agent::Brain::Local);
        assert!(shown(&d));
        assert_eq!(mood(&d), FigureMood::Rest);
        d.overview.helper.incognito = true;
        assert_eq!(mood(&d), FigureMood::Incognito);
        d.overview.helper.ask("hello");
        assert_eq!(mood(&d), FigureMood::Working);
        d.overview
            .helper
            .progress(ultar_bus::messages::agent::Progress::Waiting(
                "see_screen".into(),
            ));
        assert_eq!(mood(&d), FigureMood::Waiting);
        d.open = crate::model::Open::Helper;
        assert!(!shown(&d), "the open sheet stands in its place");
        d.open = crate::model::Open::None;
        d.overview.helper.figure_hidden = true;
        assert!(!shown(&d));
    }
}
