//! Files written piece by piece: one larger than the memory a file may take (a film copied to a stick).
//! Their clusters are taken and written as the pieces come, and only when the file is finished does its
//! name point at them – until then a file that is replaced keeps its content. The volume stays marked
//! dirty meanwhile: after a hard stop the repair at the next mount frees the clusters no name points at.
//!
//! An existing file grows the same way ([`Fat::grow_open`]): its clusters stay, new ones are linked behind
//! them, its entry gets the new size at the end (a hard stop before: the repair cuts the chain to the old
//! size).

use crate::common::{below, read_chain, write_bytes, write_chain, Dev, Error, R};
use crate::fat_dir::Ent;
use crate::{name, ExFat, Fat};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

/// A file that is being written: its clusters in order, and its bytes so far.
#[derive(Default)]
pub(crate) struct Growing {
    pub(crate) id: u32,
    pub(crate) chain: Vec<u32>,
    pub(crate) size: u64,
    /// An existing file: its path, size and first cluster when it was opened, and how many of the
    /// clusters are its own.
    pub(crate) named: Option<(String, u64, u32)>,
    pub(crate) kept: usize,
    /// Holds the clusters of an existing file: when it is removed meanwhile nobody gets them while it is
    /// read and written here.
    pub(crate) hold: Option<Arc<()>>,
}

/// What a file is on the disk: size, first cluster, all its clusters.
type Found = (u64, u32, Vec<u32>);

/// The same work on both kinds of volume; `$geo`: their field with the cluster size, `$max`: largest file.
macro_rules! growing {
    ($vol:ty, $geo:ident, $max:expr) => {
        impl $vol {
            /// Starts a file written piece by piece; the number that names it from now on.
            pub fn grow_begin(&mut self, dev: &mut impl Dev) -> R<u32> {
                self.begin(dev)?;
                let id = self.growing.iter().map(|g| g.id).max().unwrap_or(0) + 1;
                self.growing.push(Growing {
                    id,
                    ..Growing::default()
                });
                Ok(id)
            }

            fn grown(&self, id: u32) -> R<usize> {
                self.growing
                    .iter()
                    .position(|g| g.id == id)
                    .ok_or(Error::NotFound)
            }

            /// Opens the existing file at `path` to be read, changed and to grow; its number and size.
            pub fn grow_open(&mut self, dev: &mut impl Dev, path: &str) -> R<(u32, u64)> {
                let (size, first, chain) = self.found(dev, path)?;
                let id = self.grow_begin(dev)?;
                // (an exFAT file may lie without a chain in the table)
                self.table.link(&chain);
                let hold = self.held.hold(&chain);
                if let Some(g) = self.growing.last_mut() {
                    g.kept = chain.len();
                    g.hold = Some(hold);
                    g.chain = chain;
                    g.size = size;
                    g.named = Some((path.into(), size, first));
                }
                Ok((id, size))
            }

            /// Whether the existing file behind it is still what was opened: else its clusters belong to
            /// someone else now.
            fn unchanged(&self, dev: &mut impl Dev, k: usize) -> R<()> {
                let Some((path, size, first)) = &self.growing[k].named else {
                    return Ok(());
                };
                // (its chain in the table may be cut or longer by now, its entry changes at the end)
                let e = self.entry(dev, path)?.2.ok_or(Error::NotFound)?;
                if (u64::from(e.size), e.first) == (*size, *first) && !e.dir() {
                    Ok(())
                } else {
                    Err(Error::NotFound)
                }
            }

            /// Cuts it to `len` bytes (not more than it has).
            pub fn grow_cut(&mut self, dev: &mut impl Dev, id: u32, len: u64) -> R<()> {
                let k = self.grown(id)?;
                self.unchanged(dev, k)?;
                let keep = len.div_ceil(self.$geo.cluster) as usize;
                let g = &mut self.growing[k];
                if len > g.size {
                    return Err(Error::Damaged);
                }
                let gone = g.chain.split_off(keep);
                g.kept = g.kept.min(keep);
                g.size = len;
                let last = g.chain.last().copied();
                self.give_back(&gone);
                self.table.link(last.as_slice());
                Ok(())
            }

            /// Appends `data` to it.
            pub fn grow_add(&mut self, dev: &mut impl Dev, id: u32, data: &[u8]) -> R<()> {
                let k = self.grown(id)?;
                self.unchanged(dev, k)?;
                let size = self.growing[k].size;
                let end = size + data.len() as u64;
                if end > $max {
                    return Err(Error::TooLarge);
                }
                let cluster = self.$geo.cluster;
                let have = self.growing[k].chain.len() as u64;
                // room first: a refused piece changes nothing
                let more = self.alloc((end.div_ceil(cluster) - have) as usize)?;
                if let Some(hold) = &self.growing[k].hold {
                    self.held.more(hold, &more);
                }
                let written = self.append_to(dev, k, &more, data);
                if written.is_err() {
                    let last = self.growing[k].chain.last().copied();
                    self.give_back(&more);
                    self.table.link(last.as_slice());
                }
                written
            }

            fn append_to(
                &mut self,
                dev: &mut impl Dev,
                k: usize,
                more: &[u32],
                data: &[u8],
            ) -> R<()> {
                let (cluster, size) = (self.$geo.cluster, self.growing[k].size);
                let have = self.growing[k].chain.len() as u64;
                if let (Some(last), Some(next)) = (self.growing[k].chain.last(), more.first()) {
                    self.table.set(*last, *next);
                }
                let into_last = ((have * cluster - size) as usize).min(data.len());
                if into_last > 0 {
                    let last = self.growing[k].chain[have as usize - 1];
                    let at = self.offset(last) + size % cluster;
                    write_bytes(dev, at, &data[..into_last])?;
                }
                write_chain(dev, (more, cluster), |c| self.offset(c), &data[into_last..])?;
                let g = &mut self.growing[k];
                g.chain.extend_from_slice(more);
                g.size = size + data.len() as u64;
                Ok(())
            }

            /// Reads its bytes from `at` on; how many.
            pub fn grow_read(
                &self,
                dev: &mut impl Dev,
                id: u32,
                at: u64,
                buf: &mut [u8],
            ) -> R<usize> {
                let g = &self.growing[self.grown(id)?];
                let want = g.size.saturating_sub(at).min(buf.len() as u64) as usize;
                let place = |c| self.offset(c);
                read_chain(
                    dev,
                    (&g.chain, self.$geo.cluster),
                    place,
                    at,
                    &mut buf[..want],
                )?;
                Ok(want)
            }

            /// Overwrites its bytes from `at` on (all of them inside it).
            pub fn grow_over(&self, dev: &mut impl Dev, id: u32, at: u64, data: &[u8]) -> R<()> {
                let k = self.grown(id)?;
                self.unchanged(dev, k)?;
                let g = &self.growing[k];
                if at + data.len() as u64 > g.size {
                    return Err(Error::Damaged);
                }
                let cluster = self.$geo.cluster;
                let mut done = 0;
                while done < data.len() {
                    let pos = at + done as u64;
                    let n = ((cluster - pos % cluster) as usize).min(data.len() - done);
                    let c = g.chain[(pos / cluster) as usize];
                    write_bytes(dev, self.offset(c) + pos % cluster, &data[done..done + n])?;
                    done += n;
                }
                Ok(())
            }

            /// The entry at `from` is at `to` now, with all below it: an existing file that grows
            /// there is found by its new name.
            pub(crate) fn grow_renamed(&mut self, from: &str, to: &str) {
                for named in self.growing.iter_mut().filter_map(|g| g.named.as_mut()) {
                    if let Some(rest) = below(&named.0, from) {
                        named.0 = format!("{to}/{rest}");
                    }
                }
            }

            /// It is given up: its clusters are free again (those of an existing file stay).
            pub fn grow_drop(&mut self, dev: &mut impl Dev, id: u32) -> R<()> {
                let k = self.grown(id)?;
                let own = self.unchanged(dev, k).is_ok();
                let g = self.growing.remove(k);
                self.give_back(&g.chain[g.kept..]);
                // (the clusters of a file that was removed meanwhile are free already)
                if own {
                    self.table.link(g.chain[..g.kept].last().copied().as_slice());
                }
                self.end(dev)
            }

            /// After a repair (it frees what no name points at): the clusters of the files being
            /// written are taken again.
            pub(crate) fn hold_growing(&mut self, dev: &mut impl Dev) -> R<()> {
                if self.growing.is_empty() {
                    return Ok(());
                }
                for k in 0..self.growing.len() {
                    // (those of a file that was removed meanwhile are only held)
                    if self.unchanged(dev, k).is_ok() {
                        let chain = self.growing[k].chain.clone();
                        self.take(&chain);
                    }
                }
                self.begin(dev)
            }
        }
    };
}

growing!(Fat, geo, u64::from(u32::MAX));
growing!(ExFat, g, u64::MAX / 2);

impl Fat {
    fn found(&self, dev: &mut impl Dev, path: &str) -> R<Found> {
        let e = self.entry(dev, path)?.2.ok_or(Error::NotFound)?;
        if e.dir() {
            return Err(Error::WrongKind);
        }
        let chain = if e.first == 0 {
            Vec::new()
        } else {
            self.table.chain(e.first)?
        };
        // clusters behind its size are nobody's: not this file's to grow into
        if chain.len() as u64 != u64::from(e.size).div_ceil(self.geo.cluster) {
            return Err(Error::Damaged);
        }
        Ok((u64::from(e.size), e.first, chain))
    }

    fn give_back(&mut self, chain: &[u32]) {
        for c in chain {
            self.table.set(*c, 0);
        }
    }

    fn take(&mut self, chain: &[u32]) {
        self.table.link(chain);
    }

    /// The file is complete: it becomes the content of `path` (made or replaced).
    pub fn grow_end(&mut self, dev: &mut impl Dev, id: u32, path: &str, now: u64) -> R<()> {
        let k = self.grown(id)?;
        let (place, l, old) = self.entry(dev, path)?;
        if old.as_ref().is_some_and(Ent::dir) {
            return Err(Error::WrongKind);
        }
        let (_, n) = crate::common::split(path)?;
        let units = name::long(n)?;
        let first = self.growing[k].chain.first().copied().unwrap_or(0);
        self.unchanged(dev, k)?;
        let g = &self.growing[k];
        let ext = (first, g.size as u32, g.named.is_none());
        self.change(
            dev,
            |fat, dev| {
                fat.name_file(dev, (place, &l, old), (n, &units), ext, now)?;
                // named now: a repair finds it by its name
                fat.growing.remove(k);
                Ok(())
            },
            0,
        )
    }
}

impl ExFat {
    fn found(&self, dev: &mut impl Dev, path: &str) -> R<Found> {
        let e = self.entry(dev, path)?.2.ok_or(Error::NotFound)?;
        if e.dir() {
            return Err(Error::WrongKind);
        }
        let chain = self.clusters_of(e.first, e.size, e.contiguous)?;
        // a part allocated and never written would show old bytes; clusters behind its size are nobody's
        let whole = e.contiguous || e.first == 0 || self.table.chain(e.first)?.len() == chain.len();
        if e.valid != e.size || !whole {
            return Err(Error::Damaged);
        }
        Ok((e.size, e.first, chain))
    }

    fn give_back(&mut self, chain: &[u32]) {
        for c in chain {
            self.bitmap.mark(*c, false);
            self.table.set(*c, 0);
        }
    }

    fn take(&mut self, chain: &[u32]) {
        for c in chain {
            self.bitmap.mark(*c, true);
        }
        self.table.link(chain);
    }

    /// The file is complete: it becomes the content of `path` (made or replaced).
    pub fn grow_end(&mut self, dev: &mut impl Dev, id: u32, path: &str, now: u64) -> R<()> {
        let k = self.grown(id)?;
        let first = self.growing[k].chain.first().copied().unwrap_or(0);
        self.unchanged(dev, k)?;
        let (size, replaced) = (self.growing[k].size, self.growing[k].named.is_none());
        self.name_file(dev, path, (first, size, replaced), now, |x| {
            x.growing.remove(k);
        })
    }
}
