//! A picture behind the tree (`Ui::set_background_picture`, the person's own desktop
//! background, OFFEN-PLAN 9.12): it shows wherever nothing stands on it, also after a part was
//! painted again, and the names of the icons on it stay readable whatever it shows.

mod common;

use std::rc::Rc;
use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::event::Event;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::{Brick, BrickKind, Label};
use ultar_ui::{Lang, Point, Size};

const SIZE: Size = Size { w: 200.0, h: 160.0 };

fn desk(theme: ThemeKind, picture: Option<[u8; 3]>) -> (Ui, NodeId) {
    let mut ui = common::ui(Lang::En, theme, SIZE);
    ui.set_root_flex(Flex::column().cross(CrossAlign::Start));
    let kind = BrickKind::DeskIcon {
        icon: IconId::Folder,
        side: 48,
        selected: false,
    };
    let icon = Brick::new(kind, Label::data("Holidays"));
    let icon = ui.add(ui.root(), icon).unwrap();
    let pixels = (SIZE.w * SIZE.h) as usize;
    let canvas = picture.map(|[r, g, b]| {
        let data = [b, g, r, 0xFF].repeat(pixels);
        Rc::new(Canvas::from_bgrx(SIZE.w as u32, SIZE.h as u32, data).unwrap())
    });
    ui.set_background_picture(canvas);
    (ui, icon)
}

fn at(canvas: &Canvas, x: f32, y: f32) -> [u8; 3] {
    let p = canvas.pixel(x as i32, y as i32).unwrap();
    [p.r, p.g, p.b]
}

/// How light a colour is (WCAG 2.1).
fn light(c: [u8; 3]) -> f32 {
    let part = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(c[0]) + 0.7152 * part(c[1]) + 0.0722 * part(c[2])
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn names_are_readable_on_every_picture() {
    let pictures = [[255, 255, 255], [0, 0, 0], [212, 167, 44], [128, 128, 128]];
    for theme in [ThemeKind::Dark, ThemeKind::Light] {
        for picture in pictures {
            let (mut ui, icon) = desk(theme, Some(picture));
            let mut canvas = Canvas::new(200, 160, PixelFormat::Bgrx8).unwrap();
            ui.paint(&mut canvas);
            assert_eq!(at(&canvas, 199.0, 159.0), picture, "the picture itself");
            let r = ui.rect(icon).unwrap();
            // the name stands below the tile (8 + 48 + 8); its row of pixels with most ink
            let name: Vec<[u8; 3]> = (r.y as i32 + 64..r.bottom() as i32)
                .flat_map(|y| (r.x as i32..r.right() as i32).map(move |x| (x, y)))
                .map(|(x, y)| at(&canvas, x as f32, y as f32))
                .collect();
            // what is neither the picture nor a mixture: the ground of the name is what
            // occurs most, the text what differs most from it
            let mut grounds: Vec<([u8; 3], usize)> = Vec::new();
            for c in name.iter().filter(|c| **c != picture) {
                match grounds.iter_mut().find(|(g, _)| g == c) {
                    Some((_, n)) => *n += 1,
                    None => grounds.push((*c, 1)),
                }
            }
            let ground = grounds.iter().max_by_key(|(_, n)| *n).unwrap().0;
            let text = name
                .iter()
                .map(|c| contrast(*c, ground))
                .fold(1.0, f32::max);
            assert!(text >= 7.0, "{theme:?} on {picture:?}: {text}");
        }
    }
}

#[test]
fn a_part_painted_again_shows_the_picture_and_without_one_nothing_changes() {
    let red = [180, 20, 20];
    let (mut ui, icon) = desk(ThemeKind::Dark, Some(red));
    let mut canvas = Canvas::new(200, 160, PixelFormat::Bgrx8).unwrap();
    ui.paint(&mut canvas);
    let r = ui.rect(icon).unwrap();
    let corner = (r.x + 6.0, r.y + 6.0);
    assert_eq!(at(&canvas, corner.0, corner.1), red);
    // hovered: the cell is filled; left again: the picture is back in it
    ui.handle(Event::PointerMove {
        pos: Point::new(r.x + 20.0, r.y + 20.0),
    });
    ui.paint(&mut canvas);
    assert_ne!(at(&canvas, corner.0, corner.1), red);
    ui.handle(Event::PointerMove {
        pos: Point::new(199.0, 159.0),
    });
    ui.paint(&mut canvas);
    assert_eq!(at(&canvas, corner.0, corner.1), red);
    // no picture: the name has no ground of its own
    let (mut ui, _) = desk(ThemeKind::Dark, None);
    let mut plain = Canvas::new(200, 160, PixelFormat::Bgrx8).unwrap();
    ui.paint(&mut plain);
    let ground = at(&plain, 199.0, 159.0);
    assert_eq!(at(&plain, r.x + r.w / 2.0, r.y + 63.0), ground);
    ui.set_background_picture(None);
    ui.paint(&mut plain);
    assert_eq!(at(&plain, 199.0, 159.0), ground);
}
