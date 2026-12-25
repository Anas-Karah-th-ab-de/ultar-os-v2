//! exFAT: the volume, its allocation bitmap and dirty flag, and the changes a person makes.

use crate::common::{
    filled, flush, le16, le32, le64, pieces, read_bytes, read_chain, room, split, write_bytes,
    write_chain, Dev, Error, R,
};
use crate::exfat_dir::{entry_set, set_stream, Stream, XEnt, XListing, BITMAP, MAX_SLOTS, UPCASE};
use crate::grow::Growing;
use crate::name;
use crate::reading::Held;
use crate::table::Table;
use crate::times::{of_exfat, set_exfat, Item, Ns, When};
use alloc::collections::BTreeSet;
use alloc::vec::Vec;

/// Where an exFAT volume's parts lie (bytes from the start of the partition).
#[derive(Debug, Clone)]
pub(crate) struct XGeo {
    pub(crate) cluster: u64,
    pub(crate) fat_at: u64,
    pub(crate) heap_at: u64,
    pub(crate) root: u32,
}

/// The allocation bitmap in memory, with the disk offsets of its sectors.
pub(crate) struct Bitmap {
    pub(crate) bits: Vec<u8>,
    pub(crate) sectors: Vec<u64>,
    pub(crate) changed: BTreeSet<usize>,
    /// Its own clusters (never free).
    pub(crate) own: Vec<u32>,
}

impl Bitmap {
    pub(crate) fn used(&self, c: u32) -> bool {
        let i = (c - 2) as usize;
        self.bits
            .get(i / 8)
            .is_some_and(|b| b & (1 << (i % 8)) != 0)
    }

    pub(crate) fn mark(&mut self, c: u32, on: bool) {
        let i = (c - 2) as usize;
        if let Some(b) = self.bits.get_mut(i / 8) {
            let new = if on {
                *b | 1 << (i % 8)
            } else {
                *b & !(1 << (i % 8))
            };
            if new != *b {
                *b = new;
                self.changed.insert(i / 8 / 512);
            }
        }
    }

    fn store(&mut self, dev: &mut impl Dev) -> R<()> {
        for s in core::mem::take(&mut self.changed) {
            let at = *self.sectors.get(s).ok_or(Error::Damaged)?;
            let mut buf = [0u8; 512];
            let from = s * 512;
            let to = (from + 512).min(self.bits.len());
            buf[..to - from].copy_from_slice(&self.bits[from..to]);
            write_bytes(dev, at, &buf)?;
        }
        Ok(())
    }
}

/// A folder: the root (its chain), or a folder's clusters as its entry names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct XPlace {
    pub(crate) first: u32,
    /// Bytes (0: the root, its whole chain).
    pub(crate) bytes: u64,
    pub(crate) contiguous: bool,
}

/// An opened exFAT volume, kept while it is mounted.
pub struct ExFat {
    pub(crate) g: XGeo,
    pub(crate) table: Table,
    pub(crate) bitmap: Bitmap,
    pub(crate) upcase: Vec<u16>,
    pub(crate) marked: bool,
    pub(crate) hint: u32,
    /// Files that are being written piece by piece (`grow.rs`).
    pub(crate) growing: Vec<Growing>,
    /// Clusters nobody gets while somebody reads them (`reading.rs`).
    pub(crate) held: Held,
}

fn geometry(b: &[u8]) -> R<(XGeo, u32)> {
    let zeros = b[11..64].iter().all(|x| *x == 0);
    if &b[3..11] != b"EXFAT   " || b[510..512] != [0x55, 0xAA] || !zeros || b[110] != 1 {
        return Err(Error::NotFat);
    }
    let (ss, cs) = (u32::from(b[108]), u32::from(b[109]));
    if !(9..=12).contains(&ss) || cs > 25 - ss {
        return Err(Error::Damaged);
    }
    let sector = 1u64 << ss;
    let g = XGeo {
        cluster: sector << cs,
        fat_at: u64::from(le32(b, 80)) * sector,
        heap_at: u64::from(le32(b, 88)) * sector,
        root: le32(b, 96),
    };
    let clusters = le32(b, 92);
    let fat_bytes = u64::from(le32(b, 84)) * sector;
    let volume = le64(b, 72).saturating_mul(sector);
    let fits = g.heap_at + u64::from(clusters) * g.cluster <= volume
        && (u64::from(clusters) + 2) * 4 <= fat_bytes
        && g.fat_at + fat_bytes <= g.heap_at;
    if !fits || clusters == 0 || (u64::from(clusters) + 2) * 4 > crate::MAX_TABLE {
        return Err(Error::Damaged);
    }
    Ok((g, clusters))
}

impl ExFat {
    /// Opens the volume: table, bitmap and up-case table are read. [`ExFat::mount`] also
    /// repairs it.
    pub fn open(dev: &mut impl Dev) -> R<ExFat> {
        let boot = read_bytes(dev, 0, 512)?;
        let (g, clusters) = geometry(&boot)?;
        let table = Table::load(dev, g.fat_at, (4, 0xFFFF_FFFF), clusters)?;
        let mut x = ExFat {
            g,
            table,
            bitmap: Bitmap {
                bits: Vec::new(),
                sectors: Vec::new(),
                changed: BTreeSet::new(),
                own: Vec::new(),
            },
            upcase: Vec::new(),
            marked: le16(&boot, 106) & 2 != 0,
            hint: 2,
            growing: Vec::new(),
            held: Held::default(),
        };
        if !x.table.valid(x.g.root) {
            return Err(Error::Damaged);
        }
        let root = x.listing(dev, x.root())?;
        let find = |t: u8| {
            root.system
                .iter()
                .find(|s| s.0 == t)
                .copied()
                .ok_or(Error::Damaged)
        };
        let (_, bf, bl) = find(BITMAP)?;
        let (_, uf, ul) = find(UPCASE)?;
        x.load_bitmap(dev, bf, bl)?;
        x.load_upcase(dev, uf, ul)?;
        Ok(x)
    }

    /// Opens the volume and repairs it first when it was not closed cleanly (`true`).
    pub fn mount(dev: &mut impl Dev) -> R<(ExFat, bool)> {
        let mut x = ExFat::open(dev)?;
        let dirty = x.marked;
        if dirty {
            x.repair(dev)?;
        }
        Ok((x, dirty))
    }

    /// Whether the volume is marked as not closed cleanly.
    pub fn dirty(&self) -> bool {
        self.marked
    }

    /// Bytes of one cluster.
    pub fn cluster_size(&self) -> u64 {
        self.g.cluster
    }

    /// Clusters of the volume.
    pub fn cluster_count(&self) -> u64 {
        u64::from(self.table.clusters)
    }

    /// Free bytes.
    pub fn free_bytes(&self) -> u64 {
        u64::from(self.free_clusters()) * self.g.cluster
    }

    fn free_clusters(&self) -> u32 {
        (2..self.table.clusters + 2)
            .filter(|c| !self.bitmap.used(*c))
            .count() as u32
    }

    pub(crate) fn root(&self) -> XPlace {
        XPlace {
            first: self.g.root,
            bytes: 0,
            contiguous: false,
        }
    }

    pub(crate) fn offset(&self, c: u32) -> u64 {
        self.g.heap_at + u64::from(c - 2) * self.g.cluster
    }

    /// The clusters of data that starts at `first` and is `bytes` long (0: a whole chain).
    pub(crate) fn clusters_of(&self, first: u32, bytes: u64, contiguous: bool) -> R<Vec<u32>> {
        if first == 0 {
            return if bytes == 0 {
                Ok(Vec::new())
            } else {
                Err(Error::Damaged)
            };
        }
        let n = bytes.div_ceil(self.g.cluster);
        if contiguous {
            let last = u64::from(first) + n;
            if n == 0 || last > u64::from(self.table.clusters) + 2 || !self.table.valid(first) {
                return Err(Error::Damaged);
            }
            let mut all = Vec::new();
            room(&mut all, n as usize)?;
            all.extend(first..last as u32);
            return Ok(all);
        }
        let chain = self.table.chain(first)?;
        if bytes == 0 {
            return Ok(chain);
        }
        if (chain.len() as u64) < n {
            return Err(Error::Damaged);
        }
        Ok(chain[..n as usize].to_vec())
    }

    fn load_bitmap(&mut self, dev: &mut impl Dev, first: u32, len: u64) -> R<()> {
        let need = u64::from(self.table.clusters).div_ceil(8);
        // (as many clusters as it takes: a list of what a longer one names could be larger than the memory)
        if len < need || len.div_ceil(self.g.cluster) != need.div_ceil(self.g.cluster) {
            return Err(Error::Damaged);
        }
        let contiguous = self.table.get(first) == 0;
        let own = self.clusters_of(first, len, contiguous)?;
        let mut sectors = Vec::new();
        for c in &own {
            sectors.extend((0..self.g.cluster / 512).map(|k| self.offset(*c) + k * 512));
        }
        sectors.truncate(need.div_ceil(512) as usize);
        let mut bits = Vec::new();
        room(&mut bits, sectors.len() * 512)?;
        for s in &sectors {
            bits.extend(read_bytes(dev, *s, 512)?);
        }
        bits.truncate(need as usize);
        self.bitmap = Bitmap {
            bits,
            sectors,
            changed: BTreeSet::new(),
            own,
        };
        Ok(())
    }

    fn load_upcase(&mut self, dev: &mut impl Dev, first: u32, len: u64) -> R<()> {
        if len > 1 << 20 {
            return Err(Error::Damaged);
        }
        let contiguous = self.table.get(first) == 0;
        let mut raw = Vec::new();
        for c in self.clusters_of(first, len, contiguous)? {
            let take = (len - raw.len() as u64).min(self.g.cluster);
            raw.extend(read_bytes(dev, self.offset(c), take as usize)?);
        }
        let mut map: Vec<u16> = (0..=u16::MAX).collect();
        let (mut ch, mut i) = (0usize, 0usize);
        while i + 1 < raw.len() && ch < map.len() {
            let v = le16(&raw, i);
            i += 2;
            if v == 0xFFFF && i + 1 < raw.len() {
                ch += usize::from(le16(&raw, i));
                i += 2;
            } else {
                map[ch] = v;
                ch += 1;
            }
        }
        self.upcase = map;
        Ok(())
    }

    pub(crate) fn listing(&self, dev: &mut impl Dev, p: XPlace) -> R<XListing> {
        let (mut raw, mut at) = (Vec::new(), Vec::new());
        let chain = self.clusters_of(p.first, p.bytes, p.contiguous)?;
        for (off, len) in pieces(&chain, self.g.cluster, |c| self.offset(c))? {
            if at.len() >= MAX_SLOTS {
                break;
            }
            let slots = read_bytes(dev, off, len as usize)?;
            raw.try_reserve(slots.len()).map_err(|_| Error::NoMemory)?;
            raw.extend(slots);
            let more = len / 32;
            at.try_reserve(more as usize).map_err(|_| Error::NoMemory)?;
            at.extend((0..more).map(|i| off + i * 32));
        }
        Ok(XListing::parse(raw, at))
    }

    pub(crate) fn place_of(e: &XEnt) -> XPlace {
        XPlace {
            first: e.first,
            bytes: e.size,
            contiguous: e.contiguous,
        }
    }

    /// The folder at `parts`, and its entry (none for the root).
    pub(crate) fn folder(
        &self,
        dev: &mut impl Dev,
        parts: &[&str],
    ) -> R<(XPlace, Option<(XPlace, XEnt)>)> {
        let mut place = self.root();
        let mut ent = None;
        for p in parts {
            let l = self.listing(dev, place)?;
            let e = l.find(p).ok_or(Error::NotFound)?.clone();
            if !e.dir() {
                return Err(Error::WrongKind);
            }
            let next = Self::place_of(&e);
            ent = Some((place, e));
            place = next;
        }
        Ok((place, ent))
    }

    pub(crate) fn entry(
        &self,
        dev: &mut impl Dev,
        path: &str,
    ) -> R<(XPlace, XListing, Option<XEnt>)> {
        let (parts, n) = split(path)?;
        let (place, _) = self.folder(dev, &parts)?;
        let l = self.listing(dev, place)?;
        let e = l.find(n).cloned();
        Ok((place, l, e))
    }

    /// What the folder at `path` holds (`""`: the root).
    pub fn list(&self, dev: &mut impl Dev, path: &str) -> R<Vec<Item>> {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let (place, _) = self.folder(dev, &parts)?;
        let l = self.listing(dev, place)?;
        Ok(l.ents
            .iter()
            .map(|e| Item {
                name: e.name.clone(),
                dir: e.dir(),
                size: if e.dir() { 0 } else { e.size },
                times: of_exfat(&l.raw[e.slot * 32..e.slot * 32 + 32]),
            })
            .collect())
    }

    /// The whole file at `path`.
    pub fn read_file(&self, dev: &mut impl Dev, path: &str) -> R<Vec<u8>> {
        let e = self.entry(dev, path)?.2.ok_or(Error::NotFound)?;
        if e.dir() {
            return Err(Error::WrongKind);
        }
        // (what lies behind the valid part reads as zeroes)
        let chain = self.clusters_of(e.first, e.size, e.contiguous)?;
        let mut out = filled(0u8, e.size as usize)?;
        let valid = e.valid.min(e.size) as usize;
        let whole = (&chain[..], self.g.cluster);
        read_chain(dev, whole, |c| self.offset(c), 0, &mut out[..valid])?;
        Ok(out)
    }

    fn set_flag(&self, dev: &mut impl Dev, dirty: bool) -> R<()> {
        let mut b = read_bytes(dev, 0, 512)?;
        let flags = le16(&b, 106);
        let flags = if dirty { flags | 2 } else { flags & !2 };
        b[106..108].copy_from_slice(&flags.to_le_bytes());
        if !dirty {
            let clusters = u64::from(self.table.clusters);
            b[112] = ((clusters - u64::from(self.free_clusters())) * 100 / clusters) as u8;
        }
        write_bytes(dev, 0, &b)
    }

    pub(crate) fn begin(&mut self, dev: &mut impl Dev) -> R<()> {
        if !self.marked {
            self.set_flag(dev, true)?;
            flush(dev)?;
            self.marked = true;
        }
        Ok(())
    }

    /// Writes table and bitmap; then the volume is clean again.
    pub(crate) fn end(&mut self, dev: &mut impl Dev) -> R<()> {
        self.store(dev)?;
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

    pub(crate) fn store(&mut self, dev: &mut impl Dev) -> R<()> {
        let at = self.g.fat_at;
        self.table.store(dev, &[at])?;
        self.bitmap.store(dev)
    }

    pub(crate) fn change<D: Dev>(
        &mut self,
        dev: &mut D,
        f: impl FnOnce(&mut ExFat, &mut D) -> R<()>,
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

    /// `n` free clusters, taken in the bitmap and linked in the table (in memory).
    pub(crate) fn alloc(&mut self, n: usize) -> R<Vec<u32>> {
        if n == 0 {
            return Ok(Vec::new());
        }
        self.held.tidy();
        let held = &self.held;
        let bm = &self.bitmap;
        let got = self.table.free_from(self.hint, n, |c| bm.used(c) || held.has(c));
        if got.len() < n {
            return Err(Error::NoSpace);
        }
        for c in &got {
            self.bitmap.mark(*c, true);
        }
        self.table.link(&got);
        self.hint = got[n - 1] + 1;
        Ok(got)
    }

    /// Frees the clusters of an entry (bitmap and table).
    pub(crate) fn release(&mut self, first: u32, bytes: u64, contiguous: bool) {
        if let Ok(cs) = self.clusters_of(first, bytes, contiguous) {
            for c in cs {
                self.bitmap.mark(c, false);
                if !contiguous {
                    self.table.set(c, 0);
                }
            }
        }
    }

    fn write_data(&self, dev: &mut impl Dev, chain: &[u32], data: &[u8]) -> R<()> {
        write_chain(dev, (chain, self.g.cluster), |c| self.offset(c), data)
    }

    /// Stores the whole file `data` at `path` (made or replaced). `now`: seconds since 1970.
    pub fn write_file(&mut self, dev: &mut impl Dev, path: &str, data: &[u8], now: u64) -> R<()> {
        let (place, l, old) = self.entry(dev, path)?;
        if old.as_ref().is_some_and(XEnt::dir) {
            return Err(Error::WrongKind);
        }
        let (_, n) = split(path)?;
        let units = name::long(n)?;
        let need = data.len().div_ceil(self.g.cluster as usize);
        self.change(
            dev,
            |x, dev| {
                let chain = x.alloc(need)?;
                x.write_data(dev, &chain, data)?;
                x.store(dev)?;
                let st = Stream {
                    first: chain.first().copied().unwrap_or(0),
                    size: data.len() as u64,
                    valid: data.len() as u64,
                };
                match old {
                    Some(e) => {
                        x.rewrite(dev, &l, &e, &st, Some(now))?;
                        x.release(e.first, e.size, e.contiguous);
                        Ok(())
                    }
                    None => x.add(dev, place, &units, 0x20, &st, When::Now(now)),
                }
            },
            need,
        )
    }

    /// The entry of a file whose `size` bytes start at cluster `first` (0: none): the one at `path`
    /// changed (its old clusters go when `replaced`), or a new one; then `named` runs.
    pub(crate) fn name_file(
        &mut self,
        dev: &mut impl Dev,
        path: &str,
        (first, size, replaced): (u32, u64, bool),
        now: u64,
        named: impl FnOnce(&mut ExFat),
    ) -> R<()> {
        let (place, l, old) = self.entry(dev, path)?;
        if old.as_ref().is_some_and(XEnt::dir) {
            return Err(Error::WrongKind);
        }
        let (_, n) = split(path)?;
        let units = name::long(n)?;
        let st = Stream {
            first,
            size,
            valid: size,
        };
        self.change(
            dev,
            |x, dev| {
                x.store(dev)?;
                match old {
                    Some(e) => {
                        x.rewrite(dev, &l, &e, &st, Some(now))?;
                        if replaced {
                            x.release(e.first, e.size, e.contiguous);
                        }
                    }
                    None => x.add(dev, place, &units, 0x20, &st, When::Now(now))?,
                }
                named(x);
                Ok(())
            },
            0,
        )
    }

    /// Writes the stream of the set of `e` anew; `now` (seconds since 1970): it has other content.
    pub(crate) fn rewrite(
        &self,
        dev: &mut impl Dev,
        l: &XListing,
        e: &XEnt,
        st: &Stream,
        now: Option<u64>,
    ) -> R<()> {
        let mut set = l.raw[e.slot * 32..(e.slot + e.count) * 32].to_vec();
        set_stream(&mut set, st);
        set_exfat(&mut set, None, now.map(|n| n as Ns * 1_000_000_000));
        // the stream first, the file entry with the checksum last
        write_bytes(dev, l.at[e.slot + 1], &set[32..64])?;
        write_bytes(dev, l.at[e.slot], &set[..32])
    }

    /// Adds a new entry set to the folder `place` (it grows by a cluster when full).
    pub(crate) fn add(
        &mut self,
        dev: &mut impl Dev,
        place: XPlace,
        units: &[u16],
        attr: u16,
        st: &Stream,
        when: When,
    ) -> R<()> {
        let set = entry_set(units, attr, st, &self.upcase, when);
        let slots = set.len() / 32;
        let mut l = self.listing(dev, place)?;
        let start = match l.free_run(slots) {
            Some(s) => s,
            None => {
                let grown = self.grow(dev, place)?;
                l = self.listing(dev, grown)?;
                l.free_run(slots).ok_or(Error::NoSpace)?
            }
        };
        let after = start + slots;
        if l.past_end(start) && after < l.at.len() && l.raw[after * 32] != 0 {
            write_bytes(dev, l.at[after], &[0u8; 32])?;
        }
        // names and stream first, the file entry (which makes the set count) last
        for k in (0..slots).rev() {
            write_bytes(dev, l.at[start + k], &set[k * 32..k * 32 + 32])?;
        }
        Ok(())
    }
}
