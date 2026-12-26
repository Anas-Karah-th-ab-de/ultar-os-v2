//! The rows of a list whose buttons take the thing itself away – "Eject", "Forget". When a row
//! goes, the next one moves up under the pointer: the second click of a double click, or one that
//! was on its way while the app waited for the service, would take that away too.

use std::time::{Duration, Instant};

/// How long a row has to stand where it is before such a button in it counts: nobody aims in less.
pub const SETTLE: Duration = Duration::from_millis(500);

/// The rows of such a list, named by what they stand for. They keep their order
/// ([`Rows::arrange`]), and the button asks [`Rows::stand`] before it does anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rows {
    rows: Vec<Row>,
    settle: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    id: String,
    /// Since when it stands where another one stood before.
    moved: Option<Instant>,
}

impl Default for Rows {
    fn default() -> Rows {
        Rows {
            rows: Vec::new(),
            settle: SETTLE,
        }
    }
}

impl Rows {
    /// Another time than [`SETTLE`]: a test does not depend on how fast its machine clicks.
    pub fn set_settle(&mut self, settle: Duration) {
        self.settle = settle;
    }

    /// How long a row has to stand where it is before such a button in it counts.
    pub fn settle(&self) -> Duration {
        self.settle
    }

    /// The rows shown from `now` on, top to bottom.
    pub fn show(&mut self, rows: Vec<String>, now: Instant) {
        let mut before = std::mem::take(&mut self.rows).into_iter();
        let row = |id: String| match before.next() {
            Some(row) if row.id == id => row,
            other => Row {
                id,
                moved: other.map(|_| now),
            },
        };
        self.rows = rows.into_iter().map(row).collect();
    }

    /// `rows` in the order to show them from `now` on: what was there keeps its place among the
    /// others, what is new comes below.
    pub fn arrange(&mut self, rows: Vec<String>, now: Instant) -> Vec<String> {
        let shown = self.rows.iter().map(|row| &row.id);
        let mut order: Vec<String> = shown.filter(|id| rows.contains(id)).cloned().collect();
        for id in rows {
            if !order.contains(&id) {
                order.push(id);
            }
        }
        self.show(order.clone(), now);
        order
    }

    /// Whether a click at `now` on a button of the row `id` was made for that row: it has not
    /// just moved to where another one stood.
    pub fn stand(&self, id: &str, now: Instant) -> bool {
        let row = self.rows.iter().find(|row| row.id == id);
        let moved = row.and_then(|row| row.moved);
        moved.is_none_or(|at| now.saturating_duration_since(at) >= self.settle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn rows_keep_their_order_and_one_that_just_moved_up_does_not_count() {
        let (mut list, start) = (Rows::default(), Instant::now());
        let later = |ms| start + Duration::from_millis(ms);
        assert_eq!(list.arrange(rows(&["b", "c"]), start), ["b", "c"]);
        // a new one comes below, whatever its place in the service's list: nothing has moved
        assert_eq!(
            list.arrange(rows(&["a", "b", "c", "b"]), start),
            ["b", "c", "a"]
        );
        assert!(["a", "b", "c", "?"].iter().all(|id| list.stand(id, start)));
        // the middle one goes: the one above stands, the one below has moved
        assert_eq!(list.arrange(rows(&["a", "b"]), later(1_000)), ["b", "a"]);
        assert!(list.stand("b", later(1_000)));
        assert!(!list.stand("a", later(1_000)) && !list.stand("a", later(1_499)));
        // (the same list once more is no news)
        list.show(rows(&["b", "a"]), later(1_400));
        assert!(list.stand("a", later(1_500)));
        // the first one goes
        list.show(rows(&["a"]), later(2_000));
        assert!(!list.stand("a", later(2_100)) && list.stand("a", later(2_500)));
    }
}
