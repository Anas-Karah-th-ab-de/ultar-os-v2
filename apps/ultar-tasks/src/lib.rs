//! The Ultar task manager: what runs on the device and how busy it is – processes with the
//! app or service they belong to, processor, memory, graphics, network and storage, the
//! system services and what starts with the system.
//!
//! Everything it shows comes from the task service (`tasks.*`, `ultar-taskd`), which reads the
//! kernel's process view – the window itself runs in its cell and sees only its own process.
//! It ends nothing itself: an app is ended through the launcher, a system service only after
//! an administrator confirmed it in the system dialog; the services the system cannot run
//! without are refused by the service manager whoever asks. Built like Argus (a Windows task
//! manager, AGPL-3.0) is laid out – tabs for processes, performance, services and startup –
//! with no code of it (`docs/archiv/integration/ultar-tasks.md`).

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod app;
pub mod history;
pub mod i18n;
pub mod model;
pub mod performance;
pub mod port;
pub mod view;
