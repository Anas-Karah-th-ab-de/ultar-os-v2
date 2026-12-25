//! The repair of an exFAT volume marked dirty: broken entry sets dropped, lengths cut to the
//! clusters there are, the allocation bitmap built anew from what the entries name.

use crate::common::{filled, Dev, Reach, R};
use crate::exfat::{ExFat, XPlace};
use crate::exfat_dir::{Stream, XEnt, XListing, UPCASE};
use alloc::vec;
use alloc::vec::Vec;

impl ExFat {
    /// Puts the volume right and marks it clean (see the crate's notes). Gives how many sets
    /// were changed or dropped.
    pub fn repair(&mut self, dev: &mut impl Dev) -> R<usize> {
        if !self.marked {
            self.begin(dev)?;
        }
        let mut reach = filled(Reach::Free, self.table.clusters as usize + 2)?;
        for c in self.table.chain(self.g.root)? {
            reach[c as usize] = Reach::Taken;
        }
        for c in &self.bitmap.own {
            reach[*c as usize] = Reach::Taken;
        }
        let root = self.listing(dev, self.root())?;
        for (t, first, len) in root.system.iter().copied() {
            if t == UPCASE {
                let contiguous = self.table.get(first) == 0;
                for c in self.clusters_of(first, len, contiguous).unwrap_or_default() {
                    reach[c as usize] = Reach::Taken;
                }
            }
        }
        let mut fixed = 0;
        let mut todo = vec![self.root()];
        while let Some(p) = todo.pop() {
            let Ok(l) = self.listing(dev, p) else {
                continue;
            };
            for s in &l.orphans {
                self.drop_set(dev, &l, *s, 1)?;
                fixed += 1;
            }
            for s in &l.after_end {
                crate::common::write_bytes(dev, l.at[*s], &[0u8; 32])?;
                fixed += 1;
            }
            for e in &l.ents {
                fixed += self.check_set(dev, &l, e, &mut reach, &mut todo)?;
            }
        }
        for c in 2..self.table.clusters + 2 {
            let free = reach[c as usize] == Reach::Free;
            self.bitmap.mark(c, !free);
            if free && self.table.get(c) != 0 {
                self.table.set(c, 0);
            }
        }
        self.hint = 2;
        self.end(dev)?;
        Ok(fixed)
    }

    /// The clusters of `e` that are there: up to its length, stopping where the chain ends,
    /// leaves the volume or meets a cluster taken already (all marked in `reach`).
    fn walk(&self, e: &XEnt, reach: &mut [Reach]) -> Vec<u32> {
        let cs = self.g.cluster;
        let n = if e.dir() {
            e.size.div_ceil(cs).max(1)
        } else {
            e.size.div_ceil(cs)
        };
        let mut got: Vec<u32> = Vec::new();
        let mut c = e.first;
        while e.first != 0 && (got.len() as u64) < n {
            if !self.table.valid(c) || reach[c as usize] != Reach::Free {
                break;
            }
            reach[c as usize] = match got.is_empty() {
                true => Reach::First,
                false => Reach::Taken,
            };
            got.push(c);
            if (got.len() as u64) == n {
                break;
            }
            let next = if e.contiguous {
                c + 1
            } else {
                self.table.get(c)
            };
            if !e.contiguous && (next == 0 || self.table.is_end(next) || next == self.table.bad()) {
                break;
            }
            c = next;
        }
        got
    }

    /// One entry set: its clusters walked (cut where they end, are taken already or leave the
    /// volume), its lengths made to fit, a folder put on the list. Gives 1 when changed.
    fn check_set(
        &mut self,
        dev: &mut impl Dev,
        l: &XListing,
        e: &XEnt,
        reach: &mut [Reach],
        todo: &mut Vec<XPlace>,
    ) -> R<usize> {
        let cs = self.g.cluster;
        let got = self.walk(e, reach);
        if got.is_empty() {
            let twin = reach.get(e.first as usize) == Some(&Reach::First);
            return self.no_clusters(dev, l, e, twin);
        }
        if !e.contiguous {
            let last = got[got.len() - 1];
            let eoc = self.table.eoc();
            self.table.set(last, eoc);
        }
        let size = (got.len() as u64 * cs).min(e.size.max(if e.dir() { cs } else { 0 }));
        let size = if e.dir() { got.len() as u64 * cs } else { size };
        let mut changed = 0;
        if size != e.size || e.valid > size {
            // a contiguous set rewritten names a chain (FAT): link it
            if e.contiguous {
                self.table.link(&got);
            }
            self.rewrite(
                dev,
                l,
                e,
                &Stream {
                    first: e.first,
                    size,
                    valid: e.valid.min(size),
                },
                None,
            )?;
            changed = 1;
        }
        if e.dir() {
            let contiguous = e.contiguous && changed == 0;
            todo.push(XPlace {
                first: e.first,
                bytes: size,
                contiguous,
            });
        }
        Ok(changed)
    }

    /// An entry whose clusters are all gone: a folder is dropped, a file becomes empty – and is
    /// dropped when it is the other name of one that was just renamed (`twin`).
    fn no_clusters(&mut self, dev: &mut impl Dev, l: &XListing, e: &XEnt, twin: bool) -> R<usize> {
        if e.dir() || twin {
            self.drop_set(dev, l, e.slot, e.count)?;
            return Ok(1);
        }
        if e.first == 0 && e.size == 0 {
            return Ok(0);
        }
        let empty = Stream {
            first: 0,
            size: 0,
            valid: 0,
        };
        self.rewrite(dev, l, e, &empty, None)?;
        Ok(1)
    }
}
