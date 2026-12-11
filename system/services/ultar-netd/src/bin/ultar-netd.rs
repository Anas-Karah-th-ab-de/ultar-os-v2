//! `ultar-netd` – the network service (see the library documentation).
//!
//! ```text
//! ultar-netd --bus PATH --state DIR [--run DIR] [--root DIR] [--probe HOST:PORT] [--log-socket PATH] [--token-file PATH]
//! ```
//!
//! `--probe HOST:PORT`: where the internet check connects (default `ultar.code-craft.tech:443`).
//! `--run DIR`: where `resolv.conf` is written (left alone without it).
//! The VPN (`vpn` on the bus, `ultar_vpnd`) runs in the same process on its own
//! bus connection, its tunnels below `--state DIR/vpn`.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_netd::NetService;
use ultar_service::harden::{Right, RightSet};
use ultar_svckit::msg::Msg;
use ultar_vpnd::VpnService;

fn main() -> ExitCode {
    // Joining networks configures addresses and routes: the network right. The clock from the
    // network (`time.rs`, datetime.automatic) needs set_time; the service file keeps both, and
    // dropping set_time here left the clock unset (services test, HW-3 C8, 11.12.2026).
    let rights = Some(RightSet::of(&[Right::NetAdmin, Right::SetTime]));
    ultar_svckit::main_pair(
        "ultar-netd",
        &["state", "root", "run", "probe"],
        rights,
        |args, _| {
            let state = args.required_path("state").map_err(|_| Msg::BadArguments)?;
            let root = args
                .path("root")
                .map_err(|_| Msg::BadArguments)?
                .unwrap_or_else(|| "/".into());
            let run = args.path("run").map_err(|_| Msg::BadArguments)?;
            let probe = match args.option("probe") {
                Some(p) => Some(ultar_netd::internet::Target::parse(p).ok_or(Msg::BadArguments)?),
                None => None,
            };
            let vpn = VpnService::new(root.clone(), state.join("vpn"));
            Ok((
                NetService::new(root, state)
                    .with_run_dir(run)
                    .with_probe(probe),
                vpn,
            ))
        },
    )
}
