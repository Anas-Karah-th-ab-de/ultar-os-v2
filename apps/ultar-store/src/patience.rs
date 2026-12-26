//! What can be freed is asked of the launcher when the room runs out, and its answer is there in a
//! moment as a rule. Before 26.12.2026 the board's lines stood there until then, without sizes and
//! with a trash the launcher has not: they flashed by. Now they stand in for it only when it takes
//! longer than a person takes for "at once".

use crate::state::Store;
use std::time::{Duration, Instant};

/// How long the answer may take before something stands in for it.
pub const PATIENCE: Duration = Duration::from_millis(300);

/// Since when the answer is waited for.
#[derive(Debug, Default)]
pub struct Patience {
    since: Option<Instant>,
}

impl Patience {
    /// Called from the window's loop: when the answer takes too long, the board's lines stand in
    /// for it. `true`: the page changed.
    pub fn look(&mut self, store: &mut Store, now: Instant) -> bool {
        if !store.free.awaited {
            self.since = None;
            return false;
        }
        let since = *self.since.get_or_insert(now);
        now.duration_since(since) >= PATIENCE && store.free_items_late()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn something_stands_in_for_the_answer_only_when_it_takes_long() {
        let (mut patience, mut store, start) =
            (Patience::default(), Store::default(), Instant::now());
        let after = |ms| start + Duration::from_millis(ms);
        assert!(!patience.look(&mut store, start), "nobody asked");
        for asked in [1000, 5000] {
            // every question has the whole time, from the moment it was asked
            store.free = Default::default();
            assert!(!patience.look(&mut store, after(asked - 1)));
            store.free.awaited = true;
            assert!(!patience.look(&mut store, after(asked)));
            assert!(!patience.look(&mut store, after(asked + 299)));
            assert!(store.free.entries.is_empty());
            assert!(patience.look(&mut store, after(asked + 300)));
            assert_eq!(store.free.entries.len(), 3);
            assert!(!patience.look(&mut store, after(asked + 330)), "once");
        }
    }
}
