//! `ultar-volumed` – the removable-drive service (see the library documentation).
//!
//! ```text
//! ultar-volumed --bus PATH --media DIR [--root DIR] [--run-dir DIR]
//!               [--log-socket PATH] [--token-file PATH]
//! ```
//!
//! `--run-dir`: a folder that ends with the system, for what the next run must know.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_service::harden::{Right, RightSet};
use ultar_svckit::msg::Msg;
use ultar_volumed::VolumeService;

fn main() -> ExitCode {
    // The one kernel right: mounting and unmounting the drives.
    let rights = Some(RightSet::of(&[Right::Mount]));
    let options = ["media", "root", "run-dir"];
    ultar_svckit::main("ultar-volumed", &options, rights, |args, _| {
        let media = args.required_path("media").map_err(|_| Msg::BadArguments)?;
        let path = |name| args.path(name).map_err(|_| Msg::BadArguments);
        let root = path("root")?.unwrap_or_else(|| "/".into());
        let service = VolumeService::new(root, media);
        Ok(match path("run-dir")? {
            Some(dir) => service.with_run_dir(&dir),
            None => service,
        })
    })
}
