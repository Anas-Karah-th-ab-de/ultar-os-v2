//! `ultar-camerad` – the camera for apps from other systems
//! (`docs/integration/ultar-foreign.md` § Camera).
//!
//! An app from another system runs in a cell without device nodes, without kernel rights
//! and without a bus. This service is the one holder of the camera node for such apps: it
//! serves the camera's pictures on a stream socket in a directory of its own, which the
//! launcher binds into their cells, and it serves them to exactly the apps the person
//! allowed the camera – never by profile.
//!
//! | Part | Module |
//! |---|---|
//! | The stream protocol (hello, answer, pictures, end) and a reader of it | [`proto`] |
//! | The camera node: one JPEG per read | [`source`] |
//! | The socket, who is on the other end, the camera while somebody watches | [`engine`] |
//! | The bus side: `camera.prepare`, who is allowed (`launcher.list`, `foreign.cameras`) | [`service`] |
//!
//! **Who gets pictures.** The kernel says who connected (`SO_PEERCRED`). At every new
//! connection the service asks afresh which apps are installed with which user id
//! (`launcher.list`) and which of them the person allowed the camera (`foreign.cameras`);
//! only a connection whose user id is one of those gets pictures. No answer is nobody.
//! While somebody watches, the list is asked again every two seconds and whenever the
//! person changes something (`foreign.changed`): taking the camera back ends a running
//! stream.
//!
//! **The camera is off unless somebody allowed watches.** The node is opened when the
//! first allowed connection is served and closed with the last (opening starts the
//! camera, closing stops it).
//!
//! **One opener.** The kernel's node has one opener at a time, and the camera app and a
//! video call open it themselves. Whoever comes first has the camera: while one of them
//! holds it, an app from another system is answered "in use"; while such an app watches,
//! they find it in use. Nobody is interrupted.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod engine;
pub mod proto;
pub mod service;
pub mod source;

pub use service::CameraService;
