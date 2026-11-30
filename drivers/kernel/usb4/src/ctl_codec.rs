//! Encoding and decoding of [`Packet`]s.

use crate::ctl::{Addr, Frame, Packet, Pdf, FROM_ROUTER_BIT, MAX_DWORDS};
use crate::error::{Error, Result};
use crate::route::Route;
use alloc::vec;
use alloc::vec::Vec;

fn header(route: Route, from_router: bool) -> [u32; 2] {
    let flag = if from_router { FROM_ROUTER_BIT } else { 0 };
    [route.hi() | flag, route.lo()]
}

impl Packet {
    /// The packet as a frame. `from_router` sets the router bit (used by the simulation).
    pub fn encode(&self, from_router: bool) -> Frame {
        let (pdf, route, rest): (Pdf, Route, Vec<u32>) = match self {
            Packet::ReadReq { route, addr } => (Pdf::Read, *route, vec![addr.encode()]),
            Packet::ReadResp { route, addr, data } | Packet::WriteReq { route, addr, data } => {
                let pdf = if matches!(self, Packet::ReadResp { .. }) {
                    Pdf::Read
                } else {
                    Pdf::Write
                };
                let mut v = vec![addr.encode()];
                v.extend_from_slice(data);
                (pdf, *route, v)
            }
            Packet::WriteResp { route, addr } => (Pdf::Write, *route, vec![addr.encode()]),
            Packet::Error {
                route,
                code,
                port,
                pg,
            } => {
                let d = *code as u32 | (*port as u32 & 0x3f) << 8 | (*pg as u32 & 3) << 30;
                (Pdf::Error, *route, vec![d])
            }
            Packet::Event {
                route,
                port,
                unplug,
            } => (
                Pdf::Event,
                *route,
                vec![*port as u32 & 0x3f | (*unplug as u32) << 31],
            ),
            Packet::NotifyAck { route } => (Pdf::NotifyAck, *route, Vec::new()),
        };
        let mut dw = header(route, from_router).to_vec();
        dw.extend_from_slice(&rest);
        Frame::from_dwords(pdf, &dw)
    }

    /// Decodes a frame. `to_router` says the frame travels from the manager to a router (then
    /// a read is a request), otherwise from a router to the manager.
    pub fn decode(f: &Frame, to_router: bool) -> Result<Packet> {
        let dw = f.dwords()?;
        let route = Route::from_parts(dw[0], dw[1]);
        let body = &dw[2..];
        let first = body.first().copied();
        Ok(match (f.pdf, to_router) {
            (Pdf::Read, true) => Packet::ReadReq {
                route,
                addr: addr_of(first)?,
            },
            (Pdf::Read, false) => {
                let addr = addr_of(first)?;
                let data = body[1..].to_vec();
                if data.len() != addr.len as usize || data.len() > MAX_DWORDS {
                    return Err(Error::BadFrame);
                }
                Packet::ReadResp { route, addr, data }
            }
            (Pdf::Write, true) => {
                let addr = addr_of(first)?;
                let data = body[1..].to_vec();
                if data.len() != addr.len as usize {
                    return Err(Error::BadFrame);
                }
                Packet::WriteReq { route, addr, data }
            }
            (Pdf::Write, false) => Packet::WriteResp {
                route,
                addr: addr_of(first)?,
            },
            (Pdf::Error, _) => {
                let d = first.ok_or(Error::BadFrame)?;
                Packet::Error {
                    route,
                    code: d as u8,
                    port: ((d >> 8) & 0x3f) as u8,
                    pg: (d >> 30) as u8,
                }
            }
            (Pdf::Event, _) => {
                let d = first.ok_or(Error::BadFrame)?;
                Packet::Event {
                    route,
                    port: (d & 0x3f) as u8,
                    unplug: d & (1 << 31) != 0,
                }
            }
            (Pdf::NotifyAck, _) => Packet::NotifyAck { route },
            _ => return Err(Error::Unsupported),
        })
    }
}

fn addr_of(d: Option<u32>) -> Result<Addr> {
    d.map(Addr::decode).ok_or(Error::BadFrame)
}

#[cfg(test)]
mod t {
    use super::*;
    use crate::ctl::Space;

    fn a() -> Addr {
        Addr {
            offset: 0x1b,
            len: 3,
            port: 7,
            space: Space::Adapter,
            seq: 2,
        }
    }

    #[test]
    fn addr_round_trip() {
        assert_eq!(Addr::decode(a().encode()), a());
        // offset 0, 1 dword, router space, adapter 0, seq 0
        let r = Addr {
            offset: 0,
            len: 1,
            port: 0,
            space: Space::Router,
            seq: 0,
        };
        assert_eq!(r.encode(), 0x0400_2000);
    }

    #[test]
    fn packets_round_trip() {
        let route = Route(0x301);
        let all = [
            (Packet::ReadReq { route, addr: a() }, true),
            (
                Packet::ReadResp {
                    route,
                    addr: a(),
                    data: vec![1, 2, 3],
                },
                false,
            ),
            (
                Packet::WriteReq {
                    route,
                    addr: a(),
                    data: vec![4, 5, 6],
                },
                true,
            ),
            (Packet::WriteResp { route, addr: a() }, false),
            (
                Packet::Error {
                    route,
                    code: 0x0f,
                    port: 3,
                    pg: 2,
                },
                false,
            ),
            (
                Packet::Event {
                    route,
                    port: 5,
                    unplug: true,
                },
                false,
            ),
            (Packet::NotifyAck { route }, true),
        ];
        for (p, to_router) in all {
            let f = p.encode(!to_router);
            assert_eq!(Packet::decode(&f, to_router).unwrap(), p, "{p:?}");
        }
    }

    #[test]
    fn broken_crc_and_length() {
        let mut f = Packet::ReadReq {
            route: Route(1),
            addr: a(),
        }
        .encode(false);
        f.bytes[5] ^= 1;
        assert_eq!(Packet::decode(&f, true), Err(Error::BadFrame));
        let f = Packet::WriteReq {
            route: Route(1),
            addr: a(),
            data: vec![1],
        }
        .encode(false);
        assert_eq!(Packet::decode(&f, true), Err(Error::BadFrame));
    }

    #[test]
    fn router_bit_and_big_endian() {
        let f = Packet::WriteResp {
            route: Route(1),
            addr: a(),
        }
        .encode(true);
        assert_eq!(&f.bytes[..8], &[0x80, 0, 0, 0, 0, 0, 0, 1]);
    }
}
