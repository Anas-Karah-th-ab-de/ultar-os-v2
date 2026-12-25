//! Pages drawn with the system's own text renderer, and what was read of them.
#![allow(dead_code)]

use ultar_i18n::Lang;
use ultar_ocr::Picture;
use ultar_ui::layout::{CrossAlign, Flex, Padding};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, Space, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::widgets::{Label, Text};
use ultar_ui::Size;

/// A page with these lines, as a picture.
pub fn page(lines: &[&str], theme: ThemeKind) -> Picture {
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
pub fn distance(a: &str, b: &str) -> usize {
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
