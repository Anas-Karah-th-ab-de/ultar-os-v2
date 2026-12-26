//! The installer's choice for the assistant at the first start (ADR adr-modellpakete §7,
//! OFFEN-PLAN 5.14c): the `[models]` table of `selection.toml` names a pack and where it comes
//! from. A pack from the installation stick is installed as soon as the stick with that signed
//! pack is there – without asking again: the person chose it while installing, as the one who
//! sets up the administrator. It happens once (a mark in the model folder when it has ended; what a
//! restart interrupts goes on); signature, every part and every file are checked as for any
//! installation. A pack "from the server" is
//! fetched the same way once the service has a server (`--server`, OFFEN-PLAN 5.14a) and that
//! offers it; "later" does nothing. Both can be set up in Settings › Assistant or the helper's
//! sheet.

use crate::packs::installable;
use std::path::Path;
use ultar_bus::messages::model::Pack;
use ultar_modelpack::selection::{Choice, Source};
use ultar_modelpack::source::Found;

/// The mark in the model folder: the choice was taken (its content says how).
pub const DONE: &str = ".installer-choice";

/// The mark of a choice whose pack could not be installed (damaged, no space): the person sets it
/// up in the settings.
pub const FAILED: &str = "failed";

/// The mark of a choice "from the server" on a system without one: taken up again as soon as
/// the service has a server.
pub const NET_WAITS: &str = "net-waits-for-the-network-source";

/// What to do with the choice now.
#[derive(Debug, Clone)]
pub enum Step {
    /// The stick with the pack is not there yet: look again later.
    Wait,
    /// Install this pack now.
    Install(Box<Found>),
    /// Nothing (more) to do; the word goes into the mark.
    Done(&'static str),
}

/// The step for `choice` with the packs `found` on the drives and as the service shows them.
pub fn next(choice: &Choice, found: &[Found], shown: &[Pack]) -> Step {
    match choice.source {
        Source::Later => return Step::Done("later"),
        // the service asks here only without a server, or once the server offers the pack
        Source::Net if !found.iter().any(|f| f.server.is_some()) => return Step::Done(NET_WAITS),
        Source::Stick | Source::Net if choice.pack.is_empty() => return Step::Done("no-pack"),
        Source::Stick | Source::Net => {}
    }
    let Some(pack) = found.iter().find(|f| f.manifest.id == choice.pack) else {
        return Step::Wait;
    };
    match shown.iter().find(|p| p.id == choice.pack) {
        Some(p) if p.installed => Step::Done("installed"),
        Some(p) if installable(p.fit) => Step::Install(Box::new(pack.clone())),
        _ => Step::Done("does-not-fit"),
    }
}

/// Whether the choice was taken already (the mark in `models`).
pub fn taken(models: &Path) -> bool {
    models.join(DONE).exists()
}

/// Whether the choice only waited for a server ([`NET_WAITS`]).
pub fn waits_for_server(models: &Path) -> bool {
    std::fs::read_to_string(models.join(DONE)).is_ok_and(|how| how == NET_WAITS)
}

/// Marks the choice as taken with `how`.
pub fn mark(models: &Path, how: &str) -> bool {
    std::fs::create_dir_all(models).is_ok() && std::fs::write(models.join(DONE), how).is_ok()
}
