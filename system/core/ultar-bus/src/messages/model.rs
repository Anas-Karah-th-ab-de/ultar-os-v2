//! Contract of the model-pack service (`model`, `ultar-modeld`, ADR
//! `docs/archiv/architecture/adr-modellpakete.md`): which signed model packs this device can install
//! (from a USB stick or installed already), how well each fits the device, and one installation
//! at a time. Installing asks an administrator in the system dialog first;
//! the service checks every part and every whole file against the signed manifest.

use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "model";

/// Most packs the state lists.
pub const MAX_PACKS: usize = 32;

/// The model-pack service's texts (`model.confirm.*`, the question in the system dialog):
/// Arabic and English built in, others from the language pack's part.
pub const PART: ultar_i18n::Part = ultar_i18n::part!("ultar-bus-model", "locales/model");

/// Text key of the question before an installation (pack name, size, licence, source).
pub const CONFIRM_INSTALL: &str = "model.confirm.install";

/// Text key of the question before an installed pack is removed (pack name, size).
pub const CONFIRM_REMOVE: &str = "model.confirm.remove";

/// How a pack fits this device.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Fit {
    /// It fits.
    Fits,
    /// It fits and is the one to take (preselected).
    Best,
    /// Too little memory.
    Memory,
    /// It needs a graphics unit (Vulkan) the device does not have.
    Graphics,
    /// Too little free space on the data partition.
    Space,
    /// An addition to a model (seeing), never alone.
    #[default]
    Addition,
}

/// Where a pack is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Place {
    /// On a USB stick or another drive (`ultar-models/`).
    #[default]
    Stick,
    /// Installed on this device (and not on a drive right now).
    Installed,
    /// On the store server.
    Server,
}

/// One pack the service knows.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Pack {
    /// Its id (`qwen4-35b-a3b-ud-q4_k_xl`, data).
    pub id: String,
    /// Its version (data).
    pub version: String,
    /// Its name in English (data; the manifest's other names stay with the service).
    pub name: String,
    /// Its tier (`klein`, `standard`, `gross`, `extra`).
    pub tier: String,
    /// Bytes of its files.
    pub size: u64,
    /// Licences of its files (`Apache-2.0`, data).
    pub licence: String,
    /// Memory it needs in megabytes.
    pub ram_mb: u64,
    /// How it fits.
    pub fit: Fit,
    /// Where it is.
    pub place: Place,
    /// It is installed on this device (in this version).
    pub installed: bool,
}

/// What the service is doing.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    /// Nothing.
    #[default]
    Idle,
    /// Waiting for an administrator in the system dialog.
    Confirming,
    /// Copying and checking parts.
    Copying,
    /// Assembling and checking the whole files.
    Assembling,
    /// The last job is done.
    Done,
    /// The last job failed (see [`Failure`]).
    Failed,
}

/// Why a job failed.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Failure {
    /// No failure.
    #[default]
    None,
    /// The administrator said no, or nobody answered.
    Declined,
    /// A part or a file is not what the signed manifest pins (it was not kept).
    Checksum,
    /// A part is missing on the drive (pulled out?) – the job resumes next time.
    Missing,
    /// Too little free space.
    Space,
    /// Reading or writing failed.
    Io,
}

/// `model.state` – what the service knows and does (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ModelState {
    /// The packs: installed ones first, then by tier, largest first.
    pub packs: Vec<Pack>,
    /// Manifests on a drive that no trusted key signed or that are damaged (never offered).
    pub refused: u32,
    /// Memory of the device in megabytes.
    pub ram_mb: u64,
    /// The device has a graphics unit with Vulkan.
    pub vulkan: bool,
    /// Free bytes on the data partition.
    pub free: u64,
    /// What it is doing.
    pub phase: Phase,
    /// The pack of the job (`""`: none).
    pub job: String,
    /// Bytes done of the job.
    pub done: u64,
    /// Bytes of the job.
    pub total: u64,
    /// Why the last job failed.
    pub failure: Failure,
}

/// `model.install` – install a pack from where it lies. Asks an administrator first; the
/// answer comes when the job started or was refused, its progress in [`ModelState`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Install {
    /// The pack.
    pub id: String,
}

/// `model.remove` – remove an installed pack from this device (OFFEN-PLAN 5.14a). Asks an
/// administrator first; files another installed pack still needs stay. The model services
/// need no restart: the language model service picks its model when it loads one, voice
/// control looks at its model folder every second.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Remove {
    /// The pack.
    pub id: String,
}

/// `model.scan` – look at the drives again now.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Scan {}

/// Why a call was refused.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Refusal {
    /// Not refused.
    #[default]
    None,
    /// No such pack.
    Unknown,
    /// It does not fit this device.
    DoesNotFit,
    /// Another job runs.
    Busy,
}

/// Answer to [`Install`], [`Remove`] and [`Scan`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Started {
    /// The job started (or the scan ran).
    pub ok: bool,
    /// Why not.
    pub refusal: Refusal,
}

macro_rules! version {
    ($v:literal: $($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = $v; } )* };
}
version!(1: ModelState, Install, Remove, Scan, Started);

impl Topic for ModelState {
    const TOPIC: &'static str = "model.state";
    const RETAINED: bool = true;
}

impl Call for Install {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "install";
    type Reply = Started;
}

impl Call for Remove {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "remove";
    type Reply = Started;
}

impl Call for Scan {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "scan";
    type Reply = Started;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn the_state_and_the_calls_round_trip() {
        let state = ModelState {
            packs: vec![Pack {
                id: "qwen4".into(),
                size: 36 << 30,
                fit: Fit::Best,
                ..Pack::default()
            }],
            phase: Phase::Copying,
            done: 1,
            total: 2,
            ..ModelState::default()
        };
        assert_eq!(
            decode::<ModelState>(&encode(&state).unwrap()).unwrap(),
            state
        );
        let install = Install { id: "qwen4".into() };
        assert_eq!(
            decode::<Install>(&encode(&install).unwrap()).unwrap(),
            install
        );
        let started = Started {
            ok: false,
            refusal: Refusal::Busy,
        };
        assert_eq!(
            decode::<Started>(&encode(&started).unwrap()).unwrap(),
            started
        );
    }

    #[test]
    fn the_confirmation_texts_exist_in_the_built_in_languages() {
        let german = include_str!("../../locales/model/de.ftl");
        for catalog in [PART.ar, PART.en, german] {
            assert!(catalog.contains(CONFIRM_INSTALL));
            assert!(catalog.contains(CONFIRM_REMOVE));
        }
        let remove = Remove { id: "qwen4".into() };
        assert_eq!(decode::<Remove>(&encode(&remove).unwrap()).unwrap(), remove);
    }
}
