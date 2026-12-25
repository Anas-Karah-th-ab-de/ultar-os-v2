//! The repair of a FAT volume that was not closed cleanly (a hard stop during a change, or a
//! stick pulled out of another system): what `fsck.fat` would put right, done at the mount.

use crate::common::{filled, flush, put32, read_bytes, write_bytes, Dev, Reach, R};
use crate::fat::{Fat, Place};
use crate::fat_dir::{set_first, Ent, Listing, FREE};
use alloc::vec;
use alloc::vec::Vec;

/// A folder to look at: where it is, its own first cluster (0: the root) and its parent's.
struct Todo {
    place: Place,
    own: u32,
    parent: u32,
}

impl Fat {
    /// Puts the volume right and marks it clean: long-name entries without their short entry
    /// are dropped, every chain is cut to what its entry names (a file whose chain is shorter
    /// than its size gets the size of the chain; a folder whose chain is gone or belongs to
    /// another entry already is dropped, a file is empty then – and dropped when it is the other
    /// name of one that was just renamed), `.` and `..` name their folders, every cluster that no
    /// entry names is freed, and all table copies and the free count are written anew.
    /// Gives how many entries were changed or dropped.
    pub fn repair(&mut self, dev: &mut impl Dev) -> R<usize> {
        if !self.marked {
            self.begin(dev)?;
        }
        let mut reach = filled(Reach::Free, self.table.clusters as usize + 2)?;
        let mut fixed = 0;
        if let Place::Chain(r) = self.root() {
            for c in self.table.chain(r)? {
                reach[c as usize] = Reach::Taken;
            }
        }
        let mut todo = vec![Todo {
            place: self.root(),
            own: 0,
            parent: 0,
        }];
        while let Some(t) = todo.pop() {
            let Ok(l) = self.listing(dev, t.place) else {
                continue;
            };
            for s in &l.orphans {
                fixed += 1;
                free_slot(dev, &l, *s)?;
            }
            for e in &l.ents {
                fixed += self.check_entry(dev, &l, e, &t, &mut reach, &mut todo)?;
            }
        }
        for c in 2..self.table.clusters + 2 {
            let v = self.table.get(c);
            if reach[c as usize] == Reach::Free && v != 0 && v != self.table.bad() {
                self.table.set(c, 0);
            }
        }
        let clean = if self.geo.fat32 { 0x0800_0000 } else { 0x8000 };
        let one = self.table.raw(1) | clean;
        self.table.set_raw(1, one);
        self.table.touch_all();
        self.hint = 2;
        self.end(dev)?;
        flush(dev)?;
        Ok(fixed)
    }

    /// One entry of a folder: its dot entries checked, its chain cut and marked, a folder put
    /// on the list. Gives 1 when it was changed or dropped.
    fn check_entry(
        &mut self,
        dev: &mut impl Dev,
        l: &Listing,
        e: &Ent,
        t: &Todo,
        reach: &mut [Reach],
        todo: &mut Vec<Todo>,
    ) -> R<usize> {
        if e.dot() {
            return dot(dev, l, e, t);
        }
        let cs = self.geo.cluster;
        let need = if e.dir() {
            u64::MAX
        } else {
            u64::from(e.size).div_ceil(cs)
        };
        let chain = self.walk(e, need, reach);
        if chain.is_empty() {
            if e.dir() || reach.get(e.first as usize) == Some(&Reach::First) {
                self.drop_entry(dev, l, e)?;
                return Ok(1);
            }
            if e.first != 0 || e.size != 0 {
                return self.set_entry(dev, l, e, 0, 0);
            }
            return Ok(0);
        }
        let mut changed = 0;
        if let Some(last) = chain.last() {
            let eoc = self.table.eoc();
            if !self.table.is_end(self.table.get(*last)) {
                self.table.set(*last, eoc);
            }
        }
        if !e.dir() && (chain.len() as u64) < need {
            changed += self.set_entry(dev, l, e, e.first, (chain.len() as u64 * cs) as u32)?;
        }
        if e.dir() {
            todo.push(Todo {
                place: Place::Chain(e.first),
                own: e.first,
                parent: t.own,
            });
        }
        Ok(changed)
    }

    /// The chain of `e` as far as it is whole and its own, at most `need` clusters (marked in
    /// `reach`).
    fn walk(&self, e: &Ent, need: u64, reach: &mut [Reach]) -> Vec<u32> {
        let mut chain = Vec::new();
        let mut c = e.first;
        while e.first != 0 && (chain.len() as u64) < need {
            let v = self.table.get(c);
            let free = self.table.valid(c) && reach[c as usize] == Reach::Free;
            if !free || v == 0 || v == self.table.bad() {
                break;
            }
            reach[c as usize] = match chain.is_empty() {
                true => Reach::First,
                false => Reach::Taken,
            };
            chain.push(c);
            if self.table.is_end(v) {
                break;
            }
            c = v;
        }
        chain
    }

    /// Writes first cluster and size of `e`.
    fn set_entry(
        &self,
        dev: &mut impl Dev,
        l: &Listing,
        e: &Ent,
        first: u32,
        size: u32,
    ) -> R<usize> {
        let mut b = read_bytes(dev, l.at[e.slot], 32)?;
        set_first(&mut b, first);
        put32(&mut b, 28, size);
        write_bytes(dev, l.at[e.slot], &b)?;
        Ok(1)
    }
}

/// `.` names its folder, `..` the parent (0: the root).
fn dot(dev: &mut impl Dev, l: &Listing, e: &Ent, t: &Todo) -> R<usize> {
    let want = if e.name == "." { t.own } else { t.parent };
    if e.first == want || t.own == 0 {
        return Ok(0);
    }
    let mut b = read_bytes(dev, l.at[e.slot], 32)?;
    set_first(&mut b, want);
    write_bytes(dev, l.at[e.slot], &b)?;
    Ok(1)
}

fn free_slot(dev: &mut impl Dev, l: &Listing, s: usize) -> R<()> {
    let mut b = read_bytes(dev, l.at[s], 32)?;
    b[0] = FREE;
    write_bytes(dev, l.at[s], &b)
}
