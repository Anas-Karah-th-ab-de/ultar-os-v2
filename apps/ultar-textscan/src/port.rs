//! The way to the text recognition service.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::ocr::{Coding, Read, ReadOutcome, TextLine};
use ultar_bus::{BusError, Client, ClientOptions};

/// How long one reading may take (the models are loaded at the first request).
const WAIT: Duration = Duration::from_secs(55);
/// The service reads one picture at a time and sends the others away: after so long it is asked
/// again, and for so long.
const TURN: Duration = Duration::from_millis(250);
const PATIENCE: Duration = Duration::from_secs(20);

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
        let ask = Read {
            coding: Coding::Jpeg,
            data,
        };
        in_turn(PATIENCE, || read(&bus, app, &ask))
    })
}

type Answer = Result<Vec<TextLine>, TextError>;

fn read(bus: &Path, app: &'static str, ask: &Read) -> Answer {
    let options = ClientOptions::named(app);
    let client = Client::connect(bus, options).map_err(|_| TextError::NoService)?;
    let reply = client.call(ask, WAIT).map_err(|e| match e {
        BusError::Remote(_) => TextError::NoService,
        _ => TextError::Failed,
    })?;
    match reply.outcome {
        ReadOutcome::Lines(lines) => Ok(lines),
        ReadOutcome::NoModels => Err(TextError::NoModels),
        ReadOutcome::Busy => Err(TextError::Busy),
        ReadOutcome::BadPicture | ReadOutcome::TooLarge => Err(TextError::Failed),
    }
}

/// Asks until it is this picture's turn, at most `patience` long.
fn in_turn(patience: Duration, mut ask: impl FnMut() -> Answer) -> Answer {
    let end = Instant::now() + patience;
    loop {
        match ask() {
            Err(TextError::Busy) if Instant::now() < end => std::thread::sleep(TURN),
            answer => return answer,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_waits_for_its_turn() {
        let mut asked = 0;
        let read = in_turn(Duration::from_secs(20), || {
            asked += 1;
            match asked {
                1 | 2 => Err(TextError::Busy),
                _ => Ok(Vec::new()),
            }
        });
        assert_eq!((read, asked), (Ok(Vec::new()), 3));
        // not forever, and nothing else is asked again
        let read = in_turn(Duration::ZERO, || Err(TextError::Busy));
        assert_eq!(read, Err(TextError::Busy));
        let mut asked = 0;
        let read = in_turn(PATIENCE, || {
            asked += 1;
            Err(TextError::NoModels)
        });
        assert_eq!((read, asked), (Err(TextError::NoModels), 1));
    }
}
