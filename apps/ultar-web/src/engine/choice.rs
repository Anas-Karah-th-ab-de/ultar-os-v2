//! Which engine the browser shows pages with, and which way they go out. The parts are handed
//! in (the Tor client, the engine host, the reader engine), so the order and – what matters –
//! that nothing goes past Tor when the person wants Tor are tested without them.

use crate::engine::offline::Offline;
use crate::engine::reader::fetch::Route;
use crate::privacy::gate::Socks;
use std::fmt::Display;

/// What the window shows pages with.
#[derive(Debug)]
pub enum Engine<F, R> {
    /// The full engine (WPE WebKit in its host).
    Full(F),
    /// The reader engine of the browser itself: text, links, no code of a page.
    Reader(R),
    /// No pages, and why.
    None(Offline),
}

/// Starts the first engine that can: the full one, else the reader, else none. `tor`: the
/// person's setting; then `start_tor` gives the address of its port, both engines go out
/// through it, and without it no page goes out at all. `log` gets one line per step.
pub fn choose<F, R, E: Display>(
    tor: bool,
    start_tor: impl FnOnce() -> Result<String, E>,
    full: impl FnOnce(Option<Socks>) -> Result<F, E>,
    reader: impl FnOnce(&Route) -> Result<R, E>,
    log: &mut dyn FnMut(&str),
) -> Engine<F, R> {
    let (socks, route) = if tor {
        let url = match start_tor() {
            Ok(url) => url,
            Err(e) => {
                log(&format!("tor: {e}"));
                return Engine::None(Offline::NoTor);
            }
        };
        // an address that cannot be read must never mean "straight to the internet"
        let Some(socks) = Socks::parse(&url) else {
            log("tor: its address cannot be read");
            return Engine::None(Offline::NoTor);
        };
        (Some(socks), Route::Tor(url))
    } else {
        (None, Route::Direct)
    };
    match full(socks) {
        Ok(engine) => {
            // the evidence in the app's log that the page engine is there (device check list T1)
            log("full engine started");
            return Engine::Full(engine);
        }
        Err(e) => log(&format!("full engine not available: {e}")),
    }
    match reader(&route) {
        Ok(engine) => {
            log("reader engine started");
            Engine::Reader(engine)
        }
        Err(e) => {
            log(&format!("reader engine: {e}"));
            Engine::None(Offline::NoEngine)
        }
    }
}
