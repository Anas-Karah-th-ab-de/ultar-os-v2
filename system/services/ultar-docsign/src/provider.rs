//! What is kept of a person's provider of time stamps. The person enters its address in the
//! settings ([`PROVIDER_SETTING`](ultar_bus::messages::docsign::PROVIDER_SETTING)); as Ultar OS
//! is delivered none is entered, signatures then carry no time stamp and nobody is asked. The
//! authority the provider's first answer led to is kept here, one file per person beside their
//! key (`<account>.stamp`): an answer that leads elsewhere is not taken until the person enters
//! the provider anew.

use crate::keys::valid_account;
use crate::tsp::Trust;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ultar_svckit::store::{self, StoreError};

/// The file's content.
#[derive(Serialize, Deserialize)]
struct Kept {
    address: String,
    authority: Vec<u8>,
}

/// The authorities of the persons' providers below one directory.
pub struct Authorities {
    dir: PathBuf,
}

/// What is kept cannot be read: no answer can be judged by it.
#[derive(Debug, PartialEq, Eq)]
pub struct Damaged;

impl Authorities {
    /// They are kept below `dir`.
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, account: &str) -> Option<PathBuf> {
        valid_account(account).then(|| self.dir.join(format!("{account}.stamp")))
    }

    /// The authority known of the provider at `address`; `None` before its first time stamp.
    pub fn of(&self, account: &str, address: &str) -> Result<Option<Trust>, Damaged> {
        let path = self.path(account).ok_or(Damaged)?;
        match store::load::<Kept>(&path) {
            Ok(kept) if kept.address == address => {
                Trust::new(kept.authority).map(Some).ok_or(Damaged)
            }
            // another provider than before
            Ok(_) | Err(StoreError::Missing) => Ok(None),
            Err(_) => Err(Damaged),
        }
    }

    /// Keeps the authority of the provider at `address`; `false` when it cannot be written.
    pub fn keep(&self, account: &str, address: &str, authority: &Trust) -> bool {
        let kept = Kept {
            address: address.to_owned(),
            authority: authority.certificate().to_vec(),
        };
        let path = self.path(account);
        path.is_some_and(|path| store::save(&path, &kept).is_ok())
    }

    /// Forgets what is known of the person's provider (`true`: something was).
    pub fn forget(&self, account: &str) -> bool {
        let path = self.path(account);
        path.is_some_and(|path| std::fs::remove_file(path).is_ok())
    }
}
