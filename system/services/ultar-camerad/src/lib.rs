//! `ultar-camerad` – the one holder of the camera (UI plan §3.3, S23;
//! `docs/archiv/integration/ultar-foreign.md` § Camera).
//!
//! **Everybody comes through here.** The kernel's camera node opens only with the kernel
//! right `camera`, which this service alone holds: the camera app (socket for the system's
//! own apps, `--native-socket`), a video call (`--allow-service`) and apps from other systems
//! all read the pictures from its stream sockets (`ultar-camstream`). So the rights are
//! decided in one place and every use shows as the green mark (`sensor.camera`).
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
//! | Which apps may have pictures | [`who`] |
//! | The person's answers for the system's own apps (system dialog, kept "always") | [`grants`] |
//!
//! **Who gets pictures.** The kernel says who connected (`SO_PEERCRED`). At every new
//! connection the service asks afresh which apps are installed with which user id
//! (`launcher.list`) and which of them the person allowed the camera (`foreign.cameras`);
//! only a connection whose user id is one of those gets pictures. No answer is nobody.
//! While somebody watches, the list is asked again every two seconds and whenever the
//! person changes something (`foreign.changed`): taking the camera back ends a running
//! stream.
//!
//! **The system's own apps are asked about.** An app of the system that declares the camera
//! gets pictures only after the person allowed it in the system dialog (`sysdialog.permission`,
//! asked when the app wakes the service with `camera.prepare`; "always" kept with
//! `--grants`). A video call (`--allow-service`) is not asked: the person started it.
//!
//! **The camera is off unless somebody allowed watches.** The node is opened when the
//! first allowed connection is served and closed with the last (opening starts the
//! camera, closing stops it).
//!
//! **One camera and one size at a time.** A camera gives one picture size at a time, and one
//! camera is open at a time: whoever comes first sets both; a reader that asks for the other
//! size or another camera while somebody else watches is answered "in use". Readers of the same
//! size share the pictures. Nobody is interrupted – only the app that watches alone turns to
//! another camera itself: the open one stops, the other starts, and where it does not, the first
//! goes on. A reader that asks for it is told how many cameras there are, also while it watches.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod engine;
pub mod grants;
pub use ultar_camstream::proto;
pub mod service;
pub mod source;
pub mod who;

pub use service::CameraService;
