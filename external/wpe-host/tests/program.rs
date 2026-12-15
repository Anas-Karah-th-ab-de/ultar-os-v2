//! The built program, started as the browser starts it: it confines itself before anything
//! else, and as root it does not run at all. Built without WebKit (the feature `wpe` needs the
//! runtime of the box), so the program ends where WebKit would start.
#![cfg(not(feature = "wpe"))]

use std::process::{Command, Output, Stdio};

/// What the program says and how it ends; `None` where this machine cannot start it: the ARM
/// tests run under an emulator that is given only the test itself. Then starting fails as
/// "not a program", or the child ends with 127 and without a word – the program's own ends
/// are 0, 1 and 2, and it never fails silently.
fn engine(options: &[&str]) -> Option<Output> {
    let run = Command::new(env!("CARGO_BIN_EXE_ultar-web-engine"))
        .args(options)
        .stdin(Stdio::null())
        .output();
    match run {
        // ENOEXEC
        Err(e) if e.raw_os_error() == Some(8) => None,
        Ok(out) if out.status.code() == Some(127) && out.stderr.is_empty() => None,
        other => Some(other.expect("the program starts")),
    }
}

#[test]
fn the_program_confines_itself_before_the_engine_starts() {
    let Some(out) = engine(&["--direct", "--no-cell"]) else {
        return;
    };
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{said}");
    if ultar_sys::euid() == 0 {
        assert!(said.contains("does not run as root"), "{said}");
        assert!(!said.contains("confined"), "{said}");
        assert!(!said.contains("WebKit"), "{said}");
        return;
    }
    let wanted = if ultar_sys::seccomp::available() {
        "confined: no new privileges, system calls filtered"
    } else {
        "this kernel has no seccomp filters"
    };
    let confined = said.find(wanted).unwrap_or_else(|| panic!("{said}"));
    let engine = said
        .find("built without WebKit")
        .unwrap_or_else(|| panic!("{said}"));
    assert!(confined < engine, "{said}");
}

#[test]
fn unknown_options_end_the_program_before_anything_else() {
    let Some(out) = engine(&["--direct"]) else {
        return;
    };
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(
        !said.contains("confined") && !said.contains("root"),
        "{said}"
    );
}

#[test]
fn the_browser_does_not_wait_for_a_host_that_ended() {
    use std::time::{Duration, Instant};
    use ultar_web::engine::remote::{HostConfig, RemoteEngine};
    // this build has no WebKit (and root is refused): the host ends before it is ready, and
    // the browser of the box then shows pages with its reader engine – at once, not after
    // the twenty seconds a host may take to start
    let folder = std::env::temp_dir();
    let config = HostConfig {
        program: env!("CARGO_BIN_EXE_ultar-web-engine").into(),
        cell: None,
        profile: folder.clone(),
        downloads: folder,
        user_agent: "UltarWeb/test".into(),
        filter: None,
        proxy: None,
        proxy_socket: None,
        audio_socket: None,
        direct: true,
        spatial: true,
    };
    let begun = Instant::now();
    assert!(RemoteEngine::start(&config).is_err());
    assert!(begun.elapsed() < Duration::from_secs(5));
}
