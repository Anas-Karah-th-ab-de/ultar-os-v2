// SPDX-License-Identifier: GPL-2.0
//! The picture codec and the decoder configuration of the Vino driver (Mike Lothian, GPL-2.0),
//! taken over unchanged: `video.rs`, `video/haar/*`, `video_arm.rs`. They are written against
//! the Linux kernel's Rust interfaces; [`kernel`] below stands in for the few of them these
//! files use (a vector whose growth can fail, error codes, pixel format codes), so the files
//! themselves stay as they are and can be compared with their source.
#![allow(dead_code, unused_imports, unused_macros, unexpected_cfgs, clippy::all)]

pub(crate) mod kernel {
    pub mod alloc {
        pub mod flags {
            #[derive(Clone, Copy)]
            pub struct Flags;
            pub const GFP_KERNEL: Flags = Flags;
        }
    }
    pub mod error {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Error(pub i32);
        pub mod code {
            use super::Error;
            pub const EINVAL: Error = Error(22);
            pub const ENOMEM: Error = Error(12);
            pub const EOVERFLOW: Error = Error(75);
            pub const EPROTO: Error = Error(71);
        }
        pub type Result<T = ()> = core::result::Result<T, Error>;
    }
    pub mod drm {
        pub mod fourcc {
            pub const XRGB8888: u32 = 0x3432_5258;
            pub const ARGB8888: u32 = 0x3432_5241;
            pub const XRGB2101010: u32 = 0x3033_5258;
        }
    }
    pub mod prelude {
        pub use super::alloc::flags::{Flags, GFP_KERNEL};
        pub use super::error::code::*;
        pub use super::error::{Error, Result};
        pub use super::KVec;
    }

    use alloc::flags::Flags;
    use error::Result;

    /// The kernel's vector: every growth names its allocation flags and can fail.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct KVec<T>(pub ::alloc::vec::Vec<T>);

    impl<T> KVec<T> {
        pub const fn new() -> Self {
            Self(::alloc::vec::Vec::new())
        }
        pub fn with_capacity(n: usize, _: Flags) -> Result<Self> {
            Ok(Self(::alloc::vec::Vec::with_capacity(n)))
        }
        pub fn push(&mut self, v: T, _: Flags) -> Result {
            self.0.push(v);
            Ok(())
        }
        pub fn reserve(&mut self, n: usize, _: Flags) -> Result {
            self.0.reserve(n);
            Ok(())
        }
        pub fn clear(&mut self) {
            self.0.clear();
        }
        pub fn truncate(&mut self, n: usize) {
            self.0.truncate(n);
        }
    }
    impl<T: Clone> KVec<T> {
        pub fn from_elem(v: T, n: usize, _: Flags) -> Result<Self> {
            Ok(Self(::alloc::vec![v; n]))
        }
        pub fn extend_from_slice(&mut self, s: &[T], _: Flags) -> Result {
            self.0.extend_from_slice(s);
            Ok(())
        }
        pub fn resize(&mut self, n: usize, v: T, _: Flags) -> Result {
            self.0.resize(n, v);
            Ok(())
        }
    }
    impl<T> IntoIterator for KVec<T> {
        type Item = T;
        type IntoIter = ::alloc::vec::IntoIter<T>;
        fn into_iter(self) -> Self::IntoIter {
            self.0.into_iter()
        }
    }
    impl<'a, T> IntoIterator for &'a KVec<T> {
        type Item = &'a T;
        type IntoIter = core::slice::Iter<'a, T>;
        fn into_iter(self) -> Self::IntoIter {
            self.0.iter()
        }
    }
    impl<T> core::ops::Deref for KVec<T> {
        type Target = [T];
        fn deref(&self) -> &[T] {
            &self.0
        }
    }
    impl<T> core::ops::DerefMut for KVec<T> {
        fn deref_mut(&mut self) -> &mut [T] {
            &mut self.0
        }
    }
}

use kernel::prelude::*;

// The kernel's log macros: these files report through them; here they say nothing.
macro_rules! pr_err { ($($t:tt)*) => {{}}; }
macro_rules! pr_warn { ($($t:tt)*) => {{}}; }
macro_rules! pr_info { ($($t:tt)*) => {{}}; }
macro_rules! vino_debug { ($($t:tt)*) => {{ let _ = format_args!($($t)*); }}; }

/// The other families' ring arithmetic, which the DL-3x00 path never reaches.
mod cp {
    pub(crate) fn navarro_pipe_slot(_connector: u8, _index: u16) -> u16 {
        0
    }
    pub(crate) fn navarro_pipe_ring(_connector: u8, _index: u16) -> u32 {
        0
    }
}

pub mod video;
pub mod video_arm;

/// The two builders of `video_arm.rs` that are private to this module, for the rest of the crate.
pub(crate) fn mode_header(width: u16, height: u16, layout_word: u16, ten_bit: bool) -> [u8; 26] {
    video_arm::mode_header(width, height, layout_word, ten_bit)
}

pub(crate) fn build_config(tables: video_arm::CodeTables, header: &[u8; 26], tail: &[u8], ten_bit: bool) -> Result<KVec<u8>> {
    video_arm::build_config(tables, header, tail, ten_bit)
}
