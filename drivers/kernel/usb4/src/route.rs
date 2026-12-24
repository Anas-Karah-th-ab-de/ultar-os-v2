//! Route strings: the path from the host router to a router, one adapter number per level.
//!
//! Level `n` (1 = the routers right below the host) is byte `n - 1` of the route. The host router
//! has route 0. A route has at most [`MAX_DEPTH`] levels.

use core::fmt;

/// Deepest level a route can name.
pub const MAX_DEPTH: u8 = 6;

/// A route string (topology id).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Route(pub u64);

impl Route {
    /// The host router.
    pub const HOST: Route = Route(0);

    /// Number of levels below the host.
    pub fn depth(self) -> u8 {
        let mut d = 0;
        while d < 8 && (self.0 >> (8 * d)) & 0xff != 0 {
            d += 1;
        }
        d
    }

    /// The route of the router behind adapter `port` of this router, `None` past [`MAX_DEPTH`]
    /// or for adapter 0 (the control adapter has nothing behind it).
    pub fn child(self, port: u8) -> Option<Route> {
        let d = self.depth();
        (d < MAX_DEPTH && port != 0 && port < 64).then(|| Route(self.0 | (port as u64) << (8 * d)))
    }

    /// The parent router's route and the adapter on it this router hangs on.
    pub fn parent(self) -> Option<(Route, u8)> {
        let d = self.depth();
        if d == 0 {
            return None;
        }
        let shift = 8 * (d - 1);
        let port = ((self.0 >> shift) & 0xff) as u8;
        Some((Route(self.0 & !(0xff << shift)), port))
    }

    /// The adapter of the host this router hangs from.
    pub fn first(self) -> Option<u8> {
        Some((self.0 & 0xff) as u8).filter(|p| *p != 0)
    }

    /// Whether this router is `top` or hangs somewhere behind it.
    pub fn is_below(self, top: Route) -> bool {
        let mut at = self;
        while at != top {
            match at.parent() {
                Some((p, _)) => at = p,
                None => return false,
            }
        }
        true
    }

    /// Low dword as the packet header carries it.
    pub fn lo(self) -> u32 {
        self.0 as u32
    }

    /// High part as the packet header carries it (bits 21:0).
    pub fn hi(self) -> u32 {
        ((self.0 >> 32) as u32) & 0x003f_ffff
    }

    /// Route from the two header dwords.
    pub fn from_parts(hi: u32, lo: u32) -> Route {
        Route(((hi & 0x003f_ffff) as u64) << 32 | lo as u64)
    }
}

impl fmt::Display for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:x}", self.0)
    }
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn child_and_parent() {
        let a = Route::HOST.child(1).unwrap();
        assert_eq!(a, Route(1));
        let b = a.child(3).unwrap();
        assert_eq!(b, Route(0x301));
        assert_eq!(b.depth(), 2);
        assert_eq!(b.parent(), Some((Route(1), 3)));
        assert_eq!(a.parent(), Some((Route::HOST, 1)));
        assert_eq!((b.first(), Route::HOST.first()), (Some(1), None));
        assert_eq!(Route::HOST.parent(), None);
        assert_eq!(Route::HOST.child(0), None);
        let mut r = Route::HOST;
        for _ in 0..MAX_DEPTH {
            r = r.child(1).unwrap();
        }
        assert_eq!(r.child(1), None);
        assert_eq!(Route::from_parts(r.hi(), r.lo()), r);
    }
}
