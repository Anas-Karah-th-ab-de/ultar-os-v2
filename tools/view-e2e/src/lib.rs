//! End-to-end test crate of the remote view (tools area): `tests/view_e2e` runs two devices with
//! the shipped bus rules. The viewed one has a real compositor, mesh, screen service and system
//! dialog, the other one a real compositor, mesh and viewer app. Services and apps may not depend
//! on each other (tools/check-layers.toml), tools may; the library itself is empty.
#![forbid(unsafe_code)]
