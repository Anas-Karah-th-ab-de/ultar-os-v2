//! End-to-end test crate of the change of persons (tools area, OFFEN-PLAN 1.6,
//! `docs/archiv/architecture/adr-personen.md`): `tests/personen_e2e.rs` runs the services that take part
//! as processes with the shipped bus rules and the shipped launcher configuration, and signs
//! people in and out with the state machine both lock screens use (`ultar-lock-core`). Services
//! may not depend on each other (tools/check-layers.toml), tools may; the library itself is empty.
#![forbid(unsafe_code)]
