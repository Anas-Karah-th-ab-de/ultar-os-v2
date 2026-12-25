//! The kernel rights ultar-init starts with as PID 1 (SECURITY-AUDIT K-11, plan 6.3): not every
//! right, but the set fixed here – each right because a shipped service keeps it (init hands it on
//! and rights only shrink) or because init needs it itself. The kernel starts init with exactly this
//! set (`Rights::INIT` in `kernel/ultar-kern/src/isolation/rights.rs`, `proc::spawn_init`); a service
//! file that asks for more gets no more. A new right in a service file fails the first test until it
//! stands here with its reason, and a right nobody needs any more fails the second one.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use ultar_init::spec::{ServiceSpec, ALL_RIGHTS, RIGHT_NAMES};

/// Init's set: every right with who needs it.
const INIT_RIGHTS: [(&str, &str); 19] = [
    ("mount", "init mounts the start's file systems (boot.rs); launcher, foreign and volumed keep it"),
    ("net_admin", "netd (addresses, firewall state) and btd keep it"),
    ("kill_any", "the launcher keeps it to end apps that run as other users"),
    ("set_time", "netd keeps it to set the clock from the network"),
    ("raw_device", "compositor, installer, updated and firstboot keep it"),
    ("reboot", "init powers off and restarts the machine (ultar-ctl poweroff|reboot, rescue)"),
    ("manage_groups", "init moves every service into its memory group (launch.rs); the launcher keeps it"),
    ("set_id", "init switches every service to its user (launch.rs); launcher and foreign keep it"),
    ("file_admin", "init gives a service its directories (start.rs); accountd, captured, launcher, firstboot keep it"),
    ("bluetooth", "btd keeps it for the raw HCI node"),
    ("input_inject", "btd, screend and usbtreiber keep it for virtual input devices"),
    ("sound", "audiod keeps it for the sound streams"),
    ("camera", "camerad keeps it for the camera node"),
    ("cell_chown", "foreign keeps it for the install cell of foreign packages"),
    ("compute", "llm keeps it for the graphics unit's compute node"),
    ("device_nodes", "seat keeps it for the input and display nodes"),
    ("device_handle", "zufallsquelle, netztreiber, usbtreiber, tontreiber and anzeigetreiber keep it to drive their PCI device from user mode (svcdev/pci.rs)"),
    ("device_consent", "devd keeps it to pass on which USB4 devices a person allowed PCIe"),
    ("late_files", "foreign keeps it for the cell that unpacks a Linux area into linux.new"),
];

/// What init does with its rights itself, beside handing them on. Not `load_driver`: the kernel
/// modules of `init.toml`/`modules.list` (boot.rs) are for Linux kernels; the Ultar kernel has no
/// loadable modules and binds its built-in drivers itself.
const INIT_OWN: [&str; 5] = ["mount", "reboot", "manage_groups", "set_id", "file_admin"];

fn bit(name: &str) -> u64 {
    let at = RIGHT_NAMES
        .iter()
        .position(|n| *n == name)
        .unwrap_or_else(|| panic!("unknown right {name}"));
    1 << at
}

fn mask(names: &[&str]) -> u64 {
    names.iter().fold(0, |m, n| m | bit(n))
}

fn init_mask() -> u64 {
    mask(&INIT_RIGHTS.map(|(name, _)| name))
}

fn shipped() -> Vec<ServiceSpec> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/services");
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .map(|entries| entries.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    files.retain(|path| path.extension().is_some_and(|ext| ext == "toml"));
    assert!(
        files.len() >= 20,
        "shipped service files not found in {dir:?}"
    );
    files
        .iter()
        .map(|path| ServiceSpec::load(path).unwrap_or_else(|e| panic!("{path:?}: {e:?}")))
        .collect()
}

fn kernel(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../kernel/ultar-kern/src")
        .join(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

#[test]
fn every_shipped_service_keeps_only_rights_init_holds() {
    let init = init_mask();
    for spec in shipped() {
        assert!(!spec.confinement.all_rights, "{} asks for all", spec.name);
        let beyond = spec.confinement.rights & !init;
        let names: Vec<&str> = (0..RIGHT_NAMES.len())
            .filter(|i| beyond & (1 << i) != 0)
            .map(|i| RIGHT_NAMES[i])
            .collect();
        assert!(
            names.is_empty(),
            "{} keeps {names:?}, which init does not hold (INIT_RIGHTS, Rights::INIT)",
            spec.name
        );
    }
}

#[test]
fn init_holds_no_right_that_nobody_needs() {
    let used = shipped()
        .iter()
        .fold(mask(&INIT_OWN), |m, spec| m | spec.confinement.rights);
    let init = init_mask();
    assert_eq!(
        init & !used,
        0,
        "a right in INIT_RIGHTS that no service and not init needs"
    );
    assert_eq!(used & !init, 0);
    assert_ne!(init, ALL_RIGHTS, "init must not hold every right");
    assert_eq!(init & bit("load_driver"), 0, "no service loads drivers");
    for (name, why) in INIT_RIGHTS {
        assert!(why.len() >= 25 && !why.contains('\n'), "{name}: no reason");
    }
    let names: Vec<&str> = INIT_RIGHTS.iter().map(|(name, _)| *name).collect();
    let mut sorted = names.clone();
    sorted.sort_by_key(|name| bit(name));
    sorted.dedup();
    assert_eq!(names, sorted, "INIT_RIGHTS in bit order, each once");
}

/// The kernel's rights by name (`MOUNT` → `mount`) and their bits, from rights.rs.
fn kernel_bits(rights: &str) -> BTreeMap<String, u64> {
    rights
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("pub const ")?;
            let (name, value) = rest.split_once(": Rights = Rights(1 << ")?;
            let shift: u32 = value.strip_suffix(");")?.parse().ok()?;
            Some((name.to_ascii_lowercase(), 1u64 << shift))
        })
        .collect()
}

#[test]
fn the_kernel_starts_init_with_exactly_this_set() {
    let rights = kernel("isolation/rights.rs");
    let bits = kernel_bits(&rights);
    // the names of service files are the kernel's, bit for bit
    assert_eq!(bits.len(), RIGHT_NAMES.len());
    for (at, name) in RIGHT_NAMES.iter().enumerate() {
        assert_eq!(bits.get(*name), Some(&(1 << at)), "{name}");
    }
    // pub const INIT: Rights = Rights(Rights::ALL.0 & !Rights::X.0 & !Rights::Y.0 …);
    let line = rights
        .lines()
        .find_map(|line| line.trim().strip_prefix("pub const INIT: Rights = Rights("))
        .expect("Rights::INIT in rights.rs");
    let expr = line.strip_suffix(");").expect("INIT on one line");
    let mut parts = expr.split(" & ");
    assert_eq!(parts.next(), Some("Rights::ALL.0"));
    let mut kernel_init = ALL_RIGHTS;
    for part in parts {
        let name = part
            .strip_prefix("!Rights::")
            .and_then(|p| p.strip_suffix(".0"))
            .unwrap_or_else(|| panic!("INIT: {part}"));
        kernel_init &= !bits[&name.to_ascii_lowercase()];
    }
    assert_eq!(
        kernel_init,
        init_mask(),
        "Rights::INIT differs from INIT_RIGHTS"
    );
    // PID 1 gets it; the console and the self test keep every right, the developer access starts
    // with Rights::DEVELOPER (tests/kernel_started.rs)
    let proc = kernel("proc.rs");
    let init_start = proc
        .split("pub fn spawn_init(")
        .nth(1)
        .and_then(|body| body.split("\n}\n").next())
        .expect("spawn_init in proc.rs");
    assert!(init_start.contains("Some(1), crate::groups::SYSTEM, Rights::INIT)"));
    assert_eq!(
        proc.matches("Rights::INIT").count(),
        1,
        "only PID 1 starts with it"
    );
    assert!(proc.contains(
        "iso: crate::isolation::Isolation { rights, ..crate::isolation::Isolation::host() },"
    ));
}

/// SA-3 N-01: the rights over other users' ids (`set_id`, `kill_any`) never go without an id window –
/// without one they reach every id, a person's and root's included. A service that must be root of its
/// cells says so with `id_window_cell_root` (id 0 only inside a cell).
#[test]
fn set_id_and_kill_any_go_only_with_an_id_window() {
    let over_others = ["set_id", "kill_any"]
        .iter()
        .map(|n| 1u64 << RIGHT_NAMES.iter().position(|r| r == n).unwrap())
        .fold(0, |a, b| a | b);
    for spec in shipped() {
        if spec.confinement.rights & over_others != 0 {
            let (lo, hi) = spec
                .confinement
                .id_window
                .unwrap_or_else(|| panic!("{} keeps set_id/kill_any without id_window", spec.name))
                .ids;
            // the window itself never holds root: root only through id_window_cell_root
            assert!(lo > 0, "{}: id_window {lo}-{hi} reaches root", spec.name);
        }
    }
    let foreign = shipped()
        .into_iter()
        .find(|s| s.name == "foreign")
        .expect("foreign.toml");
    assert!(foreign.confinement.id_window.is_some_and(|w| w.cell_root));
}
