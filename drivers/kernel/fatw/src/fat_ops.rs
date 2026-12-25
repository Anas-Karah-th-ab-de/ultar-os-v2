//! FAT: renaming and moving a file or a folder.

use crate::common::{flush, read_bytes, split, write_bytes, Dev, Error, R};
use crate::fat::{Fat, Place};
use crate::fat_dir::{set_first, Ent};
use crate::name;
use crate::times::When;

impl Fat {
    /// Gives `from` the name and folder of `to` (which must not exist); it keeps its times.
    pub fn rename(&mut self, dev: &mut impl Dev, from: &str, to: &str) -> R<()> {
        let (_, l, e) = self.entry(dev, from)?;
        let e = e.ok_or(Error::NotFound)?;
        let times = When::Of(&l.raw[e.slot * 32..e.slot * 32 + 32]);
        let (dest, _, there) = self.entry(dev, to)?;
        if there.is_some() {
            return Err(Error::Exists);
        }
        if e.dir() && self.inside(dev, &e, to)? {
            return Err(Error::BadName);
        }
        let (_, n) = split(to)?;
        let units = name::long(n)?;
        self.change(
            dev,
            |fat, dev| fat.move_entry(dev, &e, (dest, n, &units), from, times),
            1,
        )?;
        self.grow_renamed(from, to);
        Ok(())
    }

    fn move_entry(
        &mut self,
        dev: &mut impl Dev,
        e: &Ent,
        (dest, n, units): (Place, &str, &[u16]),
        from: &str,
        times: When,
    ) -> R<()> {
        self.add(dev, dest, (n, units), e.attr, (e.first, e.size), times)?;
        if e.dir() {
            let parent = match dest {
                Place::Chain(p) if !(self.geo.fat32 && p == self.geo.root) => p,
                _ => 0,
            };
            let at = self.offset(e.first) + 32;
            let mut dd = read_bytes(dev, at, 32)?;
            if &dd[..2] == b".." {
                set_first(&mut dd, parent);
                write_bytes(dev, at, &dd)?;
            }
        }
        // (a stick that keeps writes for itself: the new name is there before the old one goes)
        flush(dev)?;
        // the old name's listing read again: the folder may have grown for the new name
        let (_, l, old) = self.entry(dev, from)?;
        let old = old.ok_or(Error::NotFound)?;
        self.drop_entry(dev, &l, &old)
    }

    /// Whether `to` lies inside the folder `e` (a folder cannot be moved into itself).
    fn inside(&self, dev: &mut impl Dev, e: &Ent, to: &str) -> R<bool> {
        let (parts, _) = split(to)?;
        let mut place = self.root();
        for p in parts {
            if place == Place::Chain(e.first) {
                return Ok(true);
            }
            let l = self.listing(dev, place)?;
            let x = l.find(p).ok_or(Error::NotFound)?;
            place = self.place_of(x);
        }
        Ok(place == Place::Chain(e.first))
    }
}
