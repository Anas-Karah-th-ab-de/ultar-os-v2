//! WPE WebKit is the browser's only full engine (OFFEN-PLAN 2.10, the owner's decision of
//! 21.12.2026: Servo is given up). Its host, build scripts and runs are gone; nothing that builds,
//! delivers or tests the system may still name them, and the browser starts no other host.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every file below `dir` (no `target`, no `.git`).
fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name();
        if name == "target" || name == ".git" || name == "out" {
            continue;
        }
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p);
        }
    }
}

#[test]
fn the_servo_host_and_its_tools_are_gone() {
    for gone in [
        "external/servo-host",
        "scripts/build-servo-engine.sh",
        "scripts/bundle-servo-engine.sh",
        "tools/servo",
        "tools/kern-test/servo-run.sh",
        "tools/ultar-paketbau/pakete/servo-laufzeit",
    ] {
        assert!(!root().join(gone).exists(), "{gone} is still there");
    }
    // what builds, delivers and tests: no step, script or workspace names them any more
    let mut all = Vec::new();
    for dir in [".github", "tools", "scripts", "rootfs"] {
        files(&root().join(dir), &mut all);
    }
    all.push(root().join("Cargo.toml"));
    let names = [
        "servo-host",
        "build-servo-engine",
        "bundle-servo-engine",
        "servo-run.sh",
        "servo-laufzeit",
    ];
    for file in all {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        for name in names {
            assert!(
                !text.contains(name),
                "{} still names {name}",
                file.display()
            );
        }
    }
}

#[test]
fn the_browser_starts_only_the_wpe_host() {
    let bin = std::fs::read_to_string(root().join("apps/ultar-web/src/bin/ultar-web.rs")).unwrap();
    // one way to the full engine: the host that confines itself (no page cell of another engine)
    assert!(bin.contains("fn start_box_engine"));
    assert!(!bin.contains("fn start_engine("));
    assert!(!bin.contains("CellSpec::page"));
    assert_eq!(bin.matches("RemoteEngine::start(").count(), 1);
}
