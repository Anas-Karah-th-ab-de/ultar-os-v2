//! The real models on a page drawn with the system's own text renderer. Needs the model files
//! (`ULTAR_OCR_MODELS=<dir>`); without them the test says so and passes.
#![allow(clippy::unwrap_used)]

mod common;

use common::{distance, page};
use std::time::Instant;
use ultar_ocr::{Engine, Picture};
use ultar_ui::tokens::ThemeKind;

#[test]
fn a_page_with_latin_and_arabic_lines_is_read() {
    let Some(dir) = std::env::var_os("ULTAR_OCR_MODELS") else {
        eprintln!("ULTAR_OCR_MODELS not set: the models are not tested");
        return;
    };
    let t0 = Instant::now();
    let mut engine = Engine::load(std::path::Path::new(&dir)).unwrap();
    eprintln!("load: {:?} (NPU: {})", t0.elapsed(), engine.on_npu());
    let wanted = [
        "Ultar OS 2.0 runs on your own hardware",
        "Rechnung Nr. 4711 vom 02.12.2026",
        "مرحبا بكم في نظام التشغيل",
        "الإصدار 2.0 متوفر الآن",
        "Größe: 42 MB, Preis 19,90 €",
    ];
    for theme in [ThemeKind::Light, ThemeKind::Dark] {
        let picture = page(&wanted, theme);
        let t1 = Instant::now();
        let lines = engine.recognize(&picture, false).unwrap();
        eprintln!(
            "recognize {theme:?} ({}x{}): {:?}",
            picture.w,
            picture.h,
            t1.elapsed()
        );
        for l in &lines {
            eprintln!(
                "  {:.2} [{:.0},{:.0} {:.0}x{:.0}] {}",
                l.sure, l.strip.x, l.strip.y, l.strip.w, l.strip.h, l.text
            );
        }
        let read: Vec<&str> = lines.iter().map(|l| l.text.trim()).collect();
        assert_eq!(read.len(), wanted.len(), "{theme:?}: every line is found");
        // at most one character wrong in a line; on the NPU, which computes in 16-bit floats, up to
        // five in the mixed Arabic line (13.12.)
        let mut wrong = 0;
        let mixed = if engine.on_npu() { 5 } else { 1 };
        for (i, (got, want)) in read.iter().zip(wanted).enumerate() {
            let d = distance(got, want);
            let allowed = if i == 3 { mixed } else { 1 };
            assert!(
                d <= allowed,
                "{theme:?}: {got:?} is not {want:?} ({d} wrong)"
            );
            wrong += d;
        }
        eprintln!("  characters wrong on the page: {wrong}");
    }
}

/// `p` turned by `degrees`, clockwise, on the ground it has at its edge.
fn turned(p: &Picture, degrees: f32) -> Picture {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (w, h) = (p.w as f32, p.h as f32);
    let nw = (w * cos.abs() + h * sin.abs()).round() as usize;
    let nh = (w * sin.abs() + h * cos.abs()).round() as usize;
    let ground = p.sample(1.0, 1.0);
    let rgb = (0..nw * nh).flat_map(|i| {
        let x = (i % nw) as f32 + 0.5 - nw as f32 / 2.0;
        let y = (i / nw) as f32 + 0.5 - nh as f32 / 2.0;
        // where this place was before
        let (px, py) = (x * cos + y * sin + w / 2.0, y * cos - x * sin + h / 2.0);
        let inside = (0.0..w).contains(&px) && (0.0..h).contains(&py);
        let colour = match inside {
            true => p.sample(px - 0.5, py - 0.5),
            false => ground,
        };
        colour.map(|v| v.round() as u8)
    });
    Picture::new(nw, nh, rgb.collect()).unwrap()
}

/// Around a number in groups: shown from the left as one, whatever the line (LRI, PDI).
const GROUP: [char; 2] = ['\u{2066}', '\u{2069}'];

/// `picture` as a PNG file.
fn png_file(picture: &Picture) -> Vec<u8> {
    let mut file = Vec::new();
    let mut e = png::Encoder::new(&mut file, picture.w as u32, picture.h as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let mut writer = e.write_header().unwrap();
    writer.write_image_data(&picture.rgb).unwrap();
    drop(writer);
    file
}

/// Reads `picture` and says how many characters of every wanted line are wrong. With
/// `ULTAR_OCR_PAGES=<dir>` the pictures are kept there (to be looked at, and for the example
/// `lesen --zeichen`).
fn wrong(engine: &mut Engine, picture: &Picture, wanted: &[&str], what: &str) -> Vec<usize> {
    let wanted: Vec<String> = wanted.iter().map(|w| w.replace(GROUP, "")).collect();
    if let Some(dir) = std::env::var_os("ULTAR_OCR_PAGES") {
        let name = format!("{}.png", what.replace([' ', ',', '.'], "-"));
        std::fs::write(std::path::Path::new(&dir).join(name), png_file(picture)).unwrap();
    }
    let t = Instant::now();
    let lines = engine.recognize(picture, false).unwrap();
    eprintln!("{what} ({}x{}): {:?}", picture.w, picture.h, t.elapsed());
    let said = |i: usize| lines.get(i).map_or("", |l| l.text.trim());
    let wrong: Vec<usize> = (0..wanted.len())
        .map(|i| distance(said(i), &wanted[i]))
        .collect();
    for (i, d) in wrong.iter().enumerate() {
        let (sure, turn) = lines
            .get(i)
            .map_or((0.0, 0.0), |l| (l.sure, l.strip.turn.to_degrees()));
        eprintln!("  {d} wrong, {sure:.2}, {turn:.1} degrees: {}", said(i));
    }
    assert_eq!(
        lines.len(),
        wanted.len(),
        "{what}: every line is found, once"
    );
    wrong
}

#[test]
fn a_page_is_read_however_it_lies() {
    let Some(dir) = std::env::var_os("ULTAR_OCR_MODELS") else {
        eprintln!("ULTAR_OCR_MODELS not set: the models are not tested");
        return;
    };
    let mut engine = Engine::load(std::path::Path::new(&dir)).unwrap();
    let wanted = [
        "Ultar OS 2.0 runs on your own hardware",
        "Rechnung Nr. 4711 vom 02.12.2026",
        "مرحبا بكم في نظام التشغيل",
        "الإصدار 2.0 متوفر الآن",
        "Größe: 42 MB, Preis 19,90 €",
    ];
    let level = page(&wanted, ThemeKind::Light);
    for degrees in [3.0f32, -8.0, 20.0, -35.0, 90.0, 180.0, 270.0] {
        let what = format!("turned by {degrees}");
        let wrong = wrong(&mut engine, &turned(&level, degrees), &wanted, &what);
        assert!(wrong.iter().all(|d| *d <= 2), "{what}: {wrong:?}");
    }
}

#[test]
fn capitals_of_latin_lines_stay_capitals() {
    let Some(dir) = std::env::var_os("ULTAR_OCR_MODELS") else {
        eprintln!("ULTAR_OCR_MODELS not set: the models are not tested");
        return;
    };
    let mut engine = Engine::load(std::path::Path::new(&dir)).unwrap();
    let wanted = [
        "Ultar OS 2.0 runs on your own hardware",
        "SOS an alle Stationen",
        "Die WHO und die UNO",
        "Version V2, Cola Zero, Oslo",
        "macOS, iOS und Ultar OS",
    ];
    // (cut out too close to its letters an "S" is read as an "s")
    let picture = page(&wanted, ThemeKind::Light);
    let wrong = wrong(&mut engine, &picture, &wanted, "capitals");
    assert!(wrong.iter().all(|d| *d == 0), "{wrong:?}");
}

#[test]
fn numbers_in_arabic_lines_are_read_as_they_stand() {
    let Some(dir) = std::env::var_os("ULTAR_OCR_MODELS") else {
        eprintln!("ULTAR_OCR_MODELS not set: the models are not tested");
        return;
    };
    let mut engine = Engine::load(std::path::Path::new(&dir)).unwrap();
    let mut found = Vec::new();
    for (page_of, wanted) in [
        [
            "الفاتورة رقم 4711 بتاريخ 02.12.2026",
            "المبلغ: 19,90 €",
            "الهاتف \u{2066}0151 2345678\u{2069}",
            "الساعة 14:30 في الغرفة 7",
        ],
        [
            "العدد ٢٠٢٦ في القائمة",
            "الخصم ١٥٪ حتى الغد",
            "الوزن ٣٫٥ كيلو",
            "الصفحة ٤٢ من ٩٠",
        ],
        // (a line that runs from the right, with Latin words in it)
        [
            "\u{2067}منفذ USB 3.0 سريع\u{2069}",
            "\u{2067}نظام Ultar OS 2.0 جاهز\u{2069}",
            "\u{2067}ورق A4 أبيض\u{2069}",
            "\u{2067}فيلم HDR 10 جديد\u{2069}",
        ],
    ]
    .iter()
    .enumerate()
    {
        for theme in [ThemeKind::Light, ThemeKind::Dark] {
            let what = format!("numbers {page_of}, {theme:?}");
            let wrong = wrong(&mut engine, &page(wanted, theme), wanted, &what);
            found.push((what, wrong));
        }
    }
    // (every page is read before one is judged: the output shows all of them)
    for (what, wrong) in found {
        assert!(wrong.iter().all(|d| *d <= 1), "{what}: {wrong:?}");
    }
}

#[test]
fn the_service_reads_a_screen_file_and_gives_text_and_a_table() {
    use ultar_bus::messages::ocr::{plain, table, Coding, Read, ReadOutcome};
    let Some(dir) = std::env::var_os("ULTAR_OCR_MODELS") else {
        eprintln!("ULTAR_OCR_MODELS not set: the models are not tested");
        return;
    };
    let picture = page(&["Invoice 4711", "Total 19,90"], ThemeKind::Light);
    let service = ultar_ocr::OcrService::new(std::path::PathBuf::from(&dir));
    let call = Read {
        coding: Coding::Png,
        data: png_file(&picture),
        screen: false,
    };
    let ReadOutcome::Lines(lines) = service.read_now(&call) else {
        panic!("the picture is read");
    };
    assert_eq!(plain(&lines), "Invoice 4711\nTotal 19,90");
    assert_eq!(table(&lines), "Invoice 4711\nTotal 19,90");
    assert!(lines[0].y < lines[1].y && lines[0].w > 100 && lines[0].sure > 80);
}

/// A screen with almost nothing on it: a clock, a sign, the charge. It was taken for a page that
/// lies upside down (`13:57` became `LS:EL`), as the picture of the screen as well as in a file:
/// the signs beside the clock are poor letters, and the other way round the clock is read surely.
#[test]
fn a_nearly_empty_screen_is_not_turned_round() {
    let Some(dir) = std::env::var_os("ULTAR_OCR_MODELS") else {
        eprintln!("ULTAR_OCR_MODELS not set: the models are not tested");
        return;
    };
    let mut engine = Engine::load(std::path::Path::new(&dir)).unwrap();
    let mut wrong = Vec::new();
    for size in [28.0, 48.0, 96.0, 160.0] {
        for theme in [ThemeKind::Light, ThemeKind::Dark] {
            for text in ["13:57", "10:01", "09:16", "87 %", "15:51"] {
                let picture = common::clock(text, size, theme);
                for screen in [true, false] {
                    let lines = engine.recognize(&picture, screen).unwrap();
                    let said: Vec<_> = lines.iter().map(|l| l.text.trim()).collect();
                    let round = lines.iter().any(|l| l.strip.turn.cos() < 0.9);
                    if round || said != [text] {
                        wrong.push((size, theme, text, screen, format!("{said:?} {round}")));
                    }
                }
            }
        }
    }
    let turned = wrong.iter().filter(|w| w.4.ends_with("true")).count();
    eprintln!("{} of 80 read otherwise: {wrong:#?}", wrong.len());
    assert_eq!(turned, 0, "{wrong:#?}");
    for theme in [ThemeKind::Light, ThemeKind::Dark] {
        for text in ["13:57", "10:01", "15:51"] {
            let picture = common::bar(text, theme);
            for screen in [true, false] {
                let lines = engine.recognize(&picture, screen).unwrap();
                let said: Vec<_> = lines.iter().map(|l| l.text.trim()).collect();
                let upright = lines.iter().all(|l| l.strip.turn.cos() > 0.9);
                assert!(
                    upright && said.contains(&text),
                    "{text} {theme:?}: {said:?}"
                );
            }
        }
    }
}
