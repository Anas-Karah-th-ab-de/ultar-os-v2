//! exFAT: folders, removing, renaming, and a folder growing by a cluster.

use crate::common::{flush, split, write_bytes, Dev, Error, R};
use crate::exfat::{ExFat, XPlace};
use crate::exfat_dir::{Stream, XEnt, XListing, DIR};
use crate::name;
use crate::times::When;
use alloc::vec;
use alloc::vec::Vec;

impl ExFat {
    /// One more (zeroed) cluster at the end of the folder `place`; its entry names it.
    pub(crate) fn grow(&mut self, dev: &mut impl Dev, place: XPlace) -> R<XPlace> {
        let have = self.clusters_of(place.first, place.bytes, place.contiguous)?;
        if (have.len() as u64 + 1) * self.g.cluster / 32 > crate::exfat_dir::MAX_SLOTS as u64 {
            return Err(Error::NoSpace);
        }
        let owner = if place.bytes == 0 {
            None
        } else {
            Some(self.owner(dev, place.first)?)
        };
        let new = self.alloc(1)?[0];
        write_bytes(dev, self.offset(new), &vec![0u8; self.g.cluster as usize])?;
        if place.contiguous {
            self.table.link(&have);
        }
        if let Some(last) = have.last() {
            self.table.set(*last, new);
        }
        self.store(dev)?;
        let bytes = if place.bytes == 0 {
            0
        } else {
            place.bytes + self.g.cluster
        };
        if let Some((l, e)) = owner {
            self.rewrite(
                dev,
                &l,
                &e,
                &Stream {
                    first: e.first,
                    size: bytes,
                    valid: bytes,
                },
                None,
            )?;
        }
        Ok(XPlace {
            first: place.first,
            bytes,
            contiguous: false,
        })
    }

    /// The listing that holds the folder whose data starts at `first`, and its entry.
    fn owner(&self, dev: &mut impl Dev, first: u32) -> R<(XListing, XEnt)> {
        let mut todo = vec![self.root()];
        let mut seen = 0u32;
        while let Some(p) = todo.pop() {
            seen += 1;
            if seen > self.table.clusters {
                break;
            }
            let l = self.listing(dev, p)?;
            if let Some(e) = l.ents.iter().find(|e| e.dir() && e.first == first).cloned() {
                return Ok((l, e));
            }
            todo.extend(l.ents.iter().filter(|e| e.dir()).map(Self::place_of));
        }
        Err(Error::Damaged)
    }

    /// Makes the folder `path`.
    pub fn mkdir(&mut self, dev: &mut impl Dev, path: &str, now: u64) -> R<()> {
        let (place, _, old) = self.entry(dev, path)?;
        if old.is_some() {
            return Err(Error::Exists);
        }
        let units = name::long(split(path)?.1)?;
        self.change(
            dev,
            |x, dev| {
                let c = x.alloc(1)?[0];
                write_bytes(dev, x.offset(c), &vec![0u8; x.g.cluster as usize])?;
                x.store(dev)?;
                let cs = x.g.cluster;
                x.add(
                    dev,
                    place,
                    &units,
                    DIR,
                    &Stream {
                        first: c,
                        size: cs,
                        valid: cs,
                    },
                    When::Now(now),
                )
            },
            2,
        )
    }

    /// Marks the slots of a set unused: the file entry first.
    pub(crate) fn drop_set(
        &self,
        dev: &mut impl Dev,
        l: &XListing,
        slot: usize,
        count: usize,
    ) -> R<()> {
        for k in slot..slot + count {
            let mut e = l.raw[k * 32..k * 32 + 32].to_vec();
            e[0] &= 0x7F;
            write_bytes(dev, l.at[k], &e)?;
        }
        Ok(())
    }

    /// Removes the file or the empty folder at `path`.
    pub fn remove(&mut self, dev: &mut impl Dev, path: &str) -> R<()> {
        let (_, l, e) = self.entry(dev, path)?;
        let e = e.ok_or(Error::NotFound)?;
        if e.dir() && !self.listing(dev, Self::place_of(&e))?.ents.is_empty() {
            return Err(Error::NotEmpty);
        }
        self.change(
            dev,
            |x, dev| {
                x.drop_set(dev, &l, e.slot, e.count)?;
                x.release(e.first, e.size, e.contiguous);
                Ok(())
            },
            0,
        )
    }

    /// Gives `from` the name and folder of `to` (which must not exist); it keeps its times.
    pub fn rename(&mut self, dev: &mut impl Dev, from: &str, to: &str) -> R<()> {
        let (_, l, e) = self.entry(dev, from)?;
        let e = e.ok_or(Error::NotFound)?;
        let times = When::Of(&l.raw[e.slot * 32..e.slot * 32 + 32]);
        let (dest, _, there) = self.entry(dev, to)?;
        if there.is_some() {
            return Err(Error::Exists);
        }
        let (parts, n) = split(to)?;
        if e.dir() && self.through(dev, &parts, e.first)? {
            return Err(Error::BadName);
        }
        let units: Vec<u16> = name::long(n)?;
        self.change(
            dev,
            |x, dev| {
                // the new set names a chain: a contiguous file gets its chain in the table first
                if e.contiguous {
                    let cs = x.clusters_of(e.first, e.size, true)?;
                    x.table.link(&cs);
                    x.store(dev)?;
                }
                let st = Stream {
                    first: e.first,
                    size: e.size,
                    valid: e.valid,
                };
                x.add(dev, dest, &units, e.attr, &st, times)?;
                // (a stick that keeps writes for itself: the new name is there before the old goes)
                flush(dev)?;
                let (_, l, old) = x.entry(dev, from)?;
                let old = old.ok_or(Error::NotFound)?;
                x.drop_set(dev, &l, old.slot, old.count)
            },
            1,
        )?;
        self.grow_renamed(from, to);
        Ok(())
    }

    /// Whether the folders `parts` pass through the folder that starts at `first`.
    fn through(&self, dev: &mut impl Dev, parts: &[&str], first: u32) -> R<bool> {
        let mut place = self.root();
        for p in parts {
            let l = self.listing(dev, place)?;
            let e = l.find(p).ok_or(Error::NotFound)?;
            if e.first == first {
                return Ok(true);
            }
            place = Self::place_of(e);
        }
        Ok(false)
    }
}
