//! Every shipped service file runs with the least it needs: its own user
//! unless an explicit, justified allow-list says why it needs root, never
//! `all` rights, every kept right justified in the file, and no service
//! with every right at once.

use std::fs;
use std::path::{Path, PathBuf};
use ultar_init::spec::{ServiceSpec, ALL_RIGHTS, RIGHT_NAMES};

/// A service that still runs as root, and why. The three texts stand word for word in the
/// service file, one line each: `# root: …`, `# root-why: …`, `# root-until: …`; the test
/// below compares them. A service without a user and without an entry fails the test, and so
/// does an entry without a root service. Since plan 5.6 (SECURITY-AUDIT S-09) only the two
/// one-time steps are left: `updated` runs as 841, `verbund` as 852.
struct Root {
    name: &'static str,
    /// The concrete privilege the service uses as root.
    privilege: &'static str,
    /// Why no single kernel right (or group) is enough for it today.
    why_no_right: &'static str,
    /// What has to exist before root can go, and what the service runs as then.
    until: &'static str,
}

impl Root {
    fn lines(&self) -> [(&'static str, &'static str); 3] {
        [
            ("root", self.privilege),
            ("root-why", self.why_no_right),
            ("root-until", self.until),
        ]
    }
}

const ROOT_ALLOWED: [Root; 2] = [
    Root {
        name: "firstboot",
        privilege: "reads and wipes the installer's answers record in the raw partition ULTAR-BOOTCTL and hands the first account file to authd (owner 813), once at the first start of an installed system",
        why_no_right: "the Ultar kernel opens the raw A/B nodes only for effective uid 0 or the updater's user 841, each with raw_device (kernel/ultar-kern/src/rawpart.rs, open), and giving a file to another user needs file_admin, which passes every file check",
        until: "the kernel gates ULTAR-BOOTCTL by a group or a right of its own and authd adopts its account file from a hand-over directory; then a user of its own without file_admin",
    },
    Root {
        name: "ident",
        privilege: "reads the kernel's raw hardware anchors in /proc/ultar/ident and creates the installation secret 0600/0640 in /data/ultar/ident, once at every start, and ends",
        why_no_right: "the Ultar kernel lists the raw anchors (serial numbers, MAC addresses) only to uid 0; a user of its own would have to be let into that file by a group the kernel does not have, and the secret must belong to nobody who runs longer than this step",
        until: "the kernel opens /proc/ultar/ident to a group of its own (or hands the hashed anchors to a service over a node of its own); then a user ident without rights",
    },
];

/// Services with contact to the network (beyond the loopback address), and how: none runs as root,
/// each runs under exactly this system call filter profile (SECURITY-AUDIT S-09, plan 5.6;
/// `docs/ROADMAP-SECURITY.md` S1/S4). A root service with network contact would pass round every
/// later capability.
const NETWORK_FACING: [(&str, &str, &str); 9] = [
    (
        "accountd",
        "app",
        "signs in at the Ultar account server over HTTPS",
    ),
    (
        "call",
        "app",
        "calls over the account server, the TURN relay and UDP to the other device",
    ),
    ("llm", "app", "fetches language models over HTTPS"),
    ("llmcloud", "app", "asks the cloud model over HTTPS"),
    (
        "mesh",
        "app",
        "finds, pairs with and relays to the person's other devices",
    ),
    (
        "netd",
        "time",
        "DHCP, Wi-Fi, DNS, the VPN, and the clock from the network (clock_settime)",
    ),
    (
        "sshd",
        "app",
        "the switch of the developer access: whether its SSH port opens",
    ),
    ("updated", "app", "downloads signed releases over HTTPS"),
    (
        "verbund",
        "app",
        "the test disk's Verbund: discovery (UDP), pairing, commands of paired devices (TCP)",
    ),
];

/// Services beside [`NETWORK_FACING`] that keep the network (`netz = "an"`), and why. Every other shipped
/// file says `netz = "aus"` (OFFEN-PLAN 7.33 a): the kernel then refuses it every internet socket.
const NETWORK_KEPT: [(&str, &str); 4] = [
    (
        "launcher",
        "the apps it starts inherit its state, and apps use the network",
    ),
    ("foreign", "the cells of foreign programs inherit its state"),
    ("printd", "sends print jobs to printers over IPP"),
    ("voiced", "talks to its own whisper server on 127.0.0.1"),
];

/// Profiles beyond `app` and the kernel right whose one call they add (`ultar-sysfilter`).
const PROFILE_RIGHT: [(&str, &str); 3] =
    [("time", "set_time"), ("mount", "mount"), ("cell", "mount")];

/// A service with a user of its own that stays root on a kernel without rights (Linux: the
/// Galaxy A30 tree), and why. The text stands word for word in the service file as
/// `# root-on-linux: …`; a service that sets `root_on_linux` without an entry fails the test.
const LINUX_ROOT_ALLOWED: [(&str, &str); 1] = [(
    "seat",
    "on Linux (Galaxy A30) CAP_CHOWN and CAP_FOWNER do not survive the change of user in ultar-init, so the service stays root there until declared rights are kept as capabilities",
)];

fn shipped() -> Vec<(PathBuf, String, ServiceSpec)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/services");
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .map(|entries| entries.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    files.retain(|path| path.extension().is_some_and(|ext| ext == "toml"));
    files.sort();
    assert!(
        files.len() >= 20,
        "shipped service files not found in {dir:?}"
    );
    files
        .into_iter()
        .map(|path| {
            let text = fs::read_to_string(&path).unwrap_or_default();
            let spec = ServiceSpec::load(&path).unwrap_or_else(|e| panic!("{path:?}: {e:?}"));
            (path, text, spec)
        })
        .collect()
}

fn is_root(spec: &ServiceSpec) -> bool {
    matches!(spec.confinement.uid, None | Some(0))
}

#[test]
fn no_shipped_file_grants_all_rights() {
    for (path, text, spec) in shipped() {
        assert!(!spec.confinement.all_rights, "{path:?} grants all");
        let rights_lines = text
            .lines()
            .filter(|l| l.trim_start().starts_with("rights"));
        for line in rights_lines {
            assert!(!line.contains("\"all\""), "{path:?}: {line}");
        }
    }
}

#[test]
fn every_shipped_service_has_its_own_user_unless_justified() {
    for (path, text, spec) in shipped() {
        let entry = ROOT_ALLOWED.iter().find(|root| root.name == spec.name);
        if !is_root(&spec) {
            assert!(
                entry.is_none(),
                "{} is listed for root but has a user",
                spec.name
            );
            continue;
        }
        assert!(
            entry.is_some(),
            "{path:?} runs as root but is not on the allow-list"
        );
        for (key, reason) in entry.map(Root::lines).into_iter().flatten() {
            assert!(
                reason.trim().len() >= 40 && !reason.contains('\n'),
                "{}: `{key}` is no reason",
                spec.name
            );
            let line = format!("# {key}: {reason}");
            assert!(
                text.lines().any(|l| l == line),
                "{path:?} lacks the line `{line}`"
            );
        }
    }
}

#[test]
fn a_service_stays_root_on_linux_only_with_a_listed_reason() {
    let shipped = shipped();
    for (path, text, spec) in &shipped {
        let entry = LINUX_ROOT_ALLOWED
            .iter()
            .find(|(name, _)| *name == spec.name);
        if !spec.confinement.root_on_linux {
            assert!(entry.is_none(), "{} is listed but has a user", spec.name);
            continue;
        }
        let reason = entry.map_or("", |(_, reason)| reason);
        assert!(
            reason.trim().len() >= 40,
            "{path:?} stays root on Linux without a listed reason"
        );
        let line = format!("# root-on-linux: {reason}");
        assert!(
            text.lines().any(|l| l == line),
            "{path:?} lacks the line `{line}`"
        );
    }
    for (name, _) in LINUX_ROOT_ALLOWED {
        let known = shipped.iter().any(|(_, _, spec)| spec.name == name);
        assert!(known, "stale entry {name}");
    }
}

#[test]
fn every_kept_right_is_justified_and_no_service_keeps_every_right() {
    for (path, text, spec) in shipped() {
        let mask = spec.confinement.rights;
        for (bit, name) in RIGHT_NAMES.iter().enumerate() {
            if mask & (1 << bit) != 0 {
                let reason = format!("# right {name}: ");
                assert!(
                    text.contains(&reason),
                    "{path:?} keeps {name} without a reason"
                );
            }
        }
        assert_ne!(mask, ALL_RIGHTS, "{path:?} keeps every right");
    }
}

/// The sound server is the only holder of the kernel's pcm node: every other program plays and
/// records through its stream socket (docs/integration/ultar-audiod.md).
#[test]
fn only_the_sound_server_keeps_the_sound_right() {
    let bit = RIGHT_NAMES.iter().position(|n| *n == "sound").unwrap();
    let holders: Vec<String> = shipped()
        .into_iter()
        .filter(|(_, _, spec)| spec.confinement.rights & (1 << bit) != 0)
        .map(|(_, _, spec)| spec.name)
        .collect();
    assert_eq!(holders, ["audiod"], "who keeps the right sound");
}

#[test]
fn the_sound_server_knows_its_clients_by_user_id_and_shares_no_group_with_them() {
    let audiod = shipped()
        .into_iter()
        .find(|(_, _, spec)| spec.name == "audiod")
        .unwrap();
    let text = audiod.1;
    for client in ["calld:829", "mediad:824"] {
        assert!(text.contains(client), "no stream socket for {client}");
    }
    // a group of calld or mediad would also open their bus and log sockets (0660): the
    // sound server must not be a member of any client's group
    for client_group in [829, 824] {
        assert!(
            !audiod.2.confinement.groups.contains(&client_group),
            "audiod is in group {client_group}"
        );
    }
    assert!(
        text.contains("app.browser:launcher"),
        "the browser's user id comes from the launcher"
    );
    assert!(text.contains("--device") && text.contains("/dev/ultar/pcm"));
}

#[test]
fn the_allow_list_names_only_shipped_root_services_once() {
    let shipped = shipped();
    for (i, root) in ROOT_ALLOWED.iter().enumerate() {
        let spec = shipped.iter().find(|(_, _, spec)| spec.name == root.name);
        assert!(spec.is_some(), "stale root entry {}", root.name);
        assert!(
            spec.is_some_and(|(_, _, spec)| is_root(spec)),
            "{} has a user",
            root.name
        );
        assert!(
            ROOT_ALLOWED[..i]
                .iter()
                .all(|other| other.name != root.name),
            "{} twice",
            root.name
        );
    }
}

/// Root services the release images start (`SERVICES_UP` in tools/vm/make-vmware.sh, one list
/// for the PC image and the Galaxy A30 tree): only the one-time boot step `ident` (no network, no
/// kernel right, ends before the launcher starts; S1 allows listed one-time steps) – the updater
/// has its own user since plan 5.6, the seat its own user (on the A30's Linux kernel it stays
/// root, `LINUX_ROOT_ALLOWED`). `firstboot`, the other entry of the allow-list, comes into the
/// installation image only (once, before the first login) and may never come into a release
/// image as root (docs/ROADMAP-SECURITY.md, S1).
const IMAGE_ROOT_ALLOWED: [&str; 1] = ["ident"];

fn image_services() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/vm/make-vmware.sh");
    let text = fs::read_to_string(&path).unwrap_or_default();
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("SERVICES_UP=\""))
        .filter_map(|rest| rest.strip_suffix('"'))
        .flat_map(str::split_whitespace)
        .filter(|word| !word.starts_with('$'))
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_release_image_starts_only_the_ident_step_as_root() {
    let image = image_services();
    assert!(
        image.len() >= 20,
        "SERVICES_UP not found in tools/vm/make-vmware.sh"
    );
    let names: Vec<String> = shipped()
        .into_iter()
        .map(|(_, _, spec)| spec.name)
        .collect();
    for name in &image {
        assert!(names.contains(name), "image service {name} has no file");
    }
    let root: Vec<String> = shipped()
        .into_iter()
        .filter(|(_, _, spec)| is_root(spec) && image.contains(&spec.name))
        .map(|(_, _, spec)| spec.name)
        .collect();
    assert_eq!(
        root, IMAGE_ROOT_ALLOWED,
        "root services of the release image"
    );
}

#[test]
fn the_heartbeat_and_the_language_model_run_without_root() {
    let specs: Vec<ServiceSpec> = shipped().into_iter().map(|(_, _, spec)| spec).collect();
    let find = |name: &str| {
        specs
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.confinement.clone())
    };
    let heartbeat = find("heartbeat").unwrap_or_default();
    assert_eq!(
        (heartbeat.uid, heartbeat.gid, heartbeat.rights),
        (Some(65534), Some(65534), 0)
    );
    // the model service keeps `compute` alone (bit 15): the GPU's compute node, nothing else
    let llm = find("llm").unwrap_or_default();
    assert_eq!((llm.uid, llm.rights), (Some(810), 1 << 15));
}

/// `ids.toml`: users (own group of the same id), other groups, members.
struct Ids {
    users: Vec<(String, u32)>,
    groups: Vec<(String, u32)>,
    members: Vec<(String, Vec<String>)>,
}

fn ids() -> Ids {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/ids.toml");
    let text = fs::read_to_string(&path).unwrap_or_default();
    let table: toml::Table = text.parse().unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let section = |name: &str| {
        table
            .get(name)
            .and_then(|v| v.as_table())
            .cloned()
            .unwrap_or_default()
    };
    let numbers = |name: &str| -> Vec<(String, u32)> {
        section(name)
            .into_iter()
            .map(|(k, v)| {
                (
                    k,
                    v.as_integer()
                        .and_then(|n| u32::try_from(n).ok())
                        .unwrap_or(u32::MAX),
                )
            })
            .collect()
    };
    let members = section("members")
        .into_iter()
        .map(|(k, v)| {
            let names = v.as_array().map(|a| {
                a.iter()
                    .filter_map(|n| n.as_str().map(str::to_owned))
                    .collect()
            });
            (k, names.unwrap_or_default())
        })
        .collect();
    Ids {
        users: numbers("users"),
        groups: numbers("groups"),
        members,
    }
}

#[test]
fn every_id_a_service_names_is_defined_once() {
    let ids = ids();
    let mut all: Vec<u32> = ids
        .users
        .iter()
        .chain(&ids.groups)
        .map(|(_, id)| *id)
        .collect();
    assert!(!all.contains(&u32::MAX), "an id is not a number");
    all.sort_unstable();
    let count = all.len();
    all.dedup();
    assert_eq!(all.len(), count, "an id is used twice in ids.toml");
    let user_ids: Vec<u32> = ids.users.iter().map(|(_, id)| *id).collect();
    for (path, _, spec) in shipped() {
        let c = &spec.confinement;
        if let Some(uid) = c.uid {
            assert!(
                user_ids.contains(&uid),
                "{path:?}: user {uid} not in ids.toml"
            );
        }
        for gid in c.gid.iter().chain(&c.groups) {
            assert!(all.contains(gid), "{path:?}: group {gid} not in ids.toml");
        }
    }
    let names: Vec<&String> = ids
        .users
        .iter()
        .chain(&ids.groups)
        .map(|(n, _)| n)
        .collect();
    for (group, members) in &ids.members {
        assert!(names.contains(&group), "members of unknown group {group}");
        for member in members {
            assert!(
                ids.users.iter().any(|(n, _)| n == member),
                "unknown member {member}"
            );
        }
    }
}

#[test]
fn the_seat_group_holds_the_compositor_and_only_the_seat_service_sets_its_nodes() {
    let ids = ids();
    let seat = ids
        .groups
        .iter()
        .find(|(n, _)| n == "seat")
        .map(|(_, id)| *id);
    assert_eq!(seat, Some(812));
    let specs: Vec<ServiceSpec> = shipped().into_iter().map(|(_, _, spec)| spec).collect();
    let in_seat: Vec<&str> = specs
        .iter()
        .filter(|s| s.confinement.groups.contains(&812) || s.confinement.gid == Some(812))
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(
        in_seat,
        ["compositor"],
        "only the compositor may open the seat's nodes"
    );
    let members = ids
        .members
        .iter()
        .find(|(g, _)| g == "seat")
        .map(|(_, m)| m.clone());
    assert_eq!(members, Some(vec!["compositor".to_owned()]));
    let compositor = specs
        .iter()
        .find(|s| s.name == "compositor")
        .map(|s| s.program.args.clone());
    let args = compositor.unwrap_or_default();
    let after = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    assert_eq!(after("--seat-group").as_deref(), Some("812"));
    assert_eq!(
        after("--seat-state").as_deref(),
        Some("/run/ultar/seat/modes")
    );
    let seat_service = specs
        .iter()
        .find(|s| s.name == "seat")
        .map(|s| s.confinement.clone());
    let seat_service = seat_service.unwrap_or_default();
    // its own user, in no group (the kernel hands no node to a group of the holder), and the
    // one right that covers device nodes only
    let seatd = ids.users.iter().find(|(n, _)| n == "seatd").map(|u| u.1);
    assert_eq!((seat_service.uid, seatd), (Some(848), Some(848)));
    assert_eq!(seat_service.gid, Some(848));
    assert!(seat_service.groups.is_empty());
    assert_eq!(seat_service.rights, 1 << 16, "device_nodes only");
    let holders: Vec<&str> = specs
        .iter()
        .filter(|s| s.confinement.rights & (1 << 16) != 0)
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(holders, ["seat"], "who keeps the right device_nodes");
}

#[test]
fn every_service_with_network_contact_runs_filtered_and_without_root() {
    let shipped = shipped();
    for (i, (name, profile, how)) in NETWORK_FACING.iter().enumerate() {
        assert!(
            how.trim().len() >= 20,
            "{name}: say how it reaches the network"
        );
        let again = NETWORK_FACING[..i]
            .iter()
            .any(|(other, _, _)| other == name);
        assert!(!again, "{name} twice");
        let spec = shipped.iter().find(|(_, _, spec)| spec.name == *name);
        let Some((path, _, spec)) = spec else {
            panic!("stale network entry {name}")
        };
        assert!(
            !is_root(spec),
            "{path:?} has network contact and runs as root"
        );
        assert!(ROOT_ALLOWED.iter().all(|root| root.name != *name));
        let filter = spec.confinement.syscalls.map(|p| p.wort());
        assert_eq!(filter, Some(*profile), "{path:?}: system call filter");
    }
}

#[test]
fn a_profile_beyond_app_goes_only_with_its_right() {
    for profile in ultar_sys::sysfilter::Profil::ALLE {
        let word = profile.wort();
        let listed = PROFILE_RIGHT.iter().any(|(p, _)| *p == word);
        assert_eq!(listed, !profile.dazu().is_empty(), "profile {word}");
    }
    for (path, _, spec) in shipped() {
        let Some(word) = spec.confinement.syscalls.map(|p| p.wort()) else {
            continue;
        };
        let Some((_, right)) = PROFILE_RIGHT.iter().find(|(p, _)| *p == word) else {
            continue;
        };
        let bit = RIGHT_NAMES.iter().position(|n| n == right).unwrap_or(64);
        assert!(
            bit < 64 && spec.confinement.rights & (1 << bit) != 0,
            "{path:?}: profile {word} without the right {right}"
        );
    }
}

/// The value of `const <name>: u32 = <n>;` in a source file of the repository.
fn source_constant(file: &str, name: &str) -> Option<u32> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(file);
    let text = fs::read_to_string(&path).unwrap_or_default();
    let prefix = format!("const {name}: u32 = ");
    text.lines()
        .filter_map(|line| line.split_once(&prefix).map(|(_, rest)| rest))
        .find_map(|rest| rest.strip_suffix(';')?.trim().parse().ok())
}

/// The ids the kernel and the legacy surface name for the two services that left root (plan 5.6)
/// are the users their service files and ids.toml name.
#[test]
fn the_kernel_and_the_surface_name_the_users_of_the_updater_and_the_verbund() {
    let specs: Vec<ServiceSpec> = shipped().into_iter().map(|(_, _, spec)| spec).collect();
    let uid = |name: &str| {
        specs
            .iter()
            .find(|s| s.name == name)
            .and_then(|s| s.confinement.uid)
    };
    let users = ids().users;
    let listed = |name: &str| users.iter().find(|(n, _)| n == name).map(|(_, id)| *id);
    // the A/B partitions open for root or this user, with raw_device (kernel/ultar-kern/src/rawpart.rs)
    let kernel = source_constant("kernel/ultar-kern/src/rawpart.rs", "UPDATER_ID");
    assert_eq!(
        (kernel, uid("updated"), listed("updated")),
        (Some(841), Some(841), Some(841))
    );
    // ultar-shell hands shell.fern, bildschirm.raw and teilen to the Verbund's group
    let surface = source_constant("platform/ultar-shell/src/fern.rs", "VERBUND_GID");
    assert_eq!(
        (surface, uid("verbund"), listed("verbund")),
        (Some(852), Some(852), Some(852))
    );
}

#[test]
fn every_shipped_service_says_whether_it_has_the_network() {
    use ultar_init::spec::Netz;
    let shipped = shipped();
    let facing = NETWORK_FACING.iter().map(|(name, _, _)| *name);
    let kept: Vec<&str> = facing.chain(NETWORK_KEPT.iter().map(|(n, _)| *n)).collect();
    for name in &kept {
        assert!(
            shipped.iter().any(|(_, _, s)| s.name == *name),
            "stale {name}"
        );
    }
    for (path, _, spec) in &shipped {
        let want = if kept.contains(&spec.name.as_str()) {
            Netz::An
        } else {
            Netz::Aus
        };
        assert_eq!(spec.confinement.netz, Some(want), "{path:?}");
        // a driver process never has the network, whatever its name
        if spec.confinement.devices.is_some() {
            assert_eq!(want, Netz::Aus, "{path:?}: a driver with the network");
        }
    }
}

/// The installation medium's session has no program but the installer: ended by a fault it starts again,
/// otherwise the screen stays empty (device G1, 2026-12-23).
#[test]
fn the_installers_session_does_not_end_in_an_empty_screen() {
    use ultar_init::spec::Restart;
    for name in ["installer", "compositor", "seat", "devd", "bus"] {
        let (path, _, spec) = shipped()
            .into_iter()
            .find(|(_, _, s)| s.name == name)
            .expect("shipped");
        assert_ne!(spec.life.restart, Restart::Never, "{path:?}");
    }
}
