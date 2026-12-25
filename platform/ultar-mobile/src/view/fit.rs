//! How many rows of apps the home screen has: as many as stand between the cards and the
//! favourites row. That is measured on the built screen, not assumed – what stands above the grid
//! is higher with a date in two lines, with a battery, with large text. Until 2026-12-25 the number
//! came from the height of the screen alone, and with a full page the favourites row lay under the
//! navigation bar on a phone of 360 × 760 and below the screen's edge on one of 360 × 820
//! (OFFEN-PLAN 7.35 g). A notice above the navigation bar (an offer of the mesh, a proposal of the
//! helper) takes its room from the two cards, not from the apps: until then it stood below the
//! screen's edge, its buttons out of reach.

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

/// Rows of the grid, and whether the home screen stands close: shorter cells and smaller gaps, so
/// that a low phone has a row more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    /// Rows of a page.
    pub rows: usize,
    /// Shorter cells and smaller gaps.
    pub close: bool,
    /// The two cards are there.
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
        Fit::within(height - metrics::grid(REST))
    }

    /// The most rows that stand in `room` points (as it is with the wide gaps); as many rows
    /// stand wide rather than close. One row is always there.
    fn within(room: f32) -> Fit {
        let of = |rows| {
            [false, true].map(|close| Fit {
                rows,
                close,
                cards: true,
            })
        };
        let mut all = (1..=MOST).rev().flat_map(of);
        all.find(|f| f.height() <= room + spared(f.close))
            .unwrap_or_default()
    }

    /// What stands on the home screen that was built; `None`: another screen.
    pub(super) fn measured(ui: &mut Ui, built: &Built) -> Option<Fit> {
        let (grid, dock) = (built.grid?, built.dock?);
        ui.layout();
        let (grid, dock) = (ui.rect(grid)?, ui.rect(dock)?);
        let rect = |node: Option<NodeId>| node.and_then(|n| ui.rect(n));
        // (rows that do not fit push what stands below them down, too few leave the grid room)
        let below = dock.bottom() + Space::S8.points();
        let end = rect(built.beside.notice).map_or(below, |n| n.bottom());
        let bar = ui.size().h - metrics::nav();
        let room = grid.h - (end - bar).max(0.0) - spared(built.fit.close);
        let fit = Fit::within(room);
        let cards = rect(built.beside.cards).map_or(0.0, |c| c.h + built.fit.gap().points());
        let notice = end - below;
        if cards == 0.0 || fit == Fit::within(room + notice) {
            return Some(Fit {
                cards: built.fit.cards,
                ..fit
            });
        }
        Some(Fit {
            cards: false,
            ..Fit::within(room + cards.min(notice))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_has_the_rows_that_stand_wide_before_close() {
        let fit = |room: f32| {
            let f = Fit::within(room);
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
        assert_eq!(fit(-50.0), (1, true));
        assert_eq!(Fit::within(1000.0).per_page(), 16);
    }
}
