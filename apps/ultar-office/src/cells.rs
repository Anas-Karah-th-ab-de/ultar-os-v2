//! What stands in the cells of a sheet, in the order of the file: row by row. The cells lie in
//! blocks, and copies of a sheet share them: a copy of four million cells costs as much as the
//! list of its blocks, and who changes a cell afterwards takes one block of his own. So a sheet
//! can be written on a thread of its own while the person goes on.

use std::sync::Arc;

/// A place on a sheet: row, column.
pub type At = (u32, u32);

/// Cells of a full block.
const MOST: usize = 256;

/// How many cells this thread looked at so far, one by one or in a row – in a debug build; a
/// release build counts nothing and says 0. A test holds a picture to it: unlike its time, that
/// is the same on a busy computer.
pub fn looked_at() -> u64 {
    count::so_far()
}

#[cfg(debug_assertions)]
mod count {
    use std::cell::Cell;

    thread_local! {
        static SO_FAR: Cell<u64> = const { Cell::new(0) };
    }

    pub(super) fn one() {
        SO_FAR.set(SO_FAR.get() + 1);
    }

    pub(super) fn so_far() -> u64 {
        SO_FAR.get()
    }
}

#[cfg(not(debug_assertions))]
mod count {
    pub(super) fn one() {}

    pub(super) fn so_far() -> u64 {
        0
    }
}

#[derive(Clone)]
struct Block<T> {
    /// None of its cells stands before this place, and every cell of the block before does.
    first: At,
    cells: Arc<Vec<(At, T)>>,
}

impl<T> Block<T> {
    fn of(cells: Vec<(At, T)>) -> Block<T> {
        Block {
            first: cells.first().map_or((0, 0), |c| c.0),
            cells: Arc::new(cells),
        }
    }
}

/// The filled cells of a sheet, or what else belongs to single cells (their formatting).
#[derive(Clone)]
pub struct Cells<T> {
    blocks: Vec<Block<T>>,
    len: usize,
}

impl<T> Default for Cells<T> {
    fn default() -> Cells<T> {
        Cells {
            blocks: Vec::new(),
            len: 0,
        }
    }
}

impl<T> Cells<T> {
    /// How many cells are filled.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether none is.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The number of the block `at` belongs to.
    fn block(&self, at: At) -> usize {
        let before = self.blocks.partition_point(|b| b.first <= at);
        before.saturating_sub(1)
    }

    /// What stands at a place.
    pub fn get(&self, at: &At) -> Option<&T> {
        count::one();
        let block = self.blocks.get(self.block(*at))?;
        let held = block.cells.binary_search_by_key(at, |c| c.0).ok()?;
        Some(&block.cells[held].1)
    }

    /// The cells from the place `at` on.
    pub fn from(&self, at: At) -> Iter<'_, T> {
        let mut blocks = self.blocks.get(self.block(at)..).unwrap_or_default().iter();
        let cells = blocks.next().map_or(&[][..], |b| {
            let before = b.cells.partition_point(|c| c.0 < at);
            &b.cells[before..]
        });
        Iter {
            cells: cells.iter(),
            blocks,
        }
    }

    /// The cells of the rows `from` to `to`.
    pub fn rows(&self, from: u32, to: u32) -> impl Iterator<Item = (&At, &T)> {
        self.from((from, 0)).take_while(move |(at, _)| at.0 <= to)
    }

    /// Every cell.
    pub fn iter(&self) -> Iter<'_, T> {
        self.from((0, 0))
    }

    /// The places of the cells.
    pub fn keys(&self) -> impl Iterator<Item = &At> {
        self.iter().map(|(at, _)| at)
    }

    /// What stands in them.
    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.iter().map(|(_, value)| value)
    }
}

impl<T: Clone> Cells<T> {
    /// Puts `value` at a place; returns what was there.
    pub fn insert(&mut self, at: At, value: T) -> Option<T> {
        let number = self.block(at);
        let last = number + 1 == self.blocks.len();
        let Some(block) = self.blocks.get_mut(number) else {
            self.blocks.push(Block::of(vec![(at, value)]));
            self.len = 1;
            return None;
        };
        let free = match block.cells.binary_search_by_key(&at, |c| c.0) {
            Ok(held) => {
                let cells = Arc::make_mut(&mut block.cells);
                return Some(std::mem::replace(&mut cells[held].1, value));
            }
            Err(free) => free,
        };
        self.len += 1;
        if block.cells.len() < MOST {
            block.first = block.first.min(at);
            Arc::make_mut(&mut block.cells).insert(free, (at, value));
        } else if last && free == MOST {
            // (a list that is read grows at its end: its blocks are full ones)
            self.blocks.push(Block::of(vec![(at, value)]));
        } else {
            let cells = Arc::make_mut(&mut block.cells);
            let mut behind = cells.split_off(MOST / 2);
            cells.shrink_to_fit();
            match free.checked_sub(MOST / 2) {
                Some(free) => behind.insert(free, (at, value)),
                None => {
                    block.first = block.first.min(at);
                    cells.insert(free, (at, value));
                }
            }
            self.blocks.insert(number + 1, Block::of(behind));
        }
        None
    }

    /// Takes away what stands at a place.
    pub fn remove(&mut self, at: &At) -> Option<T> {
        let number = self.block(*at);
        let block = self.blocks.get_mut(number)?;
        let held = block.cells.binary_search_by_key(at, |c| c.0).ok()?;
        let (_, value) = Arc::make_mut(&mut block.cells).remove(held);
        if block.cells.is_empty() {
            self.blocks.remove(number);
        }
        self.len -= 1;
        Some(value)
    }

    /// Each cell `new` gives something for gets that. A block where it gives nothing stays shared.
    pub fn change(&mut self, mut new: impl FnMut(At, &T) -> Option<T>) {
        for block in &mut self.blocks {
            let cells = block.cells.iter().enumerate();
            let changed = cells.filter_map(|(i, (at, value))| Some((i, new(*at, value)?)));
            let changed: Vec<(usize, T)> = changed.collect();
            if changed.is_empty() {
                continue;
            }
            let cells = Arc::make_mut(&mut block.cells);
            for (i, value) in changed {
                cells[i].1 = value;
            }
        }
    }

    /// The cells at the places `to` gives them; one it gives none goes.
    pub fn moved(self, to: impl Fn(At) -> Option<At>) -> Cells<T> {
        let mut moved = Cells::default();
        for block in self.blocks {
            for (at, value) in Arc::unwrap_or_clone(block.cells) {
                if let Some(at) = to(at) {
                    moved.insert(at, value);
                }
            }
        }
        moved
    }
}

impl<T: PartialEq> PartialEq for Cells<T> {
    fn eq(&self, other: &Cells<T>) -> bool {
        // (the same cells may lie in other blocks)
        self.len == other.len && self.iter().eq(other.iter())
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Cells<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

/// Cells one behind the other.
pub struct Iter<'a, T> {
    cells: std::slice::Iter<'a, (At, T)>,
    blocks: std::slice::Iter<'a, Block<T>>,
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = (&'a At, &'a T);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some((at, value)) = self.cells.next() {
                count::one();
                return Some((at, value));
            }
            self.cells = self.blocks.next()?.cells.iter();
        }
    }
}

impl<'a, T> IntoIterator for &'a Cells<T> {
    type Item = (&'a At, &'a T);
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// The same numbers in the same order each time (xorshift).
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, n: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % u64::from(n)) as u32
        }
    }

    type Map = BTreeMap<At, u32>;

    fn same(cells: &Cells<u32>, map: &Map) {
        assert!(cells.iter().eq(map.iter()));
        assert_eq!((cells.len(), cells.is_empty()), (map.len(), map.is_empty()));
        for block in &cells.blocks {
            assert!((1..=MOST).contains(&block.cells.len()));
        }
    }

    /// Whatever is done to them, the cells are those of an ordinary map, and a copy stays as it
    /// was when it was taken.
    #[test]
    fn cells_are_those_of_an_ordinary_map() {
        for (seed, rows, cols) in [(1, 400, 9), (2, 6, 700), (3, 3000, 1)] {
            let (mut dice, mut cells, mut map) = (Dice(seed), Cells::default(), Map::new());
            let mut copies = Vec::new();
            for step in 0..12_000 {
                let at = (dice.below(rows), dice.below(cols));
                // (first more come than go, then the other way round)
                if dice.below(10) < if step < 8000 { 8 } else { 2 } {
                    assert_eq!(cells.insert(at, step), map.insert(at, step));
                } else {
                    assert_eq!(cells.remove(&at), map.remove(&at));
                }
                assert_eq!(cells.get(&at), map.get(&at));
                if step % 3000 == 2999 {
                    same(&cells, &map);
                    copies.push((cells.clone(), map.clone()));
                }
                if step % 50 == 0 {
                    assert!(cells.from(at).eq(map.range(at..)));
                    let row = map.range((at.0, 0)..(at.0 + 2, 0));
                    assert!(cells.rows(at.0, at.0 + 1).eq(row));
                }
            }
            copies.iter().for_each(|(cells, map)| same(cells, map));
        }
    }

    /// Upwards as a file is read, downwards, and from the middle: no order makes many small blocks.
    #[test]
    fn the_blocks_are_filled_whatever_the_order() {
        let up: Vec<u32> = (0..10_000).collect();
        let down: Vec<u32> = (0..10_000).rev().collect();
        let gap: Vec<u32> = (0..5000).chain((5000..10_000).rev()).collect();
        for (order, most) in [(up, 40), (down, 80), (gap, 80)] {
            let mut cells = Cells::default();
            for r in &order {
                cells.insert((*r, 0), *r);
            }
            assert!(cells.keys().map(|at| at.0).eq(0..10_000));
            assert!(cells.blocks.len() <= most, "{} blocks", cells.blocks.len());
        }
    }

    /// What a copy costs: whoever changes a cell afterwards takes one block of his own.
    #[test]
    fn a_change_takes_one_block_from_the_copy() {
        let mut cells = Cells::default();
        (0..100_000).for_each(|r| {
            cells.insert((r, 0), r);
        });
        let copy = cells.clone();
        cells.insert((70_000, 0), 1);
        cells.change(|at, value| (at.0 == 5).then_some(value + 1));
        let blocks = cells.blocks.iter().zip(&copy.blocks);
        let own = blocks.filter(|(a, b)| !Arc::ptr_eq(&a.cells, &b.cells));
        assert_eq!(own.count(), 2);
        let changed = [&cells, &copy].map(|c| c.get(&(5, 0)));
        assert_eq!(changed, [Some(&6), Some(&5)]);
        assert_ne!(cells, copy);
    }

    #[test]
    fn cells_move_and_go() {
        let mut cells = Cells::default();
        (0..1000).for_each(|n| {
            cells.insert((n / 10, n % 10), n);
        });
        let copy = cells.clone();
        let gone = cells.moved(|(r, c)| (r != 3).then_some((if r > 3 { r - 1 } else { r }, c)));
        assert_eq!((gone.len(), gone.get(&(3, 0))), (990, Some(&40)));
        let mut again = Cells::default();
        for (at, value) in copy.iter().filter(|(at, _)| at.0 != 3) {
            again.insert((at.0 - u32::from(at.0 > 3), at.1), *value);
        }
        // (equal, though they lie in other blocks)
        assert_eq!(gone, again);
        assert_eq!(format!("{:?}", Cells::<u8>::default()), "{}");
    }
}
