//! A workbook of 100 000 rows with 200 000 formulas (OFFEN-PLAN 9.14): how long opening, a key, a
//! picture while scrolling and saving take. The numbers are printed; a release build is held to the
//! budget of `docs/referenz/APP-REGELN.md` section 8 (a picture 8 ms, an answer to a key 30 ms on the
//! PC), a debug build only shows on fewer rows that the way is there.
//! `tools/kern-test/buero-zeit.sh` builds this test as one file that runs on a device;
//! `.github/workflows/ui-budgets.yml` runs the release build with every change of the sheet. What a
//! picture touches, whatever the time: `window_input.rs`.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_office::sheet::{Sheet, Workbook};
use ultar_sheet::app::{SheetApp, State};
use ultar_sheet::file::{self, Format};
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

const PICTURE: Duration = Duration::from_millis(8);
const KEY: Duration = Duration::from_millis(30);
/// Opening and saving run beside the window; this is only what nobody would wait for.
const FILE: Duration = Duration::from_secs(10);
/// Rows of the workbook, and pictures at each of five places while it is scrolled through.
const SIZE: (u32, u32) = if cfg!(debug_assertions) {
    (5_000, 6)
} else {
    (100_000, 40)
};
const ROWS: u32 = SIZE.0;

/// Text, a number and two formulas in every row.
fn big() -> Workbook {
    let mut sheet = Sheet::new("Big");
    for r in 0..ROWS {
        sheet.set(r, 0, &format!("item {r}"));
        sheet.set(r, 1, &(r % 977).to_string());
        sheet.set(r, 2, &format!("=B{}*2", r + 1));
        sheet.set(r, 3, &format!("=IF(B{}>500,\"high\",\"low\")", r + 1));
    }
    sheet.frozen_rows = 1;
    Workbook {
        sheets: vec![sheet],
    }
}

fn timed<T>(work: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let done = work();
    (done, start.elapsed())
}

/// The middle one, the one 99 of 100 stay below, and the slowest.
fn spread(mut times: Vec<Duration>) -> [Duration; 3] {
    times.sort();
    [times.len() / 2, times.len() * 99 / 100, times.len() - 1].map(|at| times[at])
}

/// What of a spread is held to the budget: the `strict` one, or the middle one on a CI runner,
/// which shares its processors (`ULTAR_PERF_STAT=median`, as the frame budgets of the toolkit).
fn counted(spread: [Duration; 3], strict: usize) -> Duration {
    let median = std::env::var("ULTAR_PERF_STAT").is_ok_and(|v| v == "median");
    spread[if median { 0 } else { strict }]
}

/// What `what` took against its budget (only a release build is held to it).
fn held(what: &str, took: Duration, budget: Duration) {
    println!("ZEIT {what}: {took:?} (Vorgabe {budget:?})");
    let loose = if cfg!(debug_assertions) { 40 } else { 1 };
    let over = format!("{what}: {took:?}, budget {budget:?}");
    assert!(took <= budget * loose, "{over}");
}

fn scroll(a: &mut SheetApp) -> Vec<Duration> {
    let mut times = Vec::new();
    for part in 0..5 {
        for step in 0..SIZE.1 {
            a.core.first.0 = ROWS / 5 * part + step * 3;
            times.push(timed(|| a.draw_grid().unwrap()).1);
        }
    }
    times
}

#[test]
fn a_big_workbook_stays_within_the_budget() {
    println!("ZEIT Mappe mit {ROWS} Zeilen");
    let d = dirs("latency");
    let path = d.areas.join("documents/big.xlsx");
    let bytes = ultar_office::xlsx::write(&big()).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let (opened, took) = timed(|| file::open(&path));
    held("Öffnen", took, FILE);
    let mut a = app(&d, Lang::De, ThemeKind::Dark, WIDE);
    a.loaded(path.clone(), opened).unwrap();
    assert_eq!(a.state(), &State::Ready);
    let (_, took) = timed(|| a.draw_grid().unwrap());
    held("erstes Bild", took, KEY);
    // (the first sweep also calculates what comes into view)
    scroll(&mut a);
    let times = spread(scroll(&mut a));
    let [middle, _, worst] = times;
    println!("ZEIT Rollen: Mitte {middle:?}, schlechtestes {worst:?}");
    held("Rollen, 99 von 100 Bildern", counted(times, 1), PICTURE);
    // every key of a number other cells calculate from, and the Enter behind it
    let mut keys = Vec::new();
    for row in [1, ROWS / 2, ROWS - 2] {
        a.core.sel.select(row, 1);
        for c in "1234567".chars() {
            keys.push(timed(|| plain(&mut a, Key::Char(c))).1);
        }
        keys.push(timed(|| plain(&mut a, Key::Enter)).1);
        assert_eq!(a.core.book.sheet().get(row, 1), "1234567");
    }
    let times = spread(keys);
    println!("ZEIT Tippen: Mitte {:?}", times[0]);
    held("Tippen, langsamste Taste", counted(times, 2), KEY);
    let (_, took) = timed(|| file::save(&path, &a.core.book.wb, Format::Xlsx, 0).unwrap());
    held("Speichern", took, FILE);
}
