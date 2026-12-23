//! WPE WebKit is the browser's only full engine (OFFEN-PLAN 2.10, the owner's decision of
//! 21.12.2026: Servo is given up). Its host, build scripts and runs are gone; nothing that builds,
//! delivers or tests the system may still name them, and the browser starts no other host.

use std::path::{Path, PathBuf};
use ultar_web::engine::choice::{choose, Engine};
use ultar_web::engine::offline::Offline;
use ultar_web::engine::reader::fetch::Route;
use ultar_web::privacy::gate::Socks;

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

/// What the pieces were asked for while the browser chose its engine.
#[derive(Default)]
struct Asked {
    tor: usize,
    socks: Vec<Option<Socks>>,
    routes: Vec<Route>,
    log: Vec<String>,
}

/// Chooses with stand-ins: `address` of Tor's port, whether the full and the reader engine
/// start.
fn chosen(
    tor: bool,
    address: Result<&str, &str>,
    full: bool,
    reader: bool,
) -> (Engine<&'static str, &'static str>, Asked) {
    let mut asked = Asked::default();
    let Asked {
        tor: tors,
        socks,
        routes,
        log,
    } = &mut asked;
    let picked = choose(
        tor,
        || {
            *tors += 1;
            address.map(str::to_owned).map_err(str::to_owned)
        },
        |s| {
            socks.push(s);
            full.then_some("full").ok_or("no bundle".to_owned())
        },
        |r| {
            routes.push(r.clone());
            reader.then_some("reader").ok_or("no fonts".to_owned())
        },
        &mut |line| log.push(line.to_owned()),
    );
    (picked, asked)
}

const TOR: &str = "socks5h://u:p@127.0.0.1:9";

#[test]
fn the_full_engine_comes_first_then_the_reader_then_none() {
    let (picked, asked) = chosen(false, Err("never asked"), true, true);
    assert!(matches!(picked, Engine::Full("full")));
    assert_eq!((asked.tor, asked.socks), (0, vec![None]));
    assert!(asked.routes.is_empty(), "no second engine beside it");
    let (picked, asked) = chosen(false, Err("never asked"), false, true);
    assert!(matches!(picked, Engine::Reader("reader")));
    assert!(matches!(asked.routes[..], [Route::Direct]));
    assert_eq!(asked.log[0], "full engine not available: no bundle");
    let (picked, _) = chosen(false, Err("never asked"), false, false);
    assert!(matches!(picked, Engine::None(Offline::NoEngine)));
}

#[test]
fn with_tor_wanted_nothing_goes_out_beside_it() {
    let (picked, asked) = chosen(true, Ok(TOR), true, true);
    assert!(matches!(picked, Engine::Full("full")));
    assert_eq!(asked.socks, [Socks::parse(TOR)], "through Tor's port");
    assert!(asked.socks[0].is_some());
    let (picked, asked) = chosen(true, Ok(TOR), false, true);
    assert!(matches!(picked, Engine::Reader("reader")));
    assert!(matches!(&asked.routes[..], [Route::Tor(url)] if url == TOR));
    // Tor does not start, or gives an address nobody can read: no engine is started at all
    for address in [Err("no directory"), Ok("http://127.0.0.1:9"), Ok("")] {
        let (picked, asked) = chosen(true, address, true, true);
        assert!(matches!(picked, Engine::None(Offline::NoTor)));
        assert!(asked.socks.is_empty() && asked.routes.is_empty());
    }
}
