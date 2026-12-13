//! # ultar-ocr - text in pictures
//!
//! Finds the lines of text in a picture and reads them, on the device and without a network.
//! Two models do the work (PP-OCRv5, Apache-2.0, run in `tract`): one marks where text is
//! ([`find`]), one reads a line ([`read`]). Arabic lines come out in reading order. Where the
//! device has an NPU and the translated models are there, both run on it ([`npu`]).
//!
//! The service `ultar-ocrd` ([`service`]) offers this on the bus as `ocr.read`: a picture file
//! comes in, its lines go out. The models are loaded at the first request and stay loaded;
//! reading runs beside the bus loop, one picture at a time. Nothing of the pictures or their
//! text is stored or logged.
//!
//! ```text
//! let engine = Engine::load(Path::new("/usr/lib/ultar/ocr"))?;
//! for line in engine.recognize(&picture)? { println!("{}", line.text); }
//! ```

#![forbid(unsafe_code)]

pub mod file;
pub mod find;
pub mod npu;
pub mod picture;
pub mod read;
pub mod service;

pub use picture::{Picture, Rect};
pub use service::OcrService;

use std::path::Path;
use tract_onnx::prelude::TractResult;

/// File of the model that finds the lines.
pub const FIND_MODEL: &str = "find.onnx";
/// File of the model that reads Arabic and Latin lines, and its characters.
pub const READ_MODEL: (&str, &str) = ("read-ar.onnx", "read-ar.txt");
/// File of the model for Latin lines only (optional: better with ß, accents and the like).
pub const LATIN_MODEL: (&str, &str) = ("read-la.onnx", "read-la.txt");

/// One line of text found in a picture.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    /// The text in reading order.
    pub text: String,
    /// Where the line is in the picture.
    pub rect: Rect,
    /// How sure the reading is (0..=1, mean over the characters).
    pub sure: f32,
}

/// The loaded models.
pub struct Engine {
    finder: find::Finder,
    reader: read::Reader,
    latin: Option<read::Reader>,
}

/// Readings less sure than this are left out (noise that looked like text).
pub const MIN_SURE: f32 = 0.5;

/// The Latin model's reading is taken unless it is this much less sure than the other's.
const LATIN_BONUS: f32 = 0.05;

impl Engine {
    /// Loads the models from `dir`.
    pub fn load(dir: &Path) -> TractResult<Engine> {
        let npu = npu::open();
        let npu = npu.as_ref();
        Ok(Engine {
            finder: find::Finder::load(&dir.join(FIND_MODEL), npu)?,
            reader: read::Reader::load(&dir.join(READ_MODEL.0), &dir.join(READ_MODEL.1), npu)?,
            latin: read::Reader::load(&dir.join(LATIN_MODEL.0), &dir.join(LATIN_MODEL.1), npu).ok(),
        })
    }

    /// Whether the models run on the NPU (finding lines; reading follows per width).
    pub fn on_npu(&self) -> bool {
        self.finder.on_npu()
    }

    /// The lines of text of `picture`, from the top down.
    pub fn recognize(&mut self, picture: &Picture) -> TractResult<Vec<Line>> {
        let mut lines = Vec::new();
        for rect in self.finder.find(picture)? {
            let (mut text, mut sure) = self.reader.read(picture, rect)?;
            // a line without Arabic letters is read again by the model that knows Latin best
            if let (false, Some(latin)) = (text.chars().any(read::arabic), self.latin.as_mut()) {
                let (again, as_sure) = latin.read(picture, rect)?;
                if as_sure >= sure - LATIN_BONUS {
                    (text, sure) = (again, as_sure);
                }
            }
            if sure >= MIN_SURE && !text.trim().is_empty() {
                lines.push(Line { text, rect, sure });
            }
        }
        Ok(lines)
    }
}
