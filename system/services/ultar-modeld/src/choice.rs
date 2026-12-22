//! The installer's choice for the assistant at the first start (ADR adr-modellpakete §7,
//! OFFEN-PLAN 5.14c): the `[models]` table of `selection.toml` names a pack and where it comes
//! from. A pack from the installation stick is installed as soon as the stick with that signed
//! pack is there – without asking again: the person chose it while installing, as the one who
//! sets up the administrator. It happens once (a mark in the model folder); signature, every part
//! and every file are checked as for any installation. A pack "from the server" waits for the
//! network source of the service (OFFEN-PLAN 5.14a), "later" does nothing; both are then set up
//! in Settings › Assistant or the helper's sheet.

use crate::packs::installable;
use std::path::Path;
use ultar_bus::messages::model::Pack;
use ultar_modelpack::selection::{Choice, Source};
use ultar_modelpack::source::Found;

/// The mark in the model folder: the choice was taken (its content says how).
pub const DONE: &str = ".installer-choice";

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
        Source::Net => return Step::Done("net-waits-for-the-network-source"),
        Source::Stick if choice.pack.is_empty() => return Step::Done("no-pack"),
        Source::Stick => {}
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

/// Marks the choice as taken with `how`.
pub fn mark(models: &Path, how: &str) -> bool {
    std::fs::create_dir_all(models).is_ok() && std::fs::write(models.join(DONE), how).is_ok()
}
