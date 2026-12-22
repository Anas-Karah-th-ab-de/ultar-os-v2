//! `ultar-folderwatch` – the folder watch (see the library documentation).
//!
//! ```text
//! ultar-folderwatch --bus PATH --dir DIR --root DIR [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_folderwatch::FolderWatch;
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    ultar_svckit::main("ultar-folderwatch", &["dir", "root"], None, |args, _| {
        let dir = args.required_path("dir").map_err(|_| Msg::BadArguments)?;
        let root = args.required_path("root").map_err(|_| Msg::BadArguments)?;
        Ok(FolderWatch::new(dir, root))
    })
}
