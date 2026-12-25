//! The sources on the person's drives, each under the name of its drive. What the drives are, and
//! which partitions a computer only starts from, says the drive service (`volumes.state`,
//! retained): a drive's folder has nothing but the kernel's name.

use super::SystemBackend;
use crate::source::{find_sources, FoundSource, OnDrive};
use std::time::{Duration, Instant};
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::messages::volumes_names::kind_in;
use ultar_bus::Client;

/// Longest wait for the drive service, which tells of a drive a moment after it is mounted. The
/// sources are shown without its word too, each as some drive of its kind.
const PATIENCE: Duration = Duration::from_secs(1);

fn folder(source: &FoundSource) -> &str {
    let name = source.dir.file_name().and_then(|name| name.to_str());
    name.unwrap_or_default()
}

/// What the drive service tells, once it has told of the drives of all of `found`, or as far as
/// it came within [`PATIENCE`].
fn told(bus: &Client, found: &[FoundSource]) -> VolumesState {
    let mut told = VolumesState::default();
    let Ok(states) = bus.subscribe::<VolumesState>() else {
        return told;
    };
    let until = Instant::now() + PATIENCE;
    let known = |told: &VolumesState, at: &str| told.at(at).is_some() || told.starts_from(at);
    while !found.iter().all(|source| known(&told, folder(source))) {
        match states.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(state) => told = state,
            Err(_) => break,
        }
    }
    told
}

/// `found` with the names of their drives; what lies on a partition a computer starts from is
/// left out.
fn named(found: Vec<FoundSource>, told: &VolumesState) -> Vec<FoundSource> {
    let one = |mut source: FoundSource| {
        if told.starts_from(folder(&source)) {
            return None;
        }
        source.drive = match told.at(folder(&source)) {
            Some(drive) => OnDrive {
                kind: drive.kind.word(),
                label: drive.label.clone(),
                bytes: drive.size_bytes,
            },
            None => OnDrive {
                kind: kind_in(folder(&source)).word(),
                ..OnDrive::default()
            },
        };
        Some(source)
    };
    found.into_iter().filter_map(one).collect()
}

impl SystemBackend {
    /// The sources on the drives.
    pub(super) fn sources(&self) -> Vec<FoundSource> {
        let found = find_sources(&self.media_dir, &self.trusted_dir);
        match &self.bus {
            Some(bus) if !found.is_empty() => {
                let told = told(bus, &found);
                named(found, &told)
            }
            _ => found,
        }
    }
}
