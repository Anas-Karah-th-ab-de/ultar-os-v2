//! The sign-ins of saved networks (802.1X): name, password or the device's certificate, and which
//! server is the right one. In a file of its own beside the list (0600), only for networks in the
//! list, gone with the network. Never logged.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ultar_bus::messages::net::SignIn;
use ultar_svckit::store::{self, StoreError};

#[derive(Serialize, Deserialize, Default)]
struct Stored {
    sign_ins: Vec<(Vec<u8>, SignIn)>,
}

/// See the module text. (`SignIn` wipes its secrets when it is dropped.)
#[derive(Default)]
pub(super) struct SignIns {
    path: PathBuf,
    list: Vec<(Vec<u8>, SignIn)>,
}

impl std::fmt::Debug for SignIns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SignIns({})", self.list.len())
    }
}

impl SignIns {
    /// Beside the list of networks at `list`.
    pub fn load(list: &Path, max: usize) -> SignIns {
        let mut name = list.file_name().unwrap_or_default().to_os_string();
        name.push("-eap");
        let path = list.with_file_name(name);
        let mut list = store::load::<Stored>(&path).unwrap_or_default().sign_ins;
        list.truncate(max);
        SignIns { path, list }
    }

    pub fn get(&self, ssid: &[u8]) -> Option<&SignIn> {
        self.list.iter().find(|(s, _)| s == ssid).map(|(_, i)| i)
    }

    /// Keeps `sign_in` for `ssid` (`None`: forgets it); `known`: the networks in the list.
    pub fn set(
        &mut self,
        ssid: &[u8],
        sign_in: Option<&SignIn>,
        known: &[&[u8]],
    ) -> Result<(), StoreError> {
        self.list
            .retain(|(s, _)| s != ssid && known.contains(&s.as_slice()));
        if let Some(i) = sign_in.filter(|_| known.contains(&ssid)) {
            self.list.insert(0, (ssid.to_vec(), i.clone()));
        }
        let stored = Stored {
            sign_ins: self.list.clone(),
        };
        store::save(&self.path, &stored)
    }
}
