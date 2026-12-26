//! Programs the Ultar kernel starts itself – outside `ultar-init` and so outside the service
//! files and their allow-list (`shipped_services.rs`). Each of them starts as root with every
//! kernel right (`Isolation::host`) – except ultar-init, which starts with the fixed set of
//! `init_rights.rs`, the developer access with `Rights::DEVELOPER`, and a driver process of the
//! console with `Rights::DEVICE_HANDLE` alone – so each stands here with
//! the condition under which it starts and the reason it may. The test reads the kernel's sources: a start that is not
//! listed, a listed one that is gone, a new way to start a program, or the developer access
//! without its switch fails it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The kernel's calls that start a program (`kernel/ultar-kern/src/proc.rs`).
const START_CALLS: [&str; 6] = [
    "spawn",
    "spawn_hintergrund",
    "spawn_hintergrund_als",
    "spawn_init",
    "spawn_treiber",
    "spawn_treiber_image",
];

/// One place in the kernel that starts programs.
struct Started {
    /// Source file below `kernel/ultar-kern/src`.
    file: &'static str,
    /// Which of [`START_CALLS`].
    call: &'static str,
    /// How often the file calls it.
    times: usize,
    /// What is started.
    program: &'static str,
    /// Under which condition.
    when: &'static str,
    /// Why it may start as root with every right.
    why: &'static str,
}

const KERNEL_STARTED: [Started; 9] = [
    Started {
        file: "start.rs",
        call: "spawn_init",
        times: 1,
        program: "ultar-init as PID 1",
        when: "an installed system whose /etc/ultar/session says init (init_starten, also after an installation), and again when it ended, at most three times in a row (start::sitzung)",
        why: "the service manager: it gives every service the user and the rights of its service file and drops the rest, so it holds every right a service keeps and the ones it needs itself (Rights::INIT, tests/init_rights.rs) - not load_driver",
    },
    Started {
        file: "start.rs",
        call: "spawn",
        times: 1,
        program: "ultar-shell (desktop_starten)",
        when: "only when no service manager started and a screen is there",
        why: "the session of an image without the service manager; a release image carries no ultar-shell",
    },
    Started {
        file: "shell.rs",
        call: "spawn_init",
        times: 1,
        program: "a program as PID 1 (the console command init of a test kernel)",
        when: "test kernel only (cargo feature konsole; the shipped kernel compiles konsole_aus.rs instead), typed at its console while that is open (console_open)",
        why: "the kernel tests check what PID 1 may do and start the service manager on a test image; the shipped kernel does not contain this code (tools/release/check-kern-konsole.sh)",
    },
    Started {
        file: "shell.rs",
        call: "spawn",
        times: 2,
        program: "any program typed at the kernel console (run_program) and the console command zuteilfehler (a program run with refused memory requests, a test of the kernel)",
        when: "test kernel only (cargo feature konsole), while its console is open: test image, installation medium, or developer access on (console_open)",
        why: "the kernel tests run their programs this way; the shipped kernel does not contain this code (tools/release/check-kern-konsole.sh)",
    },
    Started {
        file: "start.rs",
        call: "spawn_hintergrund_als",
        times: 1,
        program: "ultar-sshd, the developer access (port 2222, keys only)",
        when: "only with developer access on (fs::developer): /etc/ultar/entwickler of a developer image, or /data/ultar/entwickler/an in the sealed folder (a real folder of user 850, 0700: fs::developer_dir_sealed), and no .../aus; the port opens for the listener's user only (offen PORT nutzer 850); the program listens only once a key is allowed",
        why: "user 850 (not root since SA-5, SECURITY-AUDIT V-15) with Rights::DEVELOPER only (kill_any, set_id, file_admin; SECURITY-AUDIT S-03) inside the id window 850-851, which bounds file_admin as a whole since SA-6 (cred.rs IdWindow::files: entries of 850/851, device nodes, /run/ultar; no file of root, a person, an app or another service): it reads the folder of 850 and serves the remote-control commands, and starts every session as user 851 in no other group and without any right (ultar-sshd sitzung.rs), so a session loads no driver, writes no raw partition or key list, changes no firewall and restarts nothing; a shipped system has no switch and starts nothing",
    },
    Started {
        file: "shell.rs",
        call: "spawn_treiber",
        times: 1,
        program: "a driver in user mode named at the kernel console (console command treiberprozess, e.g. ultar-netztreiber on a kernel without init)",
        when: "test kernel only (cargo feature konsole), while its console is open (console_open), typed there with the program and one or two PCI ids (and `+eingabe` for a driver of keyboards and mice)",
        why: "the opposite of every right: it starts with the one right device_handle (with `+eingabe` also input_inject, as the service usbtreiber has it) and a device window of the ids named, as init gives a service with geraete (docs/archiv/integration/pci-griff.md); the console command start beside it already runs any program with every right, so this adds no way in",
    },
    Started {
        file: "proc/carried.rs",
        call: "spawn_treiber_image",
        times: 1,
        program: "ultar-blocktreiber from the kernel's own image, as the driver of the boot disk and as the process that stands by for it",
        when: "only in a kernel built with the feature startplatte (not the shipped one), for a storage controller the owner named in the switch file treiberprozess and the kernel shut off behind the IOMMU with interrupt remapping",
        why: "the opposite of every right: the one right device_handle and a device window of that one controller; the program is no file of the disk but part of the kernel image, covered by Secure Boot and the measurement of the kernel (docs/archiv/integration/block-bruecke.md)",
    },
    Started {
        file: "ferntest.rs",
        call: "spawn_hintergrund",
        times: 2,
        program: "/bin/sh with the record loop of the remote hardware test; /bin/sh running the operator's check script ultar/pruefung.sh once",
        when: "laboratory kernel only (cargo feature ferntest; the shipped kernel compiles ferntest_off.rs instead) and the flag file ultar/ferntest on a start partition; the check script only when a start partition has ultar/pruefung.sh",
        why: "copies the kernel's state files to /data/ultar/ferntest while a test computer runs unattended, and checks with every right what the developer session no longer may since OFFEN-PLAN 5.1 (WLAN, ulaunch, ultar-ctl), output in /data/ultar/ferntest/pruefung.txt; the shipped kernel does not contain this code",
    },
    Started {
        file: "selftest.rs",
        call: "spawn",
        times: 4,
        program: "the kernel's test programs in /bin (kerntest, rechtetest, zelltest ...)",
        when: "only with the flag file ultar-kern/selbsttest.txt on the FAT start partition, or in a kernel built with the cargo feature remote-test",
        why: "the self test of test images checks the kernel's gates from a process that starts with every right; a release image has neither the flag file nor these programs",
    },
];

fn kernel_src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../kernel/ultar-kern/src")
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("{dir:?}: {e}"));
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn read(name: &str) -> String {
    let path = kernel_src().join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

/// (file, call) -> number of call sites `proc::<call>(` in the kernel's sources.
fn call_sites() -> BTreeMap<(String, String), usize> {
    let root = kernel_src();
    let mut files = Vec::new();
    sources(&root, &mut files);
    assert!(files.len() >= 50, "kernel sources not found in {root:?}");
    let mut found = BTreeMap::new();
    for path in files {
        let text = fs::read_to_string(&path).unwrap_or_default();
        let name = path.strip_prefix(&root).unwrap_or(&path);
        let name = name.to_string_lossy().into_owned();
        for call in START_CALLS {
            let times = text.matches(&format!("proc::{call}(")).count();
            if times > 0 {
                found.insert((name.clone(), call.to_owned()), times);
            }
        }
    }
    found
}

#[test]
fn every_program_the_kernel_starts_is_listed_with_its_reason() {
    let listed: BTreeMap<(String, String), usize> = KERNEL_STARTED
        .iter()
        .map(|s| ((s.file.to_owned(), s.call.to_owned()), s.times))
        .collect();
    assert_eq!(listed.len(), KERNEL_STARTED.len(), "an entry twice");
    assert_eq!(
        call_sites(),
        listed,
        "the kernel's program starts differ from KERNEL_STARTED"
    );
    for s in &KERNEL_STARTED {
        for (what, text) in [("program", s.program), ("when", s.when), ("why", s.why)] {
            assert!(
                text.trim().len() >= 15 && !text.contains('\n'),
                "{} {}: `{what}` says nothing",
                s.file,
                s.call
            );
        }
        assert!(s.when.len() >= 40 && s.why.len() >= 40, "{}", s.file);
    }
}

#[test]
fn the_kernel_has_no_other_way_to_start_a_program() {
    let text = read("proc.rs");
    let mut public: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("pub fn spawn"))
        .filter_map(|rest| rest.split('(').next())
        .collect();
    public.sort_unstable();
    assert_eq!(
        public,
        [
            "",
            "_hintergrund",
            "_hintergrund_als",
            "_init",
            "_treiber",
            "_treiber_image"
        ],
        "pub fn spawn* in proc.rs"
    );
    // what the list says about every one of them: root with every right
    let isolation = read("isolation/mod.rs");
    assert!(isolation.contains("rights: Rights::ALL, cred: crate::cred::Cred::ROOT"));
}

#[test]
fn the_developer_access_starts_only_behind_its_switch() {
    let helpers = read("start.rs");
    let start = helpers
        .find("pub fn entwickler_starten()")
        .unwrap_or_else(|| panic!("entwickler_starten is gone from start.rs"));
    let body = &helpers[start..];
    let end = body.find("\n}\n").unwrap_or(body.len());
    let body = &body[..end];
    let switch = body.find("let an = crate::fs::developer();");
    let gate = body.find("if !an {\n        return;\n    }");
    let spawn = body.find("proc::spawn_hintergrund_als(");
    let port = body.find("firewall::befehl(");
    // the listener's rights, bounded to the ids 850-851 (SA-2, V-15), and the port only for its user (S-03)
    assert!(body.contains("crate::isolation::rights::Rights::DEVELOPER, Some(FENSTER), LAUSCHER)"));
    assert!(body.contains("const LAUSCHER: u32 = crate::fs::DEVELOPER_OWNER;"));
    assert!(body.contains("const FENSTER: (u32, u32) = (850, 851);"));
    assert!(body.contains("\"offen {port} nutzer {LAUSCHER}\""));
    assert!(body.contains(".filter(|_| crate::fs::developer_dir_sealed())"));
    assert!(
        switch.is_some() && gate.is_some(),
        "the switch is not asked"
    );
    assert!(
        gate < port && gate < spawn && spawn.is_some() && port.is_some(),
        "port or program before the switch"
    );
    // the switch itself: on by a file of the image or of the sealed folder on the data partition,
    // off wins
    let fs = read("fs.rs");
    assert!(fs.contains(
        "stat(\"/data/ultar/entwickler/aus\").is_none() && (stat(\"/etc/ultar/entwickler\").is_some() || (stat(\"/data/ultar/entwickler/an\").is_some() && developer_dir_sealed()))"
    ));
    // sealed: a real folder of the switch's user 850 (ids.toml `sshd`), no bits for group or others
    assert!(fs.contains("pub const DEVELOPER_OWNER: u32 = 850;"));
    assert!(fs.contains(
        "a.mode & crate::perm::S_IFMT == crate::perm::S_IFDIR && a.uid == DEVELOPER_OWNER && a.mode & 0o077 == 0"
    ));
    // the set itself: three rights, the one the server keeps (ultar-sshd sitzung.rs DIENST_RECHTE)
    let rights = read("isolation/rights.rs");
    assert!(rights.contains(
        "pub const DEVELOPER: Rights = Rights(Rights::KILL_ANY.0 | Rights::SET_ID.0 | Rights::FILE_ADMIN.0);"
    ));
    // the laboratory's record loop is not part of a shipped kernel
    let main = read("main.rs");
    assert!(main.contains("#[cfg(feature = \"ferntest\")]\nmod ferntest;"));
    assert!(main.contains(
        "#[cfg(not(feature = \"ferntest\"))]\n#[path = \"ferntest_off.rs\"]\nmod ferntest;"
    ));
}

/// The kernel console starts programs with every right and without a login: it is compiled only with the cargo
/// feature `konsole` (OFFEN-PLAN 3.7c), which is off by default and which no delivery build names.
#[test]
fn the_shipped_kernel_has_no_console() {
    let main = read("main.rs");
    assert!(main.contains("#[cfg(feature = \"konsole\")]\nmod shell;\n"));
    assert!(main.contains(
        "#[cfg(not(feature = \"konsole\"))]\n#[path = \"konsole_aus.rs\"]\nmod shell;\n"
    ));
    assert_eq!(main.matches("mod shell;").count(), 2);
    let manifest = fs::read_to_string(kernel_src().join("../Cargo.toml")).unwrap_or_default();
    assert!(manifest.contains("\nkonsole = []\n"));
    // (what is on by default is named here: the console is not part of it, nor is anything that could bring it)
    assert!(
        manifest.contains("\ndefault = [\"xhci-irq\"]\n"),
        "default features"
    );
    assert!(manifest.contains("\nxhci-irq = []\n"));
    let off = read("konsole_aus.rs");
    for call in START_CALLS {
        assert!(!off.contains(call), "{call}");
    }
    assert!(!off.contains("serial_get"));
    let root = kernel_src().join("../../..");
    for build in [
        "tools/vm/make-vmware.sh",
        "tools/release/build-release.sh",
        "tools/ci/reproduzierbar.sh",
    ] {
        let text = fs::read_to_string(root.join(build)).unwrap_or_default();
        assert!(!text.is_empty(), "{build}");
        assert!(!text.contains("KERN_KONSOLE"), "{build}");
    }
}
