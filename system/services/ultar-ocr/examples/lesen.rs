//! Reads pictures with the models and says what it took (OFFEN-PLAN 5.7: time and memory, also on
//! a device – a static build runs in any shell of it):
//!
//! ```text
//! cargo build --release -p ultar-ocr --example lesen --target x86_64-unknown-linux-gnu
//! lesen /usr/lib/ultar/ocr picture.jpg [more.png …]      the lines, seconds and memory
//! lesen --zeichen /usr/lib/ultar/ocr picture.png          what each model named, with its place
//! lesen --schirm /usr/lib/ultar/ocr screen.png           as a picture of a screen: never turned
//! ```
//!
//! Last line: `LESEN: <pictures> Bilder, <lines> Zeilen, je Bild <s> s, Speicher bis <MB> MB`.

use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::messages::ocr::Coding;
use ultar_ocr::find::Finder;
use ultar_ocr::read::{self, Mark, Reader};
use ultar_ocr::{file, gaps, Engine, Picture, FIND_MODEL, LATIN_MODEL, READ_MODEL};

type Failed = Box<dyn std::error::Error>;

fn picture(path: &str) -> Result<Picture, Failed> {
    let coding = if path.ends_with(".png") {
        Coding::Png
    } else {
        Coding::Jpeg
    };
    file::decode(coding, &std::fs::read(path)?).ok_or_else(|| format!("{path}: no picture").into())
}

/// The most memory the process had so far, in MB.
fn memory() -> u64 {
    ultar_hal_linux::process::peak_memory().unwrap_or(0) / 1024
}

fn named(marks: &[Mark]) -> String {
    let one = |m: &Mark| format!("{}:{:.2}@{:.3}-{:.3}", m.text, m.sure, m.from, m.to);
    marks.iter().map(one).collect::<Vec<_>>().join(" ")
}

/// What each model names on every line.
fn marks(models: &Path, picture: &Picture) -> Result<(), Failed> {
    let mut finder = Finder::load(&models.join(FIND_MODEL), None)?;
    let reader = |(model, chars): (&str, &str), least| {
        Reader::load((&models.join(model), &models.join(chars)), None, least)
    };
    let mut arabic = reader(READ_MODEL, read::CLOSE)?;
    let mut latin = reader(LATIN_MODEL, read::WHOLE)?;
    let (strips, page) = finder.find(picture, false)?;
    println!("page {:.1} degrees", page.to_degrees());
    for s in strips {
        let turn = s.turn.to_degrees();
        println!("[{:.0},{:.0} {:.0}x{:.0} {turn:.1}]", s.x, s.y, s.w, s.h);
        let line = arabic.read(picture, s)?;
        println!("  ar {}", named(&line));
        println!("  la {}", named(&latin.read(picture, s)?));
        // what is cut out between its letters and read alone
        for gap in gaps::gaps(&line, picture, &s).into_iter().flatten() {
            let part = s.part(gap.cut.0, gap.cut.1);
            println!("  cut {:.3}-{:.3}", gap.cut.0, gap.cut.1);
            println!("    ar {}", named(&arabic.read(picture, part)?));
            println!("    la {}", named(&latin.read(picture, part)?));
        }
    }
    Ok(())
}

fn main() -> Result<(), Failed> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut asked = |word: &str| {
        let first = args.first().is_some_and(|a| a == word);
        first.then(|| args.remove(0)).is_some()
    };
    let (single, is_screen) = (asked("--zeichen"), asked("--schirm"));
    let [models, pictures @ ..] = args.as_slice() else {
        return Err("lesen [--zeichen] [--schirm] <models> <picture> ...".into());
    };
    let begun = Instant::now();
    let mut engine = Engine::load(Path::new(models))?;
    println!(
        "loaded in {:.2} s (NPU: {})",
        begun.elapsed().as_secs_f32(),
        engine.on_npu()
    );
    let (mut took, mut lines) = (Duration::ZERO, 0);
    for path in pictures {
        let picture = picture(path)?;
        if single {
            marks(Path::new(models), &picture)?;
        }
        let begun = Instant::now();
        let read = engine.recognize(&picture, is_screen)?;
        took += begun.elapsed();
        lines += read.len();
        println!(
            "{path}: {}x{}, {:.2} s",
            picture.w,
            picture.h,
            begun.elapsed().as_secs_f32()
        );
        for l in &read {
            println!(
                "  {:.2} {:5.1} {}",
                l.sure,
                l.strip.turn.to_degrees(),
                l.text
            );
        }
    }
    println!(
        "LESEN: {} Bilder, {lines} Zeilen, je Bild {:.2} s, Speicher bis {} MB",
        pictures.len(),
        took.as_secs_f32() / pictures.len().max(1) as f32,
        memory()
    );
    Ok(())
}
