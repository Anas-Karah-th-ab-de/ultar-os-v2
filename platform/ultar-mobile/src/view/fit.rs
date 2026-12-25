//! How many rows of apps the home screen has: as many as stand between the cards and the
//! favourites row. That is measured on the built screen, not assumed – what stands above the grid
//! is higher with a date in two lines, with a battery, with large text. Until 2026-12-25 the number
//! came from the height of the screen alone, and with a full page the favourites row lay under the
//! navigation bar on a phone of 360 × 760 and below the screen's edge on one of 360 × 820
//! (OFFEN-PLAN 7.35 g). A notice above the bar takes its part as well – beside a full page its
//! buttons lay under the bar –; where not even one row stands beside it, the cards go for so long.

use super::{metrics, Built};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui};

/// Most rows of a page.
const MOST: usize = 4;
/// Gaps between the parts of the home screen: search, header, cards, grid, dots, favourites.
const GAPS: f32 = 5.0;
/// Units of the grid all but the app grid takes with a battery and a date in two lines: the first
/// guess, before the screen is measured.
const REST: f32 = 128.0;

/// Rows of the grid, whether the home screen stands close – shorter cells and smaller gaps, so
/// that a low phone has a row more –, and whether it has its cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    /// Rows of a page.
    pub rows: usize,
    /// Shorter cells and smaller gaps.
    pub close: bool,
    /// The two cards stand above the grid.
    pub cards: bool,
}

impl Default for Fit {
    fn default() -> Fit {
        Fit {
            rows: 1,
            close: true,
            cards: true,
        }
    }
}

/// What the smaller gaps leave for the grid.
fn spared(close: bool) -> f32 {
    if close {
        GAPS * (Space::S12.points() - Space::S8.points())
    } else {
        0.0
    }
}

impl Fit {
    /// Apps on a page.
    pub fn per_page(self) -> usize {
        self.rows * metrics::COLUMNS
    }

    /// The gap between the parts of the home screen.
    pub(super) fn gap(self) -> Space {
        if self.close {
            Space::S8
        } else {
            Space::S12
        }
    }

    /// Height of an app's cell.
    pub(super) fn cell(self) -> f32 {
        if self.close {
            metrics::close_cell()
        } else {
            metrics::cell()
        }
    }

    /// Height of the rows.
    fn height(self) -> f32 {
        let rows = self.rows as f32;
        rows * self.cell() + (rows - 1.0) * Space::S8.points()
    }

    /// The first guess for a screen `height` points high.
    pub(super) fn guess(height: f32) -> Fit {
        let cards = true;
        Fit {
            cards,
            ..Fit::within(height - metrics::grid(REST))
        }
    }

    /// The most rows that stand in `room` points (as it is with the wide gaps and the cards); as
    /// many rows stand wide rather than close. One row is always there, for it the cards go.
    fn within(room: f32) -> Fit {
        let cards = true;
        let of = |rows| [false, true].map(|close| Fit { rows, close, cards });
        let mut all = (1..=MOST).rev().flat_map(of);
        let least = Fit {
            cards: false,
            ..Fit::default()
        };
        all.find(|f| f.height() <= room + spared(f.close))
            .unwrap_or(least)
    }

    /// What stands on the home screen that was built with a guess; `None`: another screen.
    pub(super) fn measured(ui: &mut Ui, built: &Built) -> Option<Fit> {
        let (grid, dock) = (built.grid?, built.dock?);
        ui.layout();
        let below = below(ui, dock)?;
        let (grid, dock) = (ui.rect(grid)?, ui.rect(dock)?);
        // (rows that do not fit push the favourites row down, too few leave the grid room)
        let lowest = ui.size().h - below - Space::S8.points();
        let room = grid.h - (dock.bottom() - lowest).max(0.0);
        Some(Fit::within(room - spared(built.fit.close)))
    }
}

/// Height of what stands below the page that holds `node`: a notice, and the navigation bar where
/// it is not a surface of its own.
fn below(ui: &Ui, node: NodeId) -> Option<f32> {
    let root = ui.root();
    let mut page = node;
    while ui.parent(page)? != root {
        page = ui.parent(page)?;
    }
    let mut after = ui.children(root).iter().skip_while(|c| **c != page).skip(1);
    after.try_fold(0.0, |sum, c| Some(sum + ui.rect(*c)?.h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_has_the_rows_that_stand_wide_before_close() {
        let fit = |room: f32| {
            let f = Fit::within(room);
            assert_eq!(f.cards, room >= 60.0, "{room}");
            (f.rows, f.close)
        };
        // four wide rows: 4 × 96 and three gaps of 8
        assert_eq!(fit(408.0), (4, false));
        assert_eq!(fit(407.0), (4, true));
        // four close ones: 4 × 80 + 24, of which the smaller gaps bring 20
        assert_eq!(fit(324.0), (4, true));
        assert_eq!(fit(323.0), (3, false));
        assert_eq!(fit(303.0), (3, true));
        assert_eq!(fit(236.0), (3, true));
        assert_eq!(fit(235.0), (2, false));
        assert_eq!(fit(60.0), (1, true));
        assert_eq!(fit(59.0), (1, true));
        assert!(Fit::guess(100.0).cards, "measured with them");
        assert_eq!(Fit::within(1000.0).per_page(), 16);
    }
}
