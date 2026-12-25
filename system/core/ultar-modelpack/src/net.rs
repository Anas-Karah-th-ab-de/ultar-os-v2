//! Packs from the store server (feature `net`): the same files as on a stick, over HTTPS.
//!
//! ```text
//! <server>/ultar-models/packs.txt               names of the manifests, one a line (only a hint)
//! <server>/ultar-models/<id>.modelpack.toml     manifest, and its `.sig`
//! <server>/ultar-models/<sha256>                a part; `Range` continues one that broke off
//! ```
//!
//! Nothing of it is trusted: a manifest counts when a key of this device signed it, a part when
//! it hashes to what that manifest pins ([`crate::store::Store::receive`]). A redirect is not
//! followed – the server the device was told is the only one it speaks to.

use crate::manifest::{is_sha256, plain_name, Manifest, MAX_MANIFEST, SUFFIX};
use crate::source::{Found, Source, STICK_FOLDER};
use crate::store::{Progress, Store};
use crate::Error;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The list of the manifests on the server.
pub const LIST: &str = "packs.txt";
/// Most manifests taken from one list.
pub const MAX_LISTED: usize = 16;
/// Longest wait for a connection and for the next bytes.
const WAIT: Duration = Duration::from_secs(30);
/// Tries for a transfer that brings nothing new, and the first pause between them.
const TRIES: u32 = 5;

/// The signed packs of a list, and the manifests that are none with the reason.
pub type Listed = (Vec<Found>, Vec<(PathBuf, Error)>);

/// A server that has packs.
#[derive(Clone)]
pub struct Server {
    base: String,
    agent: ureq::Agent,
    pause: Duration,
}

/// `https://…`, or plain `http` on this device itself (tests).
fn address_ok(url: &str) -> bool {
    let own = url
        .strip_prefix("http://127.0.0.1")
        .is_some_and(|r| r.starts_with(':'));
    let host = url.strip_prefix("https://").unwrap_or_default();
    (own || (!host.is_empty() && !host.starts_with('/')))
        && url
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'@' | b'?' | b'#' | b'\\'))
}

fn failed(what: &str, e: ureq::Error) -> Error {
    match e {
        ureq::Error::Status(404, _) => Error::Missing(what.to_owned()),
        ureq::Error::Status(code, _) => Error::Io(format!("{what}: HTTP {code}")),
        ureq::Error::Transport(t) => Error::Io(format!("{what}: {}", t.kind())),
    }
}

impl Server {
    /// The server at `url` (`https://host/path`); `None`: no address packs may come from.
    pub fn new(url: &str) -> Option<Self> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(WAIT)
            .timeout_read(WAIT)
            .timeout_write(WAIT)
            .redirects(0)
            .build();
        address_ok(url).then(|| Self {
            base: url.trim_end_matches('/').to_owned(),
            agent,
            pause: Duration::from_secs(2),
        })
    }

    /// Another pause between two tries (tests).
    #[must_use]
    pub fn with_pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }

    /// The host, as the person reads it.
    pub fn host(&self) -> &str {
        let rest = self.base.split_once("://").map_or("", |(_, r)| r);
        rest.split('/').next().unwrap_or_default()
    }

    fn get(&self, name: &str, offset: u64) -> Result<ureq::Response, Error> {
        let url = format!("{}/{STICK_FOLDER}/{name}", self.base);
        let mut ask = self.agent.get(&url);
        if offset > 0 {
            ask = ask.set("Range", &format!("bytes={offset}-"));
        }
        let reply = ask.call().map_err(|e| failed(name, e))?;
        match reply.status() {
            200 | 206 => Ok(reply),
            code => Err(Error::Io(format!("{name}: HTTP {code}"))),
        }
    }

    /// A small file whole, at most `max` bytes.
    fn small(&self, name: &str, max: u64) -> Result<Vec<u8>, Error> {
        let mut body = Vec::new();
        self.get(name, 0)?
            .into_reader()
            .take(max + 1)
            .read_to_end(&mut body)?;
        if body.len() as u64 > max {
            return Err(Error::BadManifest(format!("{name} too long")));
        }
        Ok(body)
    }

    fn manifest(&self, name: &str, trusted: &Path) -> Result<(Manifest, String), Error> {
        let body = self.small(name, MAX_MANIFEST)?;
        let sig = self.small(&format!("{name}.sig"), 4096)?;
        crate::sign::check(&body, &sig, trusted)
    }

    /// The signed packs of the server, and why others are none. `Err`: it cannot be asked now.
    pub fn packs(&self, trusted: &Path) -> Result<Listed, Error> {
        let list = self.small(LIST, 64 << 10)?;
        let list = String::from_utf8_lossy(&list).into_owned();
        let named = |n: &&str| n.strip_suffix(SUFFIX).is_some_and(plain_name);
        let (mut found, mut bad) = (Vec::new(), Vec::new());
        for name in list.lines().map(str::trim).filter(named).take(MAX_LISTED) {
            match self.manifest(name, trusted) {
                Ok((manifest, signer)) => found.push(Found {
                    dir: PathBuf::new(),
                    manifest,
                    signer,
                    server: Some(self.base.clone()),
                }),
                // a network that broke off is no bad pack: the whole look counts as not done
                Err(e @ Error::Io(_)) => return Err(e),
                Err(e) => bad.push((PathBuf::from(name), e)),
            }
        }
        Ok((found, bad))
    }

    /// Receives every missing part of `m`; a transfer that breaks off is continued where it
    /// was. It gives up after five tries in a row that brought nothing new.
    pub fn fetch(&self, m: &Manifest, store: &Store, prog: Progress) -> Result<(), Error> {
        let mut idle = 0;
        let mut left = store.remaining(m);
        loop {
            let error = match store.fetch(m, self, &mut *prog) {
                Ok(()) => return Ok(()),
                // `Missing` with bytes gained is a part that ended early, else it is not there
                Err(e @ (Error::Io(_) | Error::Missing(_))) => e,
                Err(e) => return Err(e),
            };
            let now = store.remaining(m);
            idle = if now < left { 0 } else { idle + 1 };
            left = now;
            let gone = idle > 0 && matches!(error, Error::Missing(_));
            if gone || idle >= TRIES {
                return Err(error);
            }
            std::thread::sleep(self.pause * (1 << idle.min(4)));
        }
    }
}

impl Source for Server {
    fn open(&self, sha256: &str, offset: u64) -> Result<Box<dyn Read>, Error> {
        if !is_sha256(sha256) {
            return Err(Error::Missing(sha256.to_owned()));
        }
        let reply = self.get(sha256, offset)?;
        let from = format!("bytes {offset}-");
        let continued = reply.status() == 206
            && reply
                .header("content-range")
                .is_some_and(|r| r.starts_with(&from));
        let whole = reply.status() == 200;
        let mut body = reply.into_reader();
        if offset > 0 && !continued {
            if !whole {
                return Err(Error::Io(format!("{sha256}: another range")));
            }
            // a server without `Range`: what is here already is read past
            let skipped = std::io::copy(&mut (&mut body).take(offset), &mut std::io::sink())?;
            if skipped != offset {
                return Err(Error::Missing(format!("{sha256} ended early")));
            }
        }
        Ok(Box::new(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_come_only_from_an_encrypted_address() {
        for good in ["https://ultar.example/store/v1", "http://127.0.0.1:8080"] {
            assert!(Server::new(good).is_some(), "{good}");
        }
        for bad in [
            "http://ultar.example",
            "http://127.0.0.1.evil.example",
            "https://",
            "https:///x",
            "https://a@b",
            "https://a?b",
            "file:///x",
            "",
        ] {
            assert!(Server::new(bad).is_none(), "{bad}");
        }
        let s = Server::new("https://ultar.example/store/v1/").unwrap();
        assert_eq!(s.host(), "ultar.example");
    }
}
