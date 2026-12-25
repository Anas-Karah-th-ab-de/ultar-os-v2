//! The real models on a page drawn with the system's own text renderer. Needs the model files
//! (`ULTAR_OCR_MODELS=<dir>`); without them the test says so and passes.
#![allow(clippy::unwrap_used)]

use std::time::Instant;
use ultar_i18n::Lang;
use ultar_ocr::{Engine, Picture};
use ultar_ui::layout::{CrossAlign, Flex, Padding};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, Space, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::widgets::{Label, Text};
use ultar_ui::Size;

/// A page with these lines, as a picture.
fn page(lines: &[&str], theme: ThemeKind) -> Picture {
    // a screen at twice the density: text as large as on a scan or a photo
    let mut env = PaintEnv::new(Lang::En, theme);
    env.scale = 2.0;
    let mut ui = Ui::new(
        env,
        InputMode::Pointer,
        Size::new(900.0, 80.0 + 44.0 * lines.len() as f32),
        ultar_i18n::Translator::new(Lang::En),
    )
    .unwrap();
    ui.set_root_flex(
        Flex::column()
            .cross(CrossAlign::Start)
            .gap(Space::S16)
            .padding(Padding::all(Space::S24)),
    );
    let root = ui.root();
    for line in lines {
        ui.add(root, Text::new(Label::data(line))).unwrap();
    }
    let canvas = ultar_ui::snapshot::render(&mut ui).unwrap();
    let image = ultar_ui::snapshot::Image::from_canvas(&canvas);
    let rgb: Vec<u8> = image
        .rgba
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    Picture::new(image.width as usize, image.height as usize, rgb).unwrap()
}

/// How many characters must be changed, added or removed to turn `a` into `b`.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (last + usize::from(ca != cb))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            last = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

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
        let lines = engine.recognize(&picture).unwrap();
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
        // at most one character wrong in a line; in the mixed Arabic line with a number (a known
        // weakness of the small model: "2.0" becomes one Arabic digit) at most four – five on the
        // NPU, which computes in 16-bit floats and drops the space before that digit (13.12.)
        let mut wrong = 0;
        let weak = if engine.on_npu() { 5 } else { 4 };
        for (i, (got, want)) in read.iter().zip(wanted).enumerate() {
            let d = distance(got, want);
            let allowed = if i == 3 { weak } else { 1 };
            assert!(
                d <= allowed,
                "{theme:?}: {got:?} is not {want:?} ({d} wrong)"
            );
            wrong += d;
        }
        eprintln!("  characters wrong on the page: {wrong}");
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
    let mut file = Vec::new();
    {
        let mut e = png::Encoder::new(&mut file, picture.w as u32, picture.h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .unwrap()
            .write_image_data(&picture.rgb)
            .unwrap();
    }
    let service = ultar_ocr::OcrService::new(std::path::PathBuf::from(&dir));
    let call = Read {
        coding: Coding::Png,
        data: file,
    };
    let ReadOutcome::Lines(lines) = service.read_now(&call) else {
        panic!("the picture is read");
    };
    assert_eq!(plain(&lines), "Invoice 4711\nTotal 19,90");
    assert_eq!(table(&lines), "Invoice 4711\nTotal 19,90");
    assert!(lines[0].y < lines[1].y && lines[0].w > 100 && lines[0].sure > 80);
}
