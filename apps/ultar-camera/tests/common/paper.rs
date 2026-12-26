//! A sheet of paper with writing on it, how it lies before the camera, and a stand-in for the text
//! recognition that reads it.

use super::{root, show, window, Cameras, Lens};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::ocr::Read;
use ultar_camera::app::CameraApp;
use ultar_camera::frame::Frame;
use ultar_camera::scan::{Plane, Quad};
use ultar_camera::store::Places;
use ultar_i18n::{Lang, Translator};
use ultar_textscan::{Reader, TextError, TextLine};
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding};
use ultar_ui::paint::{PaintEnv, TextSpec};
use ultar_ui::tokens::{InputMode, Space, ThemeKind, TypeSize};
use ultar_ui::ui::Ui;
use ultar_ui::widgets::{Label, Text};
use ultar_ui::Size;

/// Width and height of the paper in its own pixels.
pub const PAPER: Size = Size { w: 420.0, h: 560.0 };

/// The writing and where it stands on the paper.
#[derive(Clone)]
pub struct Paper {
    pub frame: Frame,
    pub lines: Vec<TextLine>,
}

/// The rows of a receipt, each with its cells from the start of the row.
pub fn receipt(lang: Lang) -> Vec<Vec<&'static str>> {
    match lang {
        Lang::Ar => vec![
            vec!["مقهى الميناء"],
            vec!["شاي بالنعناع", "3.50"],
            vec!["قهوة", "4.20"],
            vec!["المجموع", "7.70"],
        ],
        Lang::De => vec![
            vec!["Café am Hafen"],
            vec!["Tee mit Milch", "3,50"],
            vec!["Kaffee", "4,20"],
            vec!["Summe", "7,70"],
        ],
        _ => vec![
            vec!["Harbour Café"],
            vec!["Tea with milk", "3.50"],
            vec!["Coffee", "4.20"],
            vec!["Total", "7.70"],
        ],
    }
}

impl Paper {
    /// Writes `rows` on a sheet.
    pub fn written(lang: Lang, rows: &[Vec<&str>]) -> Paper {
        let env = PaintEnv::new(lang, ThemeKind::Light);
        let mut ui = Ui::new(env, InputMode::Pointer, PAPER, Translator::empty(lang)).unwrap();
        let column = Flex::column().gap(Space::S32).cross(CrossAlign::Stretch);
        ui.set_root_flex(column.padding(Padding::all(Space::S32)));
        let top = ui.root();
        let mut nodes = Vec::new();
        for cells in rows {
            let row = Flex::row().main(MainAlign::SpaceBetween);
            let row = ui.add(top, row).unwrap();
            for cell in cells {
                let text = Text::new(Label::data(cell)).spec(TextSpec::new(TypeSize::S20));
                nodes.push((ui.add(row, text).unwrap(), *cell));
            }
        }
        ui.layout();
        let line = |(node, text): &(_, &str)| {
            let place = ui.rect(*node).unwrap();
            TextLine {
                text: (*text).to_owned(),
                x: place.x as u32,
                y: place.y as u32,
                w: place.w.ceil() as u32,
                h: place.h as u32,
                high: place.h as u32,
                sure: 95,
                ..TextLine::default()
            }
        };
        let lines = nodes.iter().map(line).collect();
        let canvas = ultar_ui::snapshot::render(&mut ui).unwrap();
        let image = ultar_ui::snapshot::Image::from_canvas(&canvas);
        let rgb = image.rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]);
        let frame = Frame::new(PAPER.w as u32, PAPER.h as u32, rgb.collect());
        Paper {
            frame: frame.unwrap(),
            lines,
        }
    }

    /// The paper on a dark table, its corners at `corners` of a picture `w` × `h`.
    pub fn before(&self, w: u32, h: u32, corners: [(f32, f32); 4]) -> Vec<u8> {
        let plane = Plane::of(&Quad(corners)).unwrap();
        let far = plane.under(corners[2]);
        let (px, py) = ((self.frame.w - 1) as f32, (self.frame.h - 1) as f32);
        let mut rgb = Vec::new();
        for i in 0..w * h {
            let (x, y) = plane.under(((i % w) as f32, (i / w) as f32));
            let (x, y) = (x / far.0 * px, y / far.1 * py);
            let on = (0.0..=px).contains(&x) && (0.0..=py).contains(&y);
            rgb.extend(match on {
                true => self.frame.at(x.round() as u32, y.round() as u32),
                false => [46, 34, 26],
            });
        }
        let frame = Frame::new(w, h, rgb).unwrap();
        frame.to_jpeg(92, false).unwrap()
    }

    /// Its lines on a page `w` pixels wide.
    pub fn read(&self, w: u32) -> Vec<TextLine> {
        let per = w as f32 / self.frame.w as f32;
        self.lines.iter().map(|l| l.clone().scaled(per)).collect()
    }
}

/// What the text recognition of these tests was given, and what it waits for.
pub struct Desk {
    pub seen: Arc<Mutex<Vec<Vec<u8>>>>,
    /// One word lets it read one picture.
    pub go: Sender<()>,
}

/// Reads what `lines` says in every picture, each when it is let.
pub fn reading(
    lines: impl Fn(&Frame) -> Vec<TextLine> + Send + Sync + 'static,
) -> (Arc<Reader>, Desk) {
    let seen: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let (go, wait): (Sender<()>, Receiver<()>) = channel();
    let (keep, wait) = (Arc::clone(&seen), Mutex::new(wait));
    let reader = move |asked: Read| {
        let page = Frame::from_jpeg(&asked.data).unwrap();
        keep.lock().unwrap().push(asked.data);
        match wait.lock().unwrap().recv() {
            Ok(()) => Ok(lines(&page)),
            Err(_) => Err(TextError::Failed),
        }
    };
    (Arc::new(reader), Desk { seen, go })
}

/// The document tab with `picture` before the camera.
pub fn document(
    name: &str,
    (lang, size): (Lang, Size),
    picture: Vec<u8>,
    reader: Arc<Reader>,
) -> (CameraApp, Lens, PathBuf) {
    let dir = root(name);
    let cameras = Cameras::new(1);
    let app = window(&cameras, Places::in_areas(&dir), lang, size);
    let mut app = app.with_text(reader);
    assert!(
        super::find(&mut app, "camera.text").is_none(),
        "only for documents"
    );
    super::choose(&mut app, "camera.mode", 2);
    let lens = cameras.lens(0);
    show(&mut app, &lens, picture);
    (app, lens, dir)
}

/// Looks at the window until `done`.
pub fn until(app: &mut CameraApp, done: impl Fn(&mut CameraApp) -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !done(app) {
        assert!(Instant::now() < end, "it comes: {:?}", app.notice());
        std::thread::sleep(Duration::from_millis(3));
        app.poll(Instant::now()).unwrap();
    }
}
