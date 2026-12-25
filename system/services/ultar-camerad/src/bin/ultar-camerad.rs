//! `ultar-camerad` – the camera service for apps from other systems (see the library
//! documentation).
//!
//! ```text
//! ultar-camerad --bus PATH --socket PATH --device NODE [--device-full NODE]
//!               [--native-socket PATH] [--allow-service UID:NAME[,UID:NAME]]
//!               [--grants PATH] [--log-socket PATH] [--token-file PATH]
//! ```
//! * `--socket` is the stream socket; its directory (made by the service manager) is what
//!   the launcher binds into the cells of apps from other systems.
//! * `--native-socket` is the socket for the system's own apps (the camera app); its
//!   directory is bound into the cells of the apps that declare the camera.
//! * `--allow-service` names system services allowed for good by user id, with the name the
//!   green mark shows (a video call: `829:phone`).
//! * `--grants` is the file where the system apps the person allowed "always" are kept
//!   (without it the answers last while the service runs).
//! * `--device` is the kernel's camera node with the small picture, `--device-full` the
//!   node with the full picture; further cameras have their nodes beside them (`kamera2`,
//!   `kamera2-voll`, …). With `--device` the service keeps the kernel right `camera` and
//!   nothing else.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use std::sync::Arc;
use ultar_camerad::engine::{Engine, Shared};
use ultar_camerad::source::{count, nodes};
use ultar_camerad::CameraService;
use ultar_service::harden::{Right, RightSet};
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    ultar_svckit::main(
        "ultar-camerad",
        &[
            "socket",
            "device",
            "device-full",
            "native-socket",
            "allow-service",
            "grants",
        ],
        Some(RightSet::of(&[Right::Camera])),
        |args, _| {
            let bad = |_| Msg::BadArguments;
            let socket = args.required_path("socket").map_err(bad)?;
            let small = args.required_path("device").map_err(bad)?;
            let full = args.path("device-full").map_err(bad)?;
            let services = args
                .option("allow-service")
                .map(ultar_camerad::service::services)
                .unwrap_or(Some(Vec::new()))
                .ok_or(Msg::BadArguments)?;
            let grants = ultar_camerad::grants::Grants::load(args.path("grants").map_err(bad)?);
            let shared = Arc::new(Shared::with_services(services));
            let node = small.clone();
            let cameras = count(small.clone());
            let mut engine = Engine::new(&socket, nodes(small, full), shared.clone())
                .map_err(|_| Msg::State)?
                .counting(cameras);
            if let Some(native) = args.path("native-socket").map_err(bad)? {
                engine.listen(&native).map_err(|_| Msg::State)?;
            }
            // the Ultar kernel has the node only while a camera is connected
            Ok(
                CameraService::new(engine, shared, Box::new(move || node.exists()))
                    .with_grants(grants),
            )
        },
    )
}
