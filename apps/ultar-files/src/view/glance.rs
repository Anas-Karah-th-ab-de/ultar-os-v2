//! The body of the quick look (Space): the picture fitted into the dialog, the start of a
//! text in a scrolling box, what an archive or folder holds, else the item's facts.

use crate::glance::{Glance, Shot};
use ultar_ui::canvas::Canvas;
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Label, PixelArea, Scroll, Text};

/// Widest picture in the dialog (points: the dialog's width less its padding).
const WIDE: f32 = 9.0 * Space::S48.points();
/// Height of a line of body text (points).
const LINE: f32 = 20.0;
/// Highest picture or text box (points).
const HIGH: f32 = 7.0 * Space::S48.points();

/// Adds the look to `dialog`; `facts` adds the item's facts (kind, size, date) – shown below a
/// folder's count and for anything that cannot be shown otherwise.
pub fn body(
    ui: &mut Ui,
    dialog: NodeId,
    look: &Glance,
    facts: impl FnOnce(&mut Ui) -> Result<(), UiError>,
) -> Result<(), UiError> {
    match look {
        Glance::Picture(shot) => picture(ui, dialog, shot),
        Glance::Text { text, more } => {
            // as high as the lines, at most HIGH (then it scrolls)
            let lines = text.lines().count().max(1) as f32;
            let high = (lines * LINE + Space::S8.points()).min(HIGH);
            let scroll = ui.add_sized(dialog, Scroll::new(), Sizing::AUTO.with_height(high))?;
            ui.add(scroll, Text::new(Label::data(text)))?;
            if *more {
                muted(ui, dialog, Label::key("files.glance.more"))?;
            }
            Ok(())
        }
        Glance::Archive(listing) => super::dialogs::contents(ui, None, dialog, listing),
        Glance::Folder { folders, files } => {
            let count = Label::key_count("files.glance.folders", "count", *folders as i64);
            muted(ui, dialog, count)?;
            let count = Label::key_count("files.glance.files", "count", *files as i64);
            muted(ui, dialog, count)?;
            facts(ui)
        }
        Glance::Facts => facts(ui),
    }
}

fn muted(ui: &mut Ui, parent: NodeId, label: Label) -> Result<NodeId, UiError> {
    ui.add(parent, Text::new(label).color(ColorRole::TextMuted))
}

/// The picture, at most [`WIDE`] × [`HIGH`] points and never larger than its own pixels,
/// on the surface colour (a transparent picture shows the dialog behind it).
fn picture(ui: &mut Ui, dialog: NodeId, shot: &Shot) -> Result<(), UiError> {
    let scale = ui.env().scale.max(0.5);
    let (w, h) = (shot.width as f32 / scale, shot.height as f32 / scale);
    let fit = (WIDE / w).min(HIGH / h).min(1.0);
    let (pw, ph) = ((w * fit).floor().max(1.0), (h * fit).floor().max(1.0));
    let area = PixelArea::new(Label::key("files.glance.picture"));
    let node = ui.add_sized(dialog, area, Sizing::width(pw).with_height(ph))?;
    let ground = ui.env().palette().get(ColorRole::Surface);
    let (dw, dh) = ((pw * scale).round() as u32, (ph * scale).round() as u32);
    if let Some(canvas) = canvas(shot, dw.max(1), dh.max(1), [ground.r, ground.g, ground.b]) {
        ui.set_picture(node, canvas)?;
    }
    Ok(())
}

/// `shot` scaled to `w` × `h` device pixels (nearest pixel), blended onto `ground`.
fn canvas(shot: &Shot, w: u32, h: u32, ground: [u8; 3]) -> Option<Canvas> {
    let mut data = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        let sy = (u64::from(y) * u64::from(shot.height) / u64::from(h)) as u32;
        for x in 0..w {
            let sx = (u64::from(x) * u64::from(shot.width) / u64::from(w)) as u32;
            let at = (sy as usize * shot.width as usize + sx as usize) * 4;
            let p = shot.rgba.get(at..at + 4)?;
            let a = u16::from(p[3]);
            let mix = |c: u8, g: u8| ((u16::from(c) * a + u16::from(g) * (255 - a)) / 255) as u8;
            data.extend_from_slice(&[
                mix(p[2], ground[2]),
                mix(p[1], ground[1]),
                mix(p[0], ground[0]),
                255,
            ]);
        }
    }
    Canvas::from_bgrx(w, h, data).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_scaled_and_blended() {
        // 2 × 1: opaque red, fully transparent
        let shot = Shot {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 0, 255, 0, 0].into(),
        };
        let c = canvas(&shot, 4, 2, [10, 20, 30]).unwrap();
        let rgba = c.to_rgba();
        assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
        assert_eq!(&rgba[8..12], &[10, 20, 30, 255]);
    }
}
