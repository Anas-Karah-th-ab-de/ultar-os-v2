//! `ultar-agentd` – the local helper (see the library documentation).
//!
//! ```text
//! ultar-agentd --bus PATH [--state DIR] [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_agentd::audit::Audit;
use ultar_agentd::AgentService;

fn main() -> ExitCode {
    // No kernel right: everything it does is a bus call. Its one file is the list of
    // what it did, in its own folder, for the person to read.
    ultar_svckit::main("ultar-agentd", &["state"], None, |args, _| {
        let state = args.option("state").map(std::path::PathBuf::from);
        // The audit log goes to the log service on a connection of its own; without a log
        // socket the helper changes nothing (docs/archiv/integration/ultar-agentd.md, P6.8).
        let audit = match &args.log_socket {
            Some(socket) => Audit::to_logd(socket),
            None => Audit::missing(),
        };
        Ok(AgentService::with_audit(state.as_deref(), audit))
    })
}
