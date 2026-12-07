//! A stand-in for the log service (`ultar-logd`): a socket that takes the helper's records
//! and keeps them decoded, so a test sees the audit log (P6.8). It speaks the real wire
//! format (`ultar_service::log::wire`).

#![allow(dead_code)]

use std::io::Read;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_service::log::wire::{decode_body, FrameReader};
use ultar_service::log::{OwnedRecord, OwnedValue};

/// The socket and what came in.
pub struct LogSink {
    /// Where the helper writes (`--log-socket`).
    pub path: PathBuf,
    records: Arc<Mutex<Vec<OwnedRecord>>>,
}

impl LogSink {
    /// Listens at `dir/log.sock`.
    pub fn new(dir: &Path) -> Self {
        let path = dir.join("log.sock");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let records = Arc::new(Mutex::new(Vec::new()));
        let kept = records.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let kept = kept.clone();
                std::thread::spawn(move || {
                    let mut reader = FrameReader::new();
                    let mut buf = [0u8; 4096];
                    while let Ok(n) = stream.read(&mut buf) {
                        if n == 0 {
                            return;
                        }
                        let _ = reader.push(&buf[..n], |body| {
                            if let Ok(record) = decode_body(body) {
                                kept.lock().unwrap().push(record);
                            }
                        });
                    }
                });
            }
        });
        Self { path, records }
    }

    /// The socket path as an argument.
    pub fn arg(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    /// Every record so far.
    pub fn records(&self) -> Vec<OwnedRecord> {
        self.records.lock().unwrap().clone()
    }

    /// The records with `key`, waiting up to 10 s until there are at least `n`.
    pub fn wait_for(&self, key: &str, n: usize) -> Vec<OwnedRecord> {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let found: Vec<OwnedRecord> = self
                .records()
                .into_iter()
                .filter(|r| r.key == key)
                .collect();
            if found.len() >= n || Instant::now() > end {
                return found;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The word in field `name`.
pub fn word<'a>(record: &'a OwnedRecord, name: &str) -> Option<&'a str> {
    record
        .fields
        .iter()
        .find(|(n, _)| n == name)
        .and_then(|(_, v)| match v {
            OwnedValue::Word(w) => Some(w.as_str()),
            _ => None,
        })
}

/// The flag in field `name`.
pub fn flag(record: &OwnedRecord, name: &str) -> Option<bool> {
    record
        .fields
        .iter()
        .find(|(n, _)| n == name)
        .and_then(|(_, v)| match v {
            OwnedValue::Flag(f) => Some(*f),
            _ => None,
        })
}
