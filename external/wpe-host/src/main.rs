//! # ultar-web-engine – the WPE WebKit engine host of the Ultar Browser
//!
//! **Area:** apps (area 7). Started only by the browser (`apps/ultar-web`,
//! `engine::remote::RemoteEngine`) with the browser socket as standard input. Renders the pages
//! of the browser's tabs with WPE WebKit (HTML, CSS, JavaScript) on the CPU, hands the pixels
//! over as shared memory and speaks the protocol of `apps/ultar-web/src/ipc`. It is the only full
//! engine of the browser (Servo was given up on 21.12.2026, OFFEN-PLAN 2.10), on the TV box RK3128
//! (`docs/integration/tv-box-rk3128.md`) and on the desktop.
//!
//! * **The way out is named by the browser:** a proxy (`--proxy`) or the direct route
//!   (`--direct`, the TV box, which uses neither Tor nor a VPN). A host given neither refuses to
//!   run.
//! * **Confined by itself** (`confine`): the kernel of the box gives no cell, so before WebKit
//!   starts the host refuses to be root, gives up new privileges and puts a system call filter
//!   on itself and everything it starts. It builds no cell and says so: it starts only with
//!   `--no-cell`, and with the cell options of a page cell (`--proxy-socket`, `--cell-…`) it ends.
//! * **Pictures follow the browser:** WebKit renders the next picture of a tab only when the
//!   browser has read the last one (`system/hal/ultar-hal-wpe`, `shim/uw_platform.c`).
//! * **A remote control** (`--spatial`): arrow keys move the focus from link to link, OK
//!   follows it.
//! * **Downloads** go only into the downloads folder, under a name the host makes safe.
//! * **Sound** of pages goes from the page processes to the sound server: the browser names
//!   its stream socket (`--audio-socket`), the host puts it into the environment, and the
//!   GStreamer output `ultaraudiosink` (`system/hal/ultar-hal-wpe/gst`) of the bundle plays
//!   into it. Without the option pages are silent.
//!
//! Exit codes: 0 the browser said `Quit` or went away, 1 failed, 2 usage.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
// without WebKit only the tests use the host
#![cfg_attr(not(any(feature = "wpe", test)), allow(dead_code))]

mod args;
mod confine;
mod downloads;
mod engine;
mod events;
mod frames;
mod host;
mod input;
mod runtime;
#[cfg(test)]
mod tests;
#[cfg(feature = "wpe")]
mod wpe;

use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(args) = args::parse(std::env::args_os().skip(1)) else {
        eprintln!("ultar-web-engine: started with unknown options (only the browser starts it)");
        return ExitCode::from(2);
    };
    match confined(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ultar-web-engine: {e}");
            ExitCode::from(1)
        }
    }
}

/// Serves the browser, confined: first of all, while the host is one thread and one process –
/// what WebKit starts afterwards inherits it.
fn confined(args: args::Args) -> Result<(), String> {
    if let Err(e) = confine::end_first() {
        eprintln!("ultar-web-engine: {e}");
    }
    let confined = confine::confine()?;
    eprintln!("ultar-web-engine: {confined}");
    // before WebKit starts a thread or a process, which inherit it
    let bundle = std::env::current_exe()
        .ok()
        .and_then(|exe| runtime::bundle_root(&exe, &|p| p.is_dir(), &|p| p.is_file()));
    for (name, value) in runtime::environment(&args, bundle.as_deref()) {
        match value {
            Some(value) => std::env::set_var(name, value),
            None => std::env::remove_var(name),
        }
    }
    serve(args)
}

#[cfg(feature = "wpe")]
fn serve(args: args::Args) -> Result<(), String> {
    use ultar_web::ipc::{HostLink, LinkError};
    let link = HostLink::from_stdin().map_err(|e| format!("no browser socket: {e}"))?;
    let engine = wpe::start(&args, &link)?;
    eprintln!(
        "ultar-web-engine: WPE WebKit for {}",
        args.product.as_deref().unwrap_or("the browser")
    );
    match host::Host::new(engine, link, args.downloads).run() {
        Ok(()) | Err(LinkError::Closed) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(not(feature = "wpe"))]
fn serve(_args: args::Args) -> Result<(), String> {
    Err("built without WebKit (feature wpe)".into())
}
