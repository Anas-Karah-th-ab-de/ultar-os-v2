//! The way to the text recognition service.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::ocr::{Coding, Read, ReadOutcome, TextLine};
use ultar_bus::{BusError, Client, ClientOptions};

/// How long one reading may take (the models are loaded at the first request).
const WAIT: Duration = Duration::from_secs(55);

/// Why the text could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextError {
    /// The service is not there (or the app may not call it).
    NoService,
    /// The device has no recognition models.
    NoModels,
    /// Other pictures are being read.
    Busy,
    /// The picture could not be sent or read.
    Failed,
}

impl TextError {
    /// The message key of the reason.
    pub fn key(self) -> &'static str {
        match self {
            TextError::NoService => "textscan.error.service",
            TextError::NoModels => "textscan.error.models",
            TextError::Busy => "textscan.error.busy",
            TextError::Failed => "textscan.error.failed",
        }
    }
}

/// Reads the text of a JPEG file (the call on the bus; a test's stand-in).
pub type Reader = dyn Fn(Vec<u8>) -> Result<Vec<TextLine>, TextError> + Send + Sync;

/// The service on the bus at `bus`, called as `app`. Each reading opens its own connection: it runs
/// on the reading's thread and is rare.
pub fn bus_reader(bus: PathBuf, app: &'static str) -> Arc<Reader> {
    Arc::new(move |data: Vec<u8>| {
        let options = ClientOptions::named(app);
        let client = Client::connect(&bus, options).map_err(|_| TextError::NoService)?;
        let ask = Read {
            coding: Coding::Jpeg,
            data,
        };
        let reply = client.call(&ask, WAIT).map_err(|e| match e {
            BusError::Remote(_) => TextError::NoService,
            _ => TextError::Failed,
        })?;
        match reply.outcome {
            ReadOutcome::Lines(lines) => Ok(lines),
            ReadOutcome::NoModels => Err(TextError::NoModels),
            ReadOutcome::Busy => Err(TextError::Busy),
            ReadOutcome::BadPicture | ReadOutcome::TooLarge => Err(TextError::Failed),
        }
    })
}
