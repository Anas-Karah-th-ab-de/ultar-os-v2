//! Pages drawn with the system's own text renderer, and what was read of them.
#![allow(dead_code)]

use ultar_i18n::Lang;
use ultar_ocr::Picture;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding};
use ultar_ui::paint::{PaintEnv, TextSpec};
use ultar_ui::text::Weight;
use ultar_ui::tokens::{InputMode, Space, ThemeKind, TypeSize};
use ultar_ui::ui::Ui;
use ultar_ui::widgets::{Icon, Label, Text};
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
    picture(&mut ui)
}

/// The window as a picture.
fn picture(ui: &mut Ui) -> Picture {
    let canvas = ultar_ui::snapshot::render(ui).unwrap();
    let image = ultar_ui::snapshot::Image::from_canvas(&canvas);
    let pixels = image.rgba.chunks_exact(4);
    let rgb = pixels.flat_map(|p| [p[0], p[1], p[2]]).collect();
    Picture::new(image.width as usize, image.height as usize, rgb).unwrap()
}

/// A screen of 1280 x 800 pixels with nothing but `text` in its middle, `size` pixels high.
pub fn clock(text: &str, size: f32, theme: ThemeKind) -> Picture {
    let mut env = PaintEnv::new(Lang::En, theme);
    let spec = TextSpec::new(TypeSize::S28).weight(Weight::Semibold);
    env.scale = size / TypeSize::S28.points();
    let screen = Size::new(1280.0 / env.scale, 800.0 / env.scale);
    let words = ultar_i18n::Translator::new(Lang::En);
    let mut ui = Ui::new(env, InputMode::Pointer, screen, words).unwrap();
    let middle = Flex::column().main(MainAlign::Center);
    ui.set_root_flex(middle.cross(CrossAlign::Center));
    let root = ui.root();
    let text = Text::new(Label::data(text)).spec(spec);
    ui.add(root, text).unwrap();
    picture(&mut ui)
}

/// A screen of 1920 x 1080 pixels with nothing but `text` and two signs along its upper edge.
pub fn bar(text: &str, theme: ThemeKind) -> Picture {
    let mut env = PaintEnv::new(Lang::En, theme);
    let spec = TextSpec::new(TypeSize::S13).weight(Weight::Medium);
    env.scale = 1.5;
    let screen = Size::new(1920.0 / env.scale, 1080.0 / env.scale);
    let words = ultar_i18n::Translator::new(Lang::En);
    let mut ui = Ui::new(env, InputMode::Pointer, screen, words).unwrap();
    let column = Flex::column().cross(CrossAlign::Stretch);
    ui.set_root_flex(column.padding(Padding::all(Space::S8)));
    let root = ui.root();
    let ends = Flex::row().main(MainAlign::SpaceBetween);
    let row = ui.add(root, ends.cross(CrossAlign::Center)).unwrap();
    let text = Text::new(Label::data(text)).spec(spec);
    ui.add(row, text).unwrap();
    let signs = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let signs = ui.add(row, signs).unwrap();
    for sign in [IconId::Wifi, IconId::Battery] {
        ui.add(signs, Icon::new(sign).small()).unwrap();
    }
    picture(&mut ui)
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
