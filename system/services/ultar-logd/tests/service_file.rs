//! The service definition shipped in `rootfs/etc/ultar/services/logd.toml`
//! must be a command line the daemon accepts, with bounds that are valid.

use std::path::Path;
use ultar_logd::daemon::{parse, DaemonArgs, DaemonCommand};
use ultar_logd::store::FsyncPolicy;

/// The shipped file and the daemon's reading of its command line.
fn shipped() -> (toml::Table, DaemonArgs) {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/services/logd.toml");
    let table: toml::Table = std::fs::read_to_string(file).unwrap().parse().unwrap();
    let args: Vec<String> = table["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|arg| arg.as_str().unwrap().to_owned())
        .collect();
    let DaemonCommand::Run(args) = parse(args).unwrap() else {
        panic!("the definition must run the daemon");
    };
    (table, *args)
}

#[test]
fn the_shipped_definition_parses_with_valid_bounds() {
    let (_, args) = shipped();
    assert_eq!(args.dir, Path::new("/data/ultar/log"));
    // One socket per writing service (its group) plus the output channels of init and the launcher.
    const WRITERS: [u32; 37] = [
        801, 803, 804, 805, 813, 817, 818, 819, 820, 821, 822, 823, 824, 825, 826, 827, 828, 833,
        834, 835, 837, 841, 842, 843, 844, 845, 846, 847, 853, 854, 859, 860, 864, 877, 878, 879,
        880,
    ];
    assert_eq!(args.listeners.len(), WRITERS.len() + 2);
    let (output, writers): (Vec<_>, Vec<_>) = args.listeners.iter().partition(|l| l.output);
    // Each writer has exactly one socket: no two services share one.
    let mut groups: Vec<u32> = writers.iter().filter_map(|l| l.group).collect();
    groups.sort_unstable();
    assert_eq!(groups, WRITERS);
    for listener in &writers {
        // Fixed names (one socket per writer), open to the writer's group only.
        assert!(listener
            .name
            .as_deref()
            .is_some_and(|name| name.starts_with("system.")));
        assert_eq!(listener.mode, Some(0o660));
        assert!(listener.group.is_some_and(|gid| WRITERS.contains(&gid)));
    }
    // The output channel of ultar-init: root only; the app launcher's
    // (apps' output, stored as app-<id>): its group only.
    assert_eq!(output.len(), 2);
    assert_eq!((output[0].mode, output[0].group), (Some(0o660), Some(805)));
    assert_eq!((output[1].mode, output[1].group), (Some(0o600), None));
    assert!(args.config.store.is_valid());
    assert_eq!(args.config.store.segment_bytes, 1 << 20);
    assert_eq!(args.config.store.total_bytes, 16 << 20);
    assert_eq!(args.config.store.max_age_ms, 30 * 24 * 3600 * 1000);
    assert!(matches!(args.config.store.fsync, FsyncPolicy::Batch(_)));
    assert_eq!(
        args.bus.as_deref(),
        Some(Path::new("/run/ultar/bus/logd.sock"))
    );
    // Started as its own user by ultar-init: root is neither needed nor declared.
    assert!(args.policy.is_some() && !args.allow_all && !args.allow_root);
}

#[test]
fn the_chain_key_is_made_on_the_device_in_a_directory_of_its_own() {
    let (table, args) = shipped();
    // No key file is shipped: the device makes its own at the first start, in a directory
    // of its own that the service manager makes for the service (OFFEN-PLAN 7.8).
    assert_eq!(
        args.chain_key,
        Some(ultar_service::SecretSource::File(
            "/data/ultar/log-key/chain.key".into()
        ))
    );
    assert!(args.chain_key_create);
    let dirs: Vec<&str> = table["dirs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d.as_str())
        .collect();
    assert_eq!(dirs, ["/data/ultar/log", "/data/ultar/log-key"]);
    assert!(!args.dir.starts_with("/data/ultar/log-key"));
}
