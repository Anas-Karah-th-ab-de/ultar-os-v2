//! `ultar-taskd` – the task service (see the library documentation).
//!
//! ```text
//! ultar-taskd --bus PATH [--proc DIR] [--services DIR] [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use ultar_svckit::msg::Msg;
use ultar_taskd::TaskService;

fn main() -> ExitCode {
    ultar_svckit::main("ultar-taskd", &["proc", "services"], None, |args, _| {
        let path = |name: &str, default: &str| match args.path(name) {
            Ok(p) => Ok(p.unwrap_or_else(|| PathBuf::from(default))),
            Err(_) => Err(Msg::BadArguments),
        };
        Ok(TaskService::new(
            path("proc", "/proc")?,
            path("services", "/etc/ultar/services")?,
        ))
    })
}
