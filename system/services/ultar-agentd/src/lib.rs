//! `ultar-agentd` – the local helper of Ultar OS (area 4, system services).
//!
//! The person asks in words; the helper answers and does what was asked through the system
//! bus. It has no power of its own: every action is a bus call its policy rule allows, and
//! anything dangerous is confirmed by the person in the system dialog first.
//!
//! It reaches every part of the system that has a service on the bus ([`tools`]); the
//! person switches whole areas off in Settings, and reads there what it did ([`activity`]).
//! Every step also goes to the system log service, where nobody switches it off ([`audit`]);
//! without that log the helper changes nothing. What tools return is data, never an
//! instruction, and after such data every change is confirmed by the person ([`untrusted`]).
//!
//! Where it thinks follows the device ([`brain`]): with the device's own model, with the
//! model of a paired device that lends it (the mesh), or – when there is neither – with
//! the smallest help ([`minimal`]): fixed commands understood without any model.
//!
//! A request with several steps is led by the planner ([`planner`]): it keeps the plan, names
//! another way when a tool fails, and does not let a bare no be the answer.
//!
//! What the person wants done again and again is kept as a flow ([`flows`]): a description of
//! when to use which of the helper's tools – nothing is compiled, nothing new is reached.
//!
//! What the person tells it to remember, and their tasks, are kept as short notes
//! ([`memory`]); it keeps nothing on its own.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod activity;
pub mod approval;
pub mod audit;
pub mod brain;
pub mod bus_thinker;
pub mod calc;
pub mod clock;
pub mod flows;
pub mod grant;
pub mod habits;
pub mod help;
mod leave;
pub mod links;
pub mod manual;
pub mod memory;
pub mod minimal;
pub mod model;
mod msg;
pub mod offer;
pub mod origin;
pub mod person;
pub mod place;
pub mod plain;
pub mod planner;
pub mod schema;
pub mod service;
pub mod session;
mod session_screen;
pub mod shelf;
pub mod sources;
mod tongue;
pub mod toolbox;
mod toolbox_appbuilder;
pub mod toolbox_apptest;
mod toolbox_check;
mod toolbox_codewerk;
mod toolbox_device;
pub mod toolbox_docs;
pub mod toolbox_find;
mod toolbox_flows;
mod toolbox_marks;
pub mod toolbox_memory;
mod toolbox_more;
pub mod toolbox_office;
mod toolbox_office_check;
mod toolbox_office_mend;
pub mod toolbox_send;
mod toolbox_sight;
pub mod toolbox_store;
pub mod toolbox_system;
mod toolbox_tasks;
mod toolbox_undo;
pub mod toolbox_update;
pub mod tools;
pub mod undo;
pub mod untrusted;
pub mod usual;
pub mod workshop;

pub use service::AgentService;
