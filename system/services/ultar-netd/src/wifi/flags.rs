//! The choices of each saved network beside the list (a file of its own, `<list>-flags`,
//! 0600, so the list's format stays as it is): "connect automatically" (on unless switched
//! off) and "hidden" (probed for by name). A network without an entry has the defaults.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ultar_svckit::store::{self, StoreError};

/// The choices of one network.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Choice {
    /// Joined again automatically when in range.
    pub auto_connect: bool,
    /// Does not send its name: probed for by name.
    pub hidden: bool,
}

impl Default for Choice {
    fn default() -> Self {
        Choice {
            auto_connect: true,
            hidden: false,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Stored {
    networks: Vec<(Vec<u8>, Choice)>,
}

/// The choices of the saved networks.
#[derive(Debug, Default)]
pub struct Flags {
    path: PathBuf,
    list: Vec<(Vec<u8>, Choice)>,
}

impl Flags {
    /// The file beside the list `list` (missing or damaged: every network has the defaults).
    pub fn load(list: &Path, most: usize) -> Flags {
        let mut name = list.file_name().unwrap_or_default().to_os_string();
        name.push("-flags");
        let path = list.with_file_name(name);
        let list = store::load::<Stored>(&path)
            .map(|s| s.networks.into_iter().take(most).collect())
            .unwrap_or_default();
        Flags { path, list }
    }

    /// The choices of `ssid`.
    pub fn of(&self, ssid: &[u8]) -> Choice {
        self.list
            .iter()
            .find(|(s, _)| s == ssid)
            .map_or_else(Choice::default, |(_, c)| *c)
    }

    /// Sets the choices of `ssid`; only networks in `known` are kept.
    pub fn set(&mut self, ssid: &[u8], choice: Choice, known: &[&[u8]]) -> Result<(), StoreError> {
        self.list.retain(|(s, _)| s != ssid);
        if choice != Choice::default() {
            self.list.push((ssid.to_vec(), choice));
        }
        self.list.retain(|(s, _)| known.contains(&s.as_slice()));
        let stored = Stored {
            networks: self.list.clone(),
        };
        store::save(&self.path, &stored)
    }

    /// Whether `ssid` has choices of its own.
    pub fn has(&self, ssid: &[u8]) -> bool {
        self.list.iter().any(|(s, _)| s == ssid)
    }
}
