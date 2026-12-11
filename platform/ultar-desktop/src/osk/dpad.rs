//! The keyboard on a TV remote (`ultar-osk --dpad`): the D-pad moves a cursor over the keys and
//! OK presses the key under it. Up and Down go to the key of the next row nearest across, so
//! the wide space bar is reached from every key above it.

use ultar_ime::Row;

/// A direction of the D-pad as pressed (physical: right is right on the screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Up.
    Up,
    /// Down.
    Down,
    /// Left on the remote.
    Left, // physical
    /// Right on the remote.
    Right, // physical
}

/// Where the cursor `(row, key)` goes on `rows` for `dir`; `rtl` when the keys run from the
/// right. At an edge it stays.
pub fn step(rows: &[Row], at: (usize, usize), dir: Dir, rtl: bool) -> (usize, usize) {
    let at = clamp(rows, at);
    let (r, i) = at;
    let Some(row) = rows.get(r) else {
        return at;
    };
    let towards_end = match dir {
        Dir::Left => Some(rtl),   // physical
        Dir::Right => Some(!rtl), // physical
        Dir::Up | Dir::Down => None,
    };
    let across = middle(row, i);
    match (dir, towards_end) {
        (_, Some(true)) => (r, (i + 1).min(row.keys.len().saturating_sub(1))),
        (_, Some(false)) => (r, i.saturating_sub(1)),
        (Dir::Up, None) if r > 0 => (r - 1, nearest(&rows[r - 1], across)),
        (Dir::Down, None) if r + 1 < rows.len() => (r + 1, nearest(&rows[r + 1], across)),
        _ => at,
    }
}

/// The cursor kept on `rows` (after a change of page or language the rows can be shorter).
pub fn clamp(rows: &[Row], (r, i): (usize, usize)) -> (usize, usize) {
    let r = r.min(rows.len().saturating_sub(1));
    let i = rows
        .get(r)
        .map_or(0, |row| i.min(row.keys.len().saturating_sub(1)));
    (r, i)
}

/// The middle of key `i` across its row, 0 at the row's start and 1 at its end (the keys
/// share the row by their weight).
fn middle(row: &Row, i: usize) -> f32 {
    let total: f32 = row.keys.iter().map(|k| k.weight).sum();
    let before: f32 = row.keys.iter().take(i).map(|k| k.weight).sum();
    let own = row.keys.get(i).map_or(0.0, |k| k.weight);
    (before + own / 2.0) / total.max(f32::EPSILON)
}

/// The key of `row` whose middle is nearest to `across`.
fn nearest(row: &Row, across: f32) -> usize {
    (0..row.keys.len())
        .min_by(|&a, &b| {
            let da = (middle(row, a) - across).abs();
            let db = (middle(row, b) - across).abs();
            da.total_cmp(&db)
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_ime::{Act, KeyDef, RowKind, Style};

    fn row(weights: &[f32]) -> Row {
        Row {
            kind: RowKind::Keys,
            keys: weights
                .iter()
                .map(|&weight| KeyDef {
                    act: Act::Space,
                    label: String::new(),
                    weight,
                    style: Style::Letter,
                    hint: None,
                })
                .collect(),
        }
    }

    #[test]
    fn the_cursor_moves_along_a_row_and_stops_at_its_ends() {
        let rows = [row(&[1.0; 4])];
        assert_eq!(step(&rows, (0, 0), Dir::Right, false), (0, 1));
        assert_eq!(step(&rows, (0, 3), Dir::Right, false), (0, 3));
        assert_eq!(step(&rows, (0, 0), Dir::Left, false), (0, 0));
        // keys from the right: right on the remote goes back towards the first key
        assert_eq!(step(&rows, (0, 1), Dir::Right, true), (0, 0));
        assert_eq!(step(&rows, (0, 1), Dir::Left, true), (0, 2));
    }

    #[test]
    fn up_and_down_reach_the_key_nearest_across() {
        // ten letters above; below: a narrow key, the wide space bar, a narrow key
        let rows = [row(&[1.0; 10]), row(&[1.5, 7.0, 1.5])];
        assert_eq!(step(&rows, (0, 0), Dir::Down, false), (1, 0));
        assert_eq!(step(&rows, (0, 4), Dir::Down, false), (1, 1));
        assert_eq!(step(&rows, (0, 9), Dir::Down, false), (1, 2));
        assert_eq!(step(&rows, (1, 1), Dir::Up, false), (0, 4));
        assert_eq!(
            step(&rows, (1, 1), Dir::Down, false),
            (1, 1),
            "the last row"
        );
        assert_eq!(step(&rows, (0, 4), Dir::Up, false), (0, 4), "the first row");
    }

    #[test]
    fn a_cursor_past_the_rows_is_kept_on_them() {
        let rows = [row(&[1.0; 3]), row(&[1.0; 2])];
        assert_eq!(clamp(&rows, (5, 9)), (1, 1));
        assert_eq!(clamp(&[], (2, 2)), (0, 0));
        // from the end of the short row up to the key nearest across
        assert_eq!(step(&rows, (5, 9), Dir::Up, false), (0, 2));
    }
}
