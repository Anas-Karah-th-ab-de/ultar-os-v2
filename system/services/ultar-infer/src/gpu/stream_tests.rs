//! Das Einlesen des Prompts in Stücken, ohne Grafikgerät.

use super::*;

#[test]
fn der_prompt_kommt_in_ganzen_bloecken() {
    assert_eq!(ASK_EVERY % WIDE as usize, 0);
    let e = ASK_EVERY;
    let all: Vec<_> = pieces(5, 2 * e + 6, e).collect();
    assert_eq!(
        all,
        [(5, 5 + e), (5 + e, 5 + 2 * e), (5 + 2 * e, 6 + 2 * e)]
    );
    assert_eq!(pieces(7, 7, e).count(), 0);
}

/// OFFEN-PLAN 7.35 (c), ohne Grafikgerät: gefragt wird vor jedem Stück, nach einem Nein wird
/// nichts mehr eingelesen, ein Fehler kommt durch.
#[test]
fn wer_nicht_mehr_wartet_beendet_das_einlesen_vor_dem_naechsten_stueck() {
    let mut fed = vec![];
    let mut asked = 0;
    let mut twice = || {
        asked += 1;
        asked <= 2
    };
    let end = 5 * ASK_EVERY;
    let run: Result<_, ()> = in_pieces((0, end, ASK_EVERY), 0, &mut twice, |a, b| {
        fed.push((a, b));
        Ok(b)
    });
    assert_eq!(run, Ok(None));
    assert_eq!(fed, [(0, ASK_EVERY), (ASK_EVERY, 2 * ASK_EVERY)]);
    assert_eq!(asked, 3);
    let all: Result<_, ()> = in_pieces((0, end, ASK_EVERY), 0, &mut || true, |_, b| Ok(b));
    assert_eq!(all, Ok(Some(end)));
    let span = (0, end, ASK_EVERY);
    let bad: Result<Option<usize>, _> = in_pieces(span, 0, &mut || true, |_, _| Err("x"));
    assert_eq!(bad, Err("x"));
}
