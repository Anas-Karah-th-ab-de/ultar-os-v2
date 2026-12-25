//! The launcher's part when somebody signs in or leaves (`docs/archiv/architecture/adr-personen.md`),
//! played: the session service lets nobody in before the launcher has put the person's files in
//! place. No app runs here, so there is nothing to put.

use crate::setup::Run;
use std::time::Duration;
use ultar_bus::messages::launcher::{
    PersonEnd, PersonEnded, PersonFront, PersonOutcome, PersonReply,
};
use ultar_bus::{Client, ClientOptions, ErrorCode};

/// Answers from now on, as `system.launcher` on the socket of the shipped bus.
pub fn play(run: &Run) -> Result<(), String> {
    let options = ClientOptions {
        connect_retry_for: Duration::from_secs(120),
        ..ClientOptions::named("dienstetest-launcher")
    };
    let bus = Client::connect(&run.at("run/bus/launcher.sock"), options);
    let bus = bus.map_err(|e| format!("launcher socket: {e}"))?;
    let service = bus
        .register("launcher")
        .map_err(|e| format!("launcher: {e}"))?;
    std::thread::spawn(move || {
        let _connected = bus;
        while let Ok(request) = service.recv() {
            let _ = match request.method() {
                "person_front" => request.respond::<PersonFront>(|_| {
                    let outcome = PersonOutcome::Done;
                    Ok(PersonReply { outcome })
                }),
                "person_end" => request.respond::<PersonEnd>(|_| Ok(PersonEnded::default())),
                _ => request.fail(ErrorCode::UnknownMethod),
            };
        }
    });
    Ok(())
}
