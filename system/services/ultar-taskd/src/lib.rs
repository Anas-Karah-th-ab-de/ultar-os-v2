//! `ultar-taskd` – the task service of Ultar OS (area 4, system services).
//!
//! What runs on the machine and how busy it is, for the task manager app
//! (`apps/ultar-tasks`): the kernel's process and load files (`/proc`, read in the
//! machine's own process view – an app in its cell sees only its own processes), joined
//! with the launcher's apps and the service manager's services (`tasks.snapshot`,
//! `tasks.services`). It ends nothing itself and holds no kernel right: an app is ended
//! through the launcher (`launcher.stop`), a service through the service manager
//! (`init.control` under the narrow pseudo method `init.tasks`, which never reaches the
//! protected services or one that runs as root) after an administrator confirmed exactly that
//! action in the system dialog. Contract: `ultar_bus::messages::tasks`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod disks;
pub mod owners;
pub mod procfs;
pub mod service;
pub mod startup;

pub use service::TaskService;
