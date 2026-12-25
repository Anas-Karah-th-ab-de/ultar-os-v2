//! End-to-end test crate of the services that sleep (tools area, OFFEN-PLAN 3.6): every test
//! starts the real service manager (`ultar-init`) on one shipped service file – what wakes the
//! service, how long it may be quiet and how it is started again stay as shipped –, with the
//! shipped bus rules and the real program. It looks at what the journal of the service manager
//! says: the service ends "at rest", its triggers start it again, and it stays while somebody
//! needs it. Services may not depend on each other (tools/check-layers.toml), tools may; the
//! library itself is empty.
//!
//! With `WAKE_E2E_MEMORY=<file>` every test adds a line: the service, and the memory it holds
//! while it runs (at rest there is no process).
#![forbid(unsafe_code)]
