//! Reading a file by the clusters it had when it was opened: when it is replaced or removed meanwhile its
//! clusters are free on the disk, but nobody gets them before the last reader is done.

use crate::common::{read_chain, Dev, Error, R};
use crate::{ExFat, Fat};
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;

/// A file opened to be read ([`Fat::read_open`]).
pub struct Reading {
    size: u64,
    /// Bytes that were ever written (exFAT); zeros behind.
    valid: u64,
    chain: Vec<u32>,
    _hold: Arc<()>,
}

impl Reading {
    /// Bytes of the file.
    pub fn size(&self) -> u64 {
        self.size
    }
}

/// The clusters that readers hold: runs `(first, behind the last)` in rising order.
#[derive(Default)]
pub(crate) struct Held(Vec<Reader>);

/// Gone when nobody has its [`Reading`] any more; its runs of clusters.
type Reader = (Weak<()>, Vec<(u32, u32)>);

impl Held {
    /// Holds `chain` while the answer lives.
    pub(crate) fn hold(&mut self, chain: &[u32]) -> Arc<()> {
        let hold = Arc::new(());
        self.more(&hold, chain);
        hold
    }

    /// Holds `chain` too.
    pub(crate) fn more(&mut self, hold: &Arc<()>, chain: &[u32]) {
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for &c in chain {
            match runs.last_mut() {
                Some(r) if r.1 == c => r.1 += 1,
                _ => runs.push((c, c + 1)),
            }
        }
        runs.sort_unstable();
        self.0.push((Arc::downgrade(hold), runs));
    }

    /// Forgets the readers that are done.
    pub(crate) fn tidy(&mut self) {
        self.0.retain(|h| h.0.strong_count() > 0);
    }

    pub(crate) fn has(&self, c: u32) -> bool {
        self.0.iter().any(|(_, runs)| {
            let k = runs.partition_point(|r| r.1 <= c);
            runs.get(k).is_some_and(|r| r.0 <= c)
        })
    }
}

/// The same work on both kinds of volume; `$geo`: their field with the cluster size.
macro_rules! reading {
    ($vol:ty, $geo:ident) => {
        impl $vol {
            /// Opens the file at `path` to be read by [`Self::read_held`].
            pub fn read_open(&mut self, dev: &mut impl Dev, path: &str) -> R<Reading> {
                let (size, valid, chain) = self.lies(dev, path)?;
                let hold = self.held.hold(&chain);
                Ok(Reading {
                    size,
                    valid,
                    chain,
                    _hold: hold,
                })
            }

            /// Reads from byte `at` on of the file as it was when it was opened; the bytes read.
            pub fn read_held(
                &self,
                dev: &mut impl Dev,
                r: &Reading,
                at: u64,
                buf: &mut [u8],
            ) -> R<usize> {
                self.read_from(dev, (r.size, r.valid, &r.chain), at, buf)
            }

            /// Reads the file at `path` from byte `at` on into `buf`; the bytes read (0 at or behind the
            /// end).
            pub fn read_at(
                &self,
                dev: &mut impl Dev,
                path: &str,
                at: u64,
                buf: &mut [u8],
            ) -> R<usize> {
                let (size, valid, chain) = self.lies(dev, path)?;
                self.read_from(dev, (size, valid, &chain), at, buf)
            }

            fn read_from(
                &self,
                dev: &mut impl Dev,
                (size, valid, chain): (u64, u64, &[u32]),
                at: u64,
                buf: &mut [u8],
            ) -> R<usize> {
                let want = size.saturating_sub(at).min(buf.len() as u64) as usize;
                let written = valid.saturating_sub(at).min(want as u64) as usize;
                if written > 0 {
                    let place = |c| self.offset(c);
                    read_chain(
                        dev,
                        (chain, self.$geo.cluster),
                        place,
                        at,
                        &mut buf[..written],
                    )?;
                }
                // allocated, not written yet: zeros
                buf[written..want].fill(0);
                Ok(want)
            }
        }
    };
}

reading!(Fat, geo);
reading!(ExFat, g);

impl Fat {
    /// Size, bytes written, clusters of the file at `path`.
    fn lies(&self, dev: &mut impl Dev, path: &str) -> R<(u64, u64, Vec<u32>)> {
        let e = self.entry(dev, path)?.2.ok_or(Error::NotFound)?;
        if e.dir() {
            return Err(Error::WrongKind);
        }
        let size = u64::from(e.size);
        let chain = if size == 0 {
            Vec::new()
        } else {
            self.table.chain(e.first)?
        };
        Ok((size, size, chain))
    }
}

impl ExFat {
    /// Size, bytes written, clusters of the file at `path`.
    fn lies(&self, dev: &mut impl Dev, path: &str) -> R<(u64, u64, Vec<u32>)> {
        let e = self.entry(dev, path)?.2.ok_or(Error::NotFound)?;
        if e.dir() {
            return Err(Error::WrongKind);
        }
        let chain = self.clusters_of(e.first, e.size, e.contiguous)?;
        Ok((e.size, e.valid.min(e.size), chain))
    }
}
