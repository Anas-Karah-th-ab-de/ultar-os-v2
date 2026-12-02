//! `ultar-camerad` – the camera service for apps from other systems (see the library
//! documentation).
//!
//! ```text
//! ultar-camerad --bus PATH --socket PATH --device NODE [--device-full NODE]
//!               [--log-socket PATH] [--token-file PATH]
//! ```
//! * `--socket` is the stream socket; its directory (made by the service manager) is what
//!   the launcher binds into the cells of apps from other systems.
//! * `--device` is the kernel's camera node with the small picture, `--device-full` the
//!   node with the full picture. With `--device` the service keeps the kernel right
//!   `camera` and nothing else.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use std::sync::Arc;
use ultar_camerad::engine::{Engine, Shared};
use ultar_camerad::source::nodes;
use ultar_camerad::CameraService;
use ultar_service::harden::{Right, RightSet};
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    ultar_svckit::main(
        "ultar-camerad",
        &["socket", "device", "device-full"],
        Some(RightSet::of(&[Right::Camera])),
        |args, _| {
            let bad = |_| Msg::BadArguments;
            let socket = args.required_path("socket").map_err(bad)?;
            let small = args.required_path("device").map_err(bad)?;
            let full = args.path("device-full").map_err(bad)?;
            let shared = Arc::new(Shared::default());
            let node = small.clone();
            let engine =
                Engine::new(&socket, nodes(small, full), shared.clone()).map_err(|_| Msg::State)?;
            // the Ultar kernel has the node only while a camera is connected
            Ok(CameraService::new(
                engine,
                shared,
                Box::new(move || node.exists()),
            ))
        },
    )
}
