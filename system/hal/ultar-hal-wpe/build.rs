//! With the feature `wpe`: compiles the C layer (shim/) against WPE WebKit and links it. The
//! compiler flags come from pkg-config (`PKG_CONFIG` names the program; a cross build uses the
//! one of the Buildroot SDK, which answers for its sysroot).

use std::process::{Command, ExitCode};

const PACKAGES: [&str; 2] = ["wpe-webkit-2.0", "wpe-platform-2.0"];

fn pkg_config(what: &str) -> Result<Vec<String>, String> {
    let program = std::env::var("PKG_CONFIG").unwrap_or_else(|_| "pkg-config".into());
    let output = Command::new(&program)
        .arg(what)
        .args(PACKAGES)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{program} {what} {PACKAGES:?}: {reason}"));
    }
    let words = String::from_utf8_lossy(&output.stdout);
    Ok(words.split_whitespace().map(str::to_owned).collect())
}

fn build() -> Result<(), String> {
    let mut build = cc::Build::new();
    build
        .files([
            "shim/uw.c",
            "shim/uw_platform.c",
            "shim/uw_page.c",
            "shim/uw_form.c",
        ])
        .std("gnu11")
        .warnings(true)
        .extra_warnings(true);
    for flag in pkg_config("--cflags")? {
        build.flag(&flag);
    }
    build
        .try_compile("ultarhalwpe")
        .map_err(|e| e.to_string())?;
    for flag in pkg_config("--libs")? {
        if let Some(dir) = flag.strip_prefix("-L") {
            println!("cargo:rustc-link-search=native={dir}");
        } else if let Some(lib) = flag.strip_prefix("-l") {
            println!("cargo:rustc-link-lib={lib}");
        } else {
            println!("cargo:rustc-link-arg={flag}");
        }
    }
    println!("cargo:rustc-link-lib=m");
    Ok(())
}

fn main() -> ExitCode {
    println!("cargo:rerun-if-changed=shim");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG");
    if std::env::var_os("CARGO_FEATURE_WPE").is_none() {
        return ExitCode::SUCCESS;
    }
    match build() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ultar-hal-wpe: {e}");
            ExitCode::FAILURE
        }
    }
}
