//! The bus side of the text recognition service.

use crate::file;
use crate::{Engine, Line};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::ocr::{Read, ReadOutcome, ReadReply, TextLine, MAX_PICTURE, SERVICE};
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent};
use ultar_service::log::{Level, Record};
use ultar_svckit::serve::Done;
use ultar_svckit::{Bus, Service};

/// The models: not asked for yet, loaded, or not on this device.
enum Models {
    Unloaded,
    Loaded(Box<Engine>),
    Missing,
}

/// The text recognition service.
pub struct OcrService {
    dir: PathBuf,
    /// Held by the one reading that runs.
    models: Arc<Mutex<Models>>,
}

/// A line as the bus carries it; `size`: that of the picture.
pub fn line(l: &Line, size: (usize, usize)) -> TextLine {
    let place = l.strip.bounds(size.0 as f32, size.1 as f32);
    let degrees = l.strip.turn.to_degrees().rem_euclid(360.0);
    let blanks = l.text.chars().take_while(|c| c.is_whitespace()).count();
    let text = l.text.trim().to_owned();
    let places = l.places.iter().skip(blanks).take(text.chars().count());
    let share = |v: &f32| (v.clamp(0.0, 1.0) * f32::from(u16::MAX)).round() as u16;
    TextLine {
        places: places.map(share).collect(),
        text,
        x: place.x as u32,
        y: place.y as u32,
        w: place.w as u32,
        h: place.h as u32,
        sure: (l.sure.clamp(0.0, 1.0) * 100.0).round() as u8,
        turn: (degrees * 10.0).round() as u16 % 3600,
        high: l.strip.h.round() as u32,
    }
}

/// Reads one picture with the models of `dir` (loaded on first use into `models`).
fn read(dir: &std::path::Path, models: &mut Models, call: &Read) -> ReadOutcome {
    if call.data.len() > MAX_PICTURE {
        return ReadOutcome::TooLarge;
    }
    let Some(picture) = file::decode(call.coding, &call.data) else {
        return ReadOutcome::BadPicture;
    };
    if matches!(models, Models::Unloaded) {
        *models = match Engine::load(dir) {
            Ok(engine) => Models::Loaded(Box::new(engine)),
            Err(_) => Models::Missing,
        };
    }
    match models {
        Models::Loaded(engine) => match engine.recognize(&picture, call.screen) {
            Ok(lines) => {
                let size = (picture.w, picture.h);
                ReadOutcome::Lines(lines.iter().map(|l| line(l, size)).collect())
            }
            Err(_) => ReadOutcome::BadPicture,
        },
        _ => ReadOutcome::NoModels,
    }
}

impl OcrService {
    /// The models are read from `dir`.
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            models: Arc::new(Mutex::new(Models::Unloaded)),
        }
    }

    /// Reads a picture on the calling thread (the service does the same beside its loop).
    pub fn read_now(&self, call: &Read) -> ReadOutcome {
        match self.models.try_lock() {
            Ok(mut models) => read(&self.dir, &mut models, call),
            Err(_) => ReadOutcome::Busy,
        }
    }

    fn read(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Ok(call) = request.decode::<Read>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let (dir, models) = (self.dir.clone(), self.models.clone());
        // reading takes about a second: beside the loop, one picture at a time
        let slot: Arc<Mutex<Option<IncomingRequest>>> = Arc::new(Mutex::new(Some(request)));
        let answer = slot.clone();
        let started = bus.later(move |_| {
            let outcome = match models.try_lock() {
                Ok(mut models) => read(&dir, &mut models, &call),
                Err(_) => ReadOutcome::Busy,
            };
            let missing = outcome == ReadOutcome::NoModels;
            if let Some(request) = answer.lock().ok().and_then(|mut s| s.take()) {
                let _ = request.reply(&ReadReply { outcome });
            }
            Box::new(move |_: &mut Self, bus: &Bus<'_, Self>| {
                if missing {
                    bus.log(Record::new(Level::Warn, "ocrd.no_models"));
                }
            }) as Done<Self>
        });
        if !started {
            if let Some(request) = slot.lock().ok().and_then(|mut s| s.take()) {
                let outcome = ReadOutcome::Busy;
                let _ = request.reply(&ReadReply { outcome });
            }
        }
    }
}

impl Service for OcrService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.method() == Read::METHOD {
            self.read(request, bus);
        } else {
            let _ = request.fail(ErrorCode::UnknownMethod);
        }
    }

    fn event(&mut self, _event: RawEvent, _bus: &Bus<'_, Self>) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::ocr::Coding;

    #[test]
    fn pictures_are_checked_before_the_models_are_asked() {
        let service = OcrService::new(PathBuf::from("/nonexistent/ocr"));
        let big = Read {
            coding: Coding::Png,
            data: vec![0; MAX_PICTURE + 1],
            screen: false,
        };
        assert_eq!(service.read_now(&big), ReadOutcome::TooLarge);
        let rubbish = Read {
            coding: Coding::Jpeg,
            data: vec![1, 2, 3],
            screen: false,
        };
        assert_eq!(service.read_now(&rubbish), ReadOutcome::BadPicture);
    }

    #[test]
    fn a_device_without_models_says_so() {
        let mut png_file = Vec::new();
        {
            let mut e = png::Encoder::new(&mut png_file, 2, 2);
            e.set_color(png::ColorType::Grayscale);
            e.set_depth(png::BitDepth::Eight);
            let written = e
                .write_header()
                .and_then(|mut w| w.write_image_data(&[0; 4]));
            assert!(written.is_ok());
        }
        let service = OcrService::new(PathBuf::from("/nonexistent/ocr"));
        let call = Read {
            coding: Coding::Png,
            data: png_file,
            screen: true,
        };
        assert_eq!(service.read_now(&call), ReadOutcome::NoModels);
        assert_eq!(service.read_now(&call), ReadOutcome::NoModels, "asked once");
    }
}
