//! Paths: the chain of hop entries a tunnel's packets follow from one adapter to another.
//!
//! On every router of the way the entry sits in the path space of the adapter the packets come
//! in through, at index `in_hop`, and names the adapter they leave through and the hop id on the
//! next link. Entries are written from the destination back to the source (no packet can reach
//! an entry that is not written yet) and cleared from the source on.

use crate::chan::Cfg;
use crate::ctl::Space;
use crate::error::{Error, Result};
use crate::hopid::Hops;
use crate::regs::HopEntry;
use crate::route::Route;
use alloc::vec::Vec;

/// Scheduling of a path (the same on every hop).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// Priority (0..=7, higher first).
    pub priority: u8,
    /// Weight.
    pub weight: u8,
    /// Buffers per hop (lowered to what each ingress adapter has).
    pub credits: u8,
}

/// One hop of a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hop {
    /// Router.
    pub route: Route,
    /// Adapter the packets come in through.
    pub in_port: u8,
    /// Hop id they come with.
    pub in_hop: u16,
    /// Adapter they leave through.
    pub out_port: u8,
    /// Hop id on the next link (or the destination adapter's id).
    pub next_hop: u16,
    /// Buffers granted (at most what the ingress adapter has).
    pub credits: u8,
}

/// A path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    /// Name for reports ("usb3 down", "dp video" ...).
    pub name: &'static str,
    /// Hops from source to destination.
    pub hops: Vec<Hop>,
    /// Scheduling.
    pub params: Params,
    /// All entries are written.
    pub active: bool,
}

/// One step between routers: leave `from` through `out`, enter `to` through `inp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    /// Router left.
    pub from: Route,
    /// Adapter left through.
    pub out: u8,
    /// Highest output hop id of `out`.
    pub out_max: u16,
    /// Router entered.
    pub to: Route,
    /// Adapter entered through.
    pub inp: u8,
    /// Highest input hop id of `inp`.
    pub in_max: u16,
}

impl Path {
    /// Plans a path from `(src, src_port, src_hop)` over `links` to `(dst_port, dst_hop)` and
    /// takes the hop ids on the links.
    pub fn plan(
        name: &'static str,
        src: (Route, u8, u16),
        links: &[Link],
        dst: (u8, u16),
        params: Params,
        ids: &mut Hops,
    ) -> Result<Path> {
        let mut hops = Vec::with_capacity(links.len() + 1);
        let (mut route, mut in_port, mut in_hop) = src;
        for l in links {
            if l.from != route {
                return Err(Error::NoAdapter);
            }
            let id = match ids.take_link((l.from, l.out, l.out_max), (l.to, l.inp, l.in_max)) {
                Some(id) => id,
                None => {
                    // the links planned so far are exactly the consecutive pairs of `hops` plus
                    // the step from the last pushed hop into `l.from`
                    let mut done = hops.clone();
                    done.push(Hop {
                        route,
                        in_port,
                        in_hop,
                        out_port: 0,
                        next_hop: 0,
                        credits: 0,
                    });
                    Path::release(&done, ids);
                    return Err(Error::NoHopId);
                }
            };
            hops.push(Hop {
                route,
                in_port,
                in_hop,
                out_port: l.out,
                next_hop: id,
                credits: params.credits,
            });
            (route, in_port, in_hop) = (l.to, l.inp, id);
        }
        hops.push(Hop {
            route,
            in_port,
            in_hop,
            out_port: dst.0,
            next_hop: dst.1,
            credits: params.credits,
        });
        Ok(Path {
            name,
            hops,
            params,
            active: false,
        })
    }

    /// Frees the link between every two consecutive hops.
    fn release(hops: &[Hop], ids: &mut Hops) {
        for w in hops.windows(2) {
            ids.free_link(
                (w[0].route, w[0].out_port),
                (w[1].route, w[1].in_port),
                w[0].next_hop,
            );
        }
    }

    fn entry(&self, h: &Hop, first: bool, last: bool) -> HopEntry {
        HopEntry {
            next_hop: h.next_hop,
            out_port: h.out_port,
            credits: h.credits,
            enable: true,
            weight: self.params.weight,
            priority: self.params.priority,
            ingress_fc: true,
            egress_fc: first || !last,
        }
    }

    /// Writes all entries, destination first.
    pub fn activate(&mut self, c: &mut impl Cfg) -> Result<()> {
        let n = self.hops.len();
        for (i, h) in self.hops.iter().enumerate().rev() {
            let e = self.entry(h, i == 0, i + 1 == n).encode();
            c.write(h.route, Space::Path, h.in_port, h.in_hop * 2, &e)?;
        }
        self.active = true;
        Ok(())
    }

    /// Clears all entries, source first. Unreachable routers (unplugged) are skipped.
    pub fn deactivate(&mut self, c: &mut impl Cfg, gone: &dyn Fn(Route) -> bool) {
        for h in &self.hops {
            if !gone(h.route) {
                let _ = c.write(h.route, Space::Path, h.in_port, h.in_hop * 2, &[0, 0]);
            }
        }
        self.active = false;
    }

    /// Gives the link hop ids back.
    pub fn free(&self, ids: &mut Hops) {
        Path::release(&self.hops, ids);
    }
}
