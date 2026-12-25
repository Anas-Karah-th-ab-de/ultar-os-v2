//! The archive readers of Files on their own, for the fuzzer (`tools/fuzz`, target `archives`).
//!
//! `apps/ultar-files/src/fs` is compiled here unchanged. The app itself would bring its window and
//! the whole toolkit along: a long build, and every change of a button would run the fuzzer. If
//! `fs` starts to use more of the app, this crate stops building – and the CI job `fuzz` with it.
//! Its own tests run with the app.

/// The app's file access: areas, checked names, archives.
#[cfg(not(test))]
#[path = "../../../../apps/ultar-files/src/fs/mod.rs"]
#[allow(dead_code)]
#[rustfmt::skip]
pub mod fs;

/// What Files and its unpacker for RAR say to each other (`fs/rar.rs` uses it).
#[cfg(not(test))]
#[path = "../../../../apps/ultar-files/src/unrar_wire.rs"]
#[allow(dead_code)]
#[rustfmt::skip]
pub mod unrar_wire;
