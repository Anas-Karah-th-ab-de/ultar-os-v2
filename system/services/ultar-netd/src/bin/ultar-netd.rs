//! `ultar-netd` – the network service (see the library documentation).
//!
//! ```text
//! ultar-netd --bus PATH --state DIR [--run DIR] [--root DIR] [--probe HOST:PORT]
//!            [--app-ids FILE --app-ids-owner UID --app-uids FIRST-LAST]
//!            [--log-socket PATH] [--token-file PATH]
//! ```
//!
//! `--probe HOST:PORT`: where the internet check connects (default `ultar.code-craft.tech:443`).
//! `--run DIR`: where `resolv.conf` is written (left alone without it).
//! `--app-ids FILE`: which app is which user (the launcher's list, `net.set_app_rule`); it counts
//! only if root or `--app-ids-owner` owns it and nobody else may write it, and only the user ids of
//! `--app-uids`. Without it no rule per app reaches the kernel (`net.app_rules`: `enforced = false`).
//! The VPN (`vpn` on the bus, `ultar_vpnd`) runs in the same process on its own
//! bus connection, its tunnels below `--state DIR/vpn`.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_netd::{AppIds, NetService};
use ultar_service::harden::{Right, RightSet};
use ultar_svckit::msg::Msg;
use ultar_svckit::CommonArgs;
use ultar_vpnd::VpnService;

/// The options this service knows besides the common ones.
const OPTIONS: &[&str] = &[
    "state",
    "root",
    "run",
    "probe",
    "app-ids",
    "app-ids-owner",
    "app-uids",
];

/// `20000-49999`.
fn range(text: &str) -> Option<(u32, u32)> {
    let (first, last) = text.split_once('-')?;
    let range = (first.parse().ok()?, last.parse().ok()?);
    (range.0 > 0 && range.0 <= range.1).then_some(range)
}

/// `--app-ids` with its two companions: all three or none.
fn app_ids(args: &CommonArgs) -> Result<AppIds, Msg> {
    let file = args.path("app-ids").map_err(|_| Msg::BadArguments)?;
    let owner = args.option("app-ids-owner").map(|o| o.parse::<u32>());
    let uids = args.option("app-uids").map(range);
    match (file, owner, uids) {
        (None, None, None) => Ok(AppIds::default()),
        (Some(file), Some(Ok(owner)), Some(Some(uids))) => Ok(AppIds {
            file: Some(file),
            owner,
            uids,
        }),
        _ => Err(Msg::BadArguments),
    }
}

fn main() -> ExitCode {
    // Joining networks configures addresses and routes: the network right. The clock from the
    // network (`time.rs`, datetime.automatic) needs set_time; the service file keeps both, and
    // dropping set_time here left the clock unset (services test, HW-3 C8, 11.12.2026).
    let rights = Some(RightSet::of(&[Right::NetAdmin, Right::SetTime]));
    ultar_svckit::main_pair(
        "ultar-netd",
        OPTIONS,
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
            let apps = app_ids(args)?;
            let vpn = VpnService::new(root.clone(), state.join("vpn"));
            let net = NetService::new(root, state);
            let net = net.with_run_dir(run).with_probe(probe).with_app_ids(apps);
            Ok((net, vpn))
        },
    )
}
