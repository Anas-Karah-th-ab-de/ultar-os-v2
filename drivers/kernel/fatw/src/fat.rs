//! FAT16 and FAT32: the volume, its dirty bit, and the changes a person makes on a stick.

use crate::common::{
    dos_time, flush, le16, le32, put32, read_bytes, read_chain, split, write_bytes, write_chain, Dev,
    Error, R,
};
use crate::fat_dir::{long_entries, set_first, short_entry, Ent, Listing, DIR, FREE, MAX_SLOTS};
use crate::grow::Growing;
use crate::name;
use crate::table::Table;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// Where a FAT volume's parts lie (bytes from the start of the partition).
#[derive(Debug, Clone)]
pub(crate) struct Geo {
    pub(crate) cluster: u64,
    pub(crate) fats: Vec<u64>,
    pub(crate) root_at: u64,
    pub(crate) root_bytes: u64,
    pub(crate) heap_at: u64,
    pub(crate) root: u32,
    pub(crate) fat32: bool,
    pub(crate) fsinfo: Option<u64>,
}

/// A folder: the fixed root region of FAT16, or a cluster chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Root16,
    Chain(u32),
}

/// An opened FAT16/FAT32 volume, kept while it is mounted.
pub struct Fat {
    pub(crate) geo: Geo,
    pub(crate) table: Table,
    /// The dirty bit is set on the disk now (a change is under way, or the volume was not
    /// closed cleanly).
    pub(crate) marked: bool,
    pub(crate) hint: u32,
    /// Files that are being written piece by piece (`grow.rs`).
    pub(crate) growing: Vec<Growing>,
}

fn geometry(b: &[u8]) -> R<(Geo, u32)> {
    let sector = u64::from(le16(b, 11));
    let spc = u64::from(b[13]);
    let reserved = u64::from(le16(b, 14));
    let nfats = u64::from(b[16]);
    let root_entries = u64::from(le16(b, 17));
    let total = if le16(b, 19) != 0 {
        u64::from(le16(b, 19))
    } else {
        u64::from(le32(b, 32))
    };
    let fat_secs = if le16(b, 22) != 0 {
        u64::from(le16(b, 22))
    } else {
        u64::from(le32(b, 36))
    };
    if !matches!(sector, 512 | 1024 | 2048 | 4096)
        || !spc.is_power_of_two()
        || reserved == 0
        || !(1..=2).contains(&nfats)
        || b[510..512] != [0x55, 0xAA]
    {
        return Err(Error::NotFat);
    }
    let root_secs = (root_entries * 32).div_ceil(sector);
    let data_sec = reserved + nfats * fat_secs + root_secs;
    let clusters = total.checked_sub(data_sec).ok_or(Error::Damaged)? / spc;
    let fat32 = root_entries == 0 && le16(b, 22) == 0;
    if clusters < 4085 || (!fat32 && clusters >= 65_525) || clusters > 0x0FFF_FFF5 {
        return Err(Error::NotFat);
    }
    let fsinfo = (fat32 && le16(b, 48) != 0 && le16(b, 48) != 0xFFFF)
        .then(|| u64::from(le16(b, 48)) * sector);
    let geo = Geo {
        cluster: sector * spc,
        fats: (0..nfats)
            .map(|i| (reserved + i * fat_secs) * sector)
            .collect(),
        root_at: (reserved + nfats * fat_secs) * sector,
        root_bytes: root_secs * sector,
        heap_at: data_sec * sector,
        root: if fat32 { le32(b, 44) } else { 0 },
        fat32,
        fsinfo,
    };
    let need = (clusters + 2) * if fat32 { 4 } else { 2 };
    if need > fat_secs * sector || need > crate::MAX_TABLE {
        return Err(Error::Damaged);
    }
    Ok((geo, clusters as u32))
}

impl Fat {
    /// Opens the volume (the table is read into memory). [`Fat::mount`] also repairs it.
    pub fn open(dev: &mut impl Dev) -> R<Fat> {
        let boot = read_bytes(dev, 0, 512)?;
        let (geo, clusters) = geometry(&boot)?;
        let width = if geo.fat32 {
            (4, 0x0FFF_FFFF)
        } else {
            (2, 0xFFFF)
        };
        let table = Table::load(dev, geo.fats[0], width, clusters)?;
        let flag = boot[geo.flag_at()] & 1 != 0;
        let clean_bit = if geo.fat32 { 0x0800_0000 } else { 0x8000 };
        let fat = Fat {
            marked: flag || table.raw(1) & clean_bit == 0,
            table,
            hint: 2,
            growing: Vec::new(),
            geo,
        };
        if fat.geo.fat32 && !fat.table.valid(fat.geo.root) {
            return Err(Error::Damaged);
        }
        Ok(fat)
    }

    /// Opens the volume and, when it was not closed cleanly, repairs it first. `true`: it was
    /// repaired.
    pub fn mount(dev: &mut impl Dev) -> R<(Fat, bool)> {
        let mut fat = Fat::open(dev)?;
        let dirty = fat.marked;
        if dirty {
            fat.repair(dev)?;
        }
        Ok((fat, dirty))
    }

    /// Whether the volume is marked as not closed cleanly.
    pub fn dirty(&self) -> bool {
        self.marked
    }

    /// Bytes of one cluster.
    pub fn cluster_size(&self) -> u64 {
        self.geo.cluster
    }

    /// Clusters of the volume.
    pub fn cluster_count(&self) -> u64 {
        u64::from(self.table.clusters)
    }

    /// Free bytes.
    pub fn free_bytes(&self) -> u64 {
        u64::from(self.free_clusters()) * self.geo.cluster
    }

    pub(crate) fn free_clusters(&self) -> u32 {
        (2..self.table.clusters + 2)
            .filter(|c| self.table.get(*c) == 0)
            .count() as u32
    }

    pub(crate) fn offset(&self, c: u32) -> u64 {
        self.geo.heap_at + u64::from(c - 2) * self.geo.cluster
    }

    /// The raw slots of a folder and where each lies.
    pub(crate) fn listing(&self, dev: &mut impl Dev, place: Place) -> R<Listing> {
        let (mut raw, mut at) = (Vec::new(), Vec::new());
        let runs: Vec<(u64, u64)> = match place {
            Place::Root16 => vec![(self.geo.root_at, self.geo.root_bytes)],
            Place::Chain(first) => self
                .table
                .chain(first)?
                .into_iter()
                .map(|c| (self.offset(c), self.geo.cluster))
                .collect(),
        };
        for (off, len) in runs {
            if at.len() >= MAX_SLOTS {
                break;
            }
            raw.extend(read_bytes(dev, off, len as usize)?);
            at.extend((0..len / 32).map(|i| off + i * 32));
        }
        Ok(Listing::parse(raw, at))
    }

    pub(crate) fn root(&self) -> Place {
        if self.geo.fat32 {
            Place::Chain(self.geo.root)
        } else {
            Place::Root16
        }
    }

    pub(crate) fn place_of(&self, ent: &Ent) -> Place {
        if ent.first == 0 {
            self.root()
        } else {
            Place::Chain(ent.first)
        }
    }

    /// The folder at `parts` below the root.
    pub(crate) fn folder(&self, dev: &mut impl Dev, parts: &[&str]) -> R<Place> {
        let mut place = self.root();
        for p in parts {
            let l = self.listing(dev, place)?;
            let e = l.find(p).ok_or(Error::NotFound)?;
            if !e.dir() {
                return Err(Error::WrongKind);
            }
            place = self.place_of(e);
        }
        Ok(place)
    }

    /// The entry at `path`, the folder that holds it and that folder's listing.
    pub(crate) fn entry(&self, dev: &mut impl Dev, path: &str) -> R<(Place, Listing, Option<Ent>)> {
        let (parts, n) = split(path)?;
        let place = self.folder(dev, &parts)?;
        let l = self.listing(dev, place)?;
        let e = l.find(n).cloned();
        Ok((place, l, e))
    }

    /// The entries of the folder at `path` (`""`: the root): name, folder, size.
    pub fn list(&self, dev: &mut impl Dev, path: &str) -> R<Vec<(String, bool, u64)>> {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let place = self.folder(dev, &parts)?;
        let l = self.listing(dev, place)?;
        Ok(l.ents
            .iter()
            .filter(|e| !e.dot())
            .map(|e| (e.name.clone(), e.dir(), u64::from(e.size)))
            .collect())
    }

    /// The whole file at `path`.
    pub fn read_file(&self, dev: &mut impl Dev, path: &str) -> R<Vec<u8>> {
        let (_, _, e) = self.entry(dev, path)?;
        let e = e.ok_or(Error::NotFound)?;
        if e.dir() {
            return Err(Error::WrongKind);
        }
        let mut out = Vec::with_capacity(e.size as usize);
        if e.size > 0 {
            for c in self.table.chain(e.first)? {
                let take = (u64::from(e.size) - out.len() as u64).min(self.geo.cluster);
                out.extend(read_bytes(dev, self.offset(c), take as usize)?);
                if out.len() as u64 >= u64::from(e.size) {
                    break;
                }
            }
        }
        if out.len() as u64 != u64::from(e.size) {
            return Err(Error::Damaged);
        }
        Ok(out)
    }

    /// Reads the file at `path` from byte `at` on into `buf`; the bytes read (0 at or behind the end).
    pub fn read_at(&self, dev: &mut impl Dev, path: &str, at: u64, buf: &mut [u8]) -> R<usize> {
        let e = self.entry(dev, path)?.2.ok_or(Error::NotFound)?;
        if e.dir() {
            return Err(Error::WrongKind);
        }
        let want = u64::from(e.size).saturating_sub(at).min(buf.len() as u64) as usize;
        if want > 0 {
            let chain = self.table.chain(e.first)?;
            let place = |c| self.offset(c);
            read_chain(dev, (&chain, self.geo.cluster), place, at, &mut buf[..want])?;
        }
        Ok(want)
    }

    /// Marks the volume dirty on the disk before the first write of a change.
    pub(crate) fn begin(&mut self, dev: &mut impl Dev) -> R<()> {
        if !self.marked {
            self.set_flag(dev, true)?;
            flush(dev)?;
            self.marked = true;
        }
        Ok(())
    }

    /// Ends a change: the table and the free count are on the disk, the dirty bit is cleared.
    pub(crate) fn end(&mut self, dev: &mut impl Dev) -> R<()> {
        let copies = self.geo.fats.clone();
        self.table.store(dev, &copies)?;
        self.write_fsinfo(dev)?;
        flush(dev)?;
        // clusters of a file being written have no name yet: the volume stays marked
        if !self.growing.is_empty() {
            return Ok(());
        }
        self.set_flag(dev, false)?;
        flush(dev)?;
        self.marked = false;
        Ok(())
    }

    fn set_flag(&mut self, dev: &mut impl Dev, dirty: bool) -> R<()> {
        let at = self.geo.flag_at() as u64;
        let mut b = read_bytes(dev, at, 1)?;
        b[0] = if dirty { b[0] | 1 } else { b[0] & !1 };
        write_bytes(dev, at, &b)
    }

    fn write_fsinfo(&mut self, dev: &mut impl Dev) -> R<()> {
        let Some(at) = self.geo.fsinfo else {
            return Ok(());
        };
        let mut s = read_bytes(dev, at, 512)?;
        if le32(&s, 0) != 0x4161_5252 || le32(&s, 484) != 0x6141_7272 {
            return Ok(());
        }
        put32(&mut s, 488, self.free_clusters());
        put32(&mut s, 492, self.hint.max(2));
        write_bytes(dev, at, &s)
    }

    /// `n` free clusters, linked into one chain (in memory; [`Fat::end`] writes the table).
    pub(crate) fn alloc(&mut self, n: usize) -> R<Vec<u32>> {
        if n == 0 {
            return Ok(Vec::new());
        }
        let t = &self.table;
        let got = t.free_from(self.hint, n, |c| t.get(c) != 0);
        if got.len() < n {
            return Err(Error::NoSpace);
        }
        self.table.link(&got);
        self.hint = got[n - 1] + 1;
        Ok(got)
    }

    /// Writes `data` into the clusters `chain` (the tail of the last one is zero).
    pub(crate) fn write_data(&self, dev: &mut impl Dev, chain: &[u32], data: &[u8]) -> R<()> {
        write_chain(dev, (chain, self.geo.cluster), |c| self.offset(c), data)
    }

    /// Stores the whole file `data` at `path` (made, or replaced: the old content stays until
    /// the new one is complete on the disk). `now`: seconds since 1970.
    pub fn write_file(&mut self, dev: &mut impl Dev, path: &str, data: &[u8], now: u64) -> R<()> {
        u32::try_from(data.len()).map_err(|_| Error::TooLarge)?;
        let (place, l, old) = self.entry(dev, path)?;
        if old.as_ref().is_some_and(Ent::dir) {
            return Err(Error::WrongKind);
        }
        let (_, n) = split(path)?;
        let units = name::long(n)?;
        let need = data.len().div_ceil(self.geo.cluster as usize);
        self.change(
            dev,
            |fat, dev| fat.put_file(dev, (place, &l, old), (n, &units), data, now),
            need,
        )
    }

    fn put_file(
        &mut self,
        dev: &mut impl Dev,
        (place, l, old): (Place, &Listing, Option<Ent>),
        (n, units): (&str, &[u16]),
        data: &[u8],
        now: u64,
    ) -> R<()> {
        let size = data.len() as u32;
        let need = data.len().div_ceil(self.geo.cluster as usize);
        let chain = self.alloc(need)?;
        self.write_data(dev, &chain, data)?;
        let first = chain.first().copied().unwrap_or(0);
        let ext = (first, size, true);
        self.name_file(dev, (place, l, old), (n, units), ext, now)
    }

    /// The entry of a file whose `size` bytes start at cluster `first` (0: none): the one at its name
    /// changed (its old clusters go when `replaced`), or a new one.
    pub(crate) fn name_file(
        &mut self,
        dev: &mut impl Dev,
        (place, l, old): (Place, &Listing, Option<Ent>),
        (n, units): (&str, &[u16]),
        (first, size, replaced): (u32, u32, bool),
        now: u64,
    ) -> R<()> {
        // the chain is on the disk before a name points at it
        let copies = self.geo.fats.clone();
        self.table.store(dev, &copies)?;
        match old {
            Some(e) => {
                let mut s = read_bytes(dev, l.at[e.slot], 32)?;
                let (date, time) = dos_time(now);
                set_first(&mut s, first);
                put32(&mut s, 28, size);
                s[22..24].copy_from_slice(&time.to_le_bytes());
                s[24..26].copy_from_slice(&date.to_le_bytes());
                write_bytes(dev, l.at[e.slot], &s)?;
                if replaced {
                    self.release(e.first);
                }
            }
            None => self.add(dev, place, (n, units), 0x20, (first, size), now)?,
        }
        Ok(())
    }

    /// Runs a change between [`Fat::begin`] and [`Fat::end`]; one that fails half way is put
    /// right by the repair at once (and else at the next mount: the volume stays dirty).
    /// `clusters`: how many it needs at most (refused before anything is written).
    pub(crate) fn change<D: Dev>(
        &mut self,
        dev: &mut D,
        f: impl FnOnce(&mut Fat, &mut D) -> R<()>,
        clusters: usize,
    ) -> R<()> {
        if clusters as u64 > u64::from(self.free_clusters()) {
            return Err(Error::NoSpace);
        }
        self.begin(dev)?;
        match f(self, dev) {
            Ok(()) => self.end(dev),
            Err(e) => {
                let _ = self.repair(dev).and_then(|_| self.hold_growing(dev));
                Err(e)
            }
        }
    }

    /// Frees the chain from `first` (a damaged one is left to the repair).
    pub(crate) fn release(&mut self, first: u32) {
        if first == 0 {
            return;
        }
        if let Ok(chain) = self.table.chain(first) {
            for c in chain {
                self.table.set(c, 0);
            }
        }
    }

    /// Adds the entries of a new name to the folder `place` (it grows by a cluster when full).
    pub(crate) fn add(
        &mut self,
        dev: &mut impl Dev,
        place: Place,
        (n, units): (&str, &[u16]),
        attr: u8,
        ext: (u32, u32),
        now: u64,
    ) -> R<()> {
        let mut l = self.listing(dev, place)?;
        let short = match name::exact(n) {
            Some(s) if !l.shorts.contains(&s) => (s, false),
            _ => (name::alias(n, |s| l.shorts.contains(s))?, true),
        };
        let mut ents: Vec<[u8; 32]> = if short.1 {
            long_entries(units, &short.0)
        } else {
            Vec::new()
        };
        ents.push(short_entry(&short.0, attr, ext, dos_time(now)));
        let start = match l.free_run(ents.len()) {
            Some(s) => s,
            None => {
                self.grow(dev, place)?;
                l = self.listing(dev, place)?;
                l.free_run(ents.len()).ok_or(Error::NoSpace)?
            }
        };
        // behind the end marker: the slot after the new ones becomes the end first
        let after = start + ents.len();
        if l.past_end(start) && after < l.at.len() && l.raw[after * 32] != 0 {
            write_bytes(dev, l.at[after], &[0u8; 32])?;
        }
        for (k, e) in ents.iter().enumerate() {
            write_bytes(dev, l.at[start + k], e)?;
        }
        Ok(())
    }

    /// One more (zeroed) cluster at the end of a folder's chain.
    fn grow(&mut self, dev: &mut impl Dev, place: Place) -> R<()> {
        let Place::Chain(first) = place else {
            return Err(Error::NoSpace);
        };
        let chain = self.table.chain(first)?;
        if (chain.len() as u64 + 1) * self.geo.cluster / 32 > MAX_SLOTS as u64 {
            return Err(Error::NoSpace);
        }
        let new = self.alloc(1)?;
        write_bytes(
            dev,
            self.offset(new[0]),
            &vec![0u8; self.geo.cluster as usize],
        )?;
        if let Some(last) = chain.last() {
            self.table.set(*last, new[0]);
        }
        let copies = self.geo.fats.clone();
        self.table.store(dev, &copies)
    }

    /// Makes the folder `path`.
    pub fn mkdir(&mut self, dev: &mut impl Dev, path: &str, now: u64) -> R<()> {
        let (place, _, old) = self.entry(dev, path)?;
        if old.is_some() {
            return Err(Error::Exists);
        }
        let (_, n) = split(path)?;
        let units = name::long(n)?;
        self.change(dev, |fat, dev| fat.put_dir(dev, place, (n, &units), now), 2)
    }

    fn put_dir(
        &mut self,
        dev: &mut impl Dev,
        place: Place,
        (n, units): (&str, &[u16]),
        now: u64,
    ) -> R<()> {
        let c = self.alloc(1)?[0];
        let parent = match place {
            Place::Chain(p) if !(self.geo.fat32 && p == self.geo.root) => p,
            _ => 0,
        };
        let mut buf = vec![0u8; self.geo.cluster as usize];
        let t = dos_time(now);
        buf[..32].copy_from_slice(&short_entry(b".          ", DIR, (c, 0), t));
        buf[32..64].copy_from_slice(&short_entry(b"..         ", DIR, (parent, 0), t));
        write_bytes(dev, self.offset(c), &buf)?;
        let copies = self.geo.fats.clone();
        self.table.store(dev, &copies)?;
        self.add(dev, place, (n, units), DIR, (c, 0), now)
    }

    /// Removes the file or the empty folder at `path`.
    pub fn remove(&mut self, dev: &mut impl Dev, path: &str) -> R<()> {
        let (_, l, e) = self.entry(dev, path)?;
        let e = e.ok_or(Error::NotFound)?;
        if e.dir() {
            let inner = self.listing(dev, self.place_of(&e))?;
            if inner.ents.iter().any(|x| !x.dot()) {
                return Err(Error::NotEmpty);
            }
        }
        self.change(
            dev,
            |fat, dev| {
                fat.drop_entry(dev, &l, &e)?;
                fat.release(e.first);
                Ok(())
            },
            0,
        )
    }

    /// Marks the slots of `e` free: the short entry first (its long-name entries left behind
    /// are dropped by the repair should the stop come in between).
    pub(crate) fn drop_entry(&self, dev: &mut impl Dev, l: &Listing, e: &Ent) -> R<()> {
        for s in core::iter::once(e.slot).chain(e.lfn.iter().copied()) {
            let mut b = read_bytes(dev, l.at[s], 32)?;
            b[0] = FREE;
            write_bytes(dev, l.at[s], &b)?;
        }
        Ok(())
    }
}

impl Geo {
    /// The boot sector byte that holds the dirty bit (bit 0).
    pub(crate) fn flag_at(&self) -> usize {
        if self.fat32 {
            0x41
        } else {
            0x25
        }
    }
}
