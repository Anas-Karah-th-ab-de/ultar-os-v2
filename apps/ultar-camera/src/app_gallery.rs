//! The gallery in the camera window (OFFEN-PLAN 11.7): before the round button of the photo and
//! video tabs the newest shot as a small picture (a click opens the gallery) and a "Gallery"
//! button; the gallery shows what the camera took, newest first, as tiles with small pictures.
//! A tile opens the shot in Images or Media; "Back to camera" (also Escape) returns. While a
//! recording runs the gallery stays closed – the recording would go on unseen.

use crate::app::{CameraApp, Mode, Wish};
use crate::gallery::{self, Kind, Shot};
use crate::store::Places;
use std::collections::HashMap;
use std::path::PathBuf;
use ultar_ui::canvas::Canvas;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::text::Weight;
use ultar_ui::tokens::{Space, TypeSize};
use ultar_ui::ui::{NodeId, Rebuild, UiError};
use ultar_ui::widgets::{
    Button, EmptyState, IconButton, Label, List, ListItem, PixelArea, Preview, Scroll, Text,
};
use ultar_ui::Point;

/// Side of the newest shot's small picture in the bar.
const LAST_SIDE: f32 = Space::S32.points() + Space::S8.points();

/// What the gallery knows.
#[derive(Default)]
pub(crate) struct Shots {
    /// The gallery is shown instead of the camera's picture.
    pub(crate) open: bool,
    /// The shots, newest first.
    pub(crate) list: Vec<Shot>,
    /// Small pictures read so far (`None`: the file is no picture), and who reads them.
    thumbs: HashMap<PathBuf, Option<Preview>>,
    reader: gallery::Reader,
    /// The window is out of date, and whether a shot was kept that is not listed yet.
    pub(crate) late: Rebuild,
    pub(crate) kept: bool,
}

impl Shots {
    /// Lists the shots again; `all`: read the small picture of every one (else the newest).
    pub(crate) fn refresh(&mut self, places: &Places, all: bool) {
        self.list = gallery::list(places);
        let wanted = if all { self.list.len() } else { 1 };
        // small pictures of files that are gone are dropped
        let keep: std::collections::HashSet<&PathBuf> = self.list.iter().map(|s| &s.path).collect();
        self.thumbs.retain(|p, _| keep.contains(p));
        for shot in self.list.iter().take(wanted) {
            if !self.thumbs.contains_key(&shot.path) {
                let thumb = self.reader.thumb(shot);
                self.thumbs.insert(shot.path.clone(), thumb);
            }
        }
    }

    /// The small picture of `shot`, if it was read and is a picture.
    pub(crate) fn thumb(&self, shot: &Shot) -> Option<&Preview> {
        self.thumbs.get(&shot.path).and_then(Option::as_ref)
    }
}

/// The preview as the window's pixels (BGRX) on `ground`.
fn canvas(p: &Preview, side: u32, ground: [u8; 3]) -> Option<Canvas> {
    let mut data = vec![0u8; side as usize * side as usize * 4];
    for px in data.chunks_exact_mut(4) {
        px.copy_from_slice(&[ground[2], ground[1], ground[0], 255]);
    }
    // centred, cut to a square like other cameras do
    let cut = p.width().min(p.height());
    let (ox, oy) = ((p.width() - cut) / 2, (p.height() - cut) / 2);
    for y in 0..side {
        for x in 0..side {
            let sx = ox + x * cut / side;
            let sy = oy + y * cut / side;
            let at = (sy * p.width() + sx) as usize * 4;
            let src = p.rgba().get(at..at + 3)?;
            let to = (y * side + x) as usize * 4;
            data[to..to + 4].copy_from_slice(&[src[2], src[1], src[0], 255]);
        }
    }
    Canvas::from_bgrx(side, side, data).ok()
}

impl CameraApp {
    /// The shots the gallery lists, newest first.
    pub fn shots(&self) -> &[Shot] {
        &self.shots.list
    }

    /// Whether the gallery is shown.
    pub fn gallery_open(&self) -> bool {
        self.shots.open
    }

    /// Opens or closes the gallery.
    pub fn show_gallery(&mut self, open: bool) -> Result<(), UiError> {
        if open && (self.rec.is_some() || self.set.due.is_some()) {
            return Ok(());
        }
        self.shots.open = open;
        if open {
            self.shots.refresh(&self.places, true);
        }
        self.rebuild()
    }

    /// The newest shot's small picture and the "Gallery" button (photo and video tabs); without
    /// room for its word (`roomy`) the button shows its symbol.
    pub(crate) fn build_last(&mut self, row: NodeId, roomy: bool) -> Result<(), UiError> {
        let can = self.places.photos.is_some() || self.places.videos.is_some();
        if !matches!(self.mode, Mode::Photo | Mode::Video) || !can {
            return Ok(());
        }
        if let Some(newest) = self.shots.list.first() {
            if self.shots.thumb(newest).is_some() {
                let area = PixelArea::new(Label::key("camera.last"));
                let size = Sizing::width(LAST_SIDE).with_height(LAST_SIDE);
                self.nodes.last = Some(self.ui.add_sized(row, area, size)?);
            }
        }
        let name = Label::key("camera.gallery");
        let open = if roomy {
            let button = Button::new(name).icon(IconId::Grid);
            self.ui.add(row, button)?
        } else {
            self.ui.add(row, IconButton::new(IconId::Grid, name))?
        };
        let busy = self.rec.is_some() || self.set.due.is_some();
        self.ui.set_disabled(open, busy)?;
        self.nodes.gallery = Some(open);
        Ok(())
    }

    /// Paints the newest shot into its place in the bar.
    pub(crate) fn paint_last(&mut self) -> Result<(), UiError> {
        let Some(node) = self.nodes.last else {
            return Ok(());
        };
        let Some(p) = self.shots.list.first().and_then(|s| self.shots.thumb(s)) else {
            return Ok(());
        };
        let side = (LAST_SIDE * self.ui.env().scale).round() as u32;
        let ground = self
            .ui
            .env()
            .palette()
            .get(ultar_ui::tokens::ColorRole::Raised);
        match canvas(p, side.max(1), [ground.r, ground.g, ground.b]) {
            Some(c) => self.ui.set_picture(node, c),
            None => Ok(()),
        }
    }

    /// The gallery instead of the camera's picture.
    pub(crate) fn build_gallery(&mut self) -> Result<(), UiError> {
        let root = self.ui.root();
        let flex = Flex::row()
            .gap(Space::S8)
            .padding(Padding::all(Space::S8))
            .cross(CrossAlign::Center);
        let top = self.ui.add(root, flex)?;
        let back = IconButton::new(IconId::Back, Label::key("camera.gallery.back"));
        self.nodes.back = Some(self.ui.add(top, back)?);
        let title = Text::new(Label::key("camera.gallery"))
            .spec(ultar_ui::paint::TextSpec::title(TypeSize::S17).weight(Weight::Semibold));
        self.ui.add_sized(top, title, Sizing::grow(1))?;
        if self.shots.list.is_empty() {
            let empty = EmptyState::new(IconId::Folder, Label::key("camera.gallery.empty"))
                .message(Label::key("camera.gallery.empty.message"));
            self.ui.add_sized(root, empty, Sizing::grow(1))?;
            return Ok(());
        }
        let scroll = self.ui.add_sized(root, Scroll::new(), Sizing::grow(1))?;
        let mut list = List::new().name(Label::key("camera.gallery"));
        list.flex = Flex::row()
            .wrap()
            .cross(CrossAlign::Start)
            .gap(Space::S8)
            .padding(Padding::all(Space::S12));
        let list = self.ui.add(scroll, list)?;
        let mut items = Vec::with_capacity(self.shots.list.len());
        for shot in &self.shots.list {
            let icon = match shot.kind {
                Kind::Photo => IconId::Shot,
                Kind::Video => IconId::Video,
            };
            let mut tile = ListItem::new(Label::data(&shot.name())).icon(icon).tile();
            if let Some(p) = self.shots.thumb(shot) {
                tile = tile.thumbnail(p.clone());
            }
            items.push(self.ui.add(list, tile)?);
        }
        self.nodes.items = items;
        let hint = Text::new(Label::key("camera.gallery.hint"));
        let bottom = self
            .ui
            .add(root, Flex::row().padding(Padding::all(Space::S8)))?;
        self.ui.add_sized(bottom, hint, Sizing::grow(1))?;
        Ok(())
    }

    /// The gallery's own actions; `true`: the action was one of them.
    pub(crate) fn gallery_action(&mut self, a: &Action) -> Result<bool, UiError> {
        let at = Some(a.node);
        match a.kind {
            ActionKind::Activated if at == self.nodes.gallery => self.show_gallery(true)?,
            ActionKind::Activated if at == self.nodes.back => self.show_gallery(false)?,
            ActionKind::Activated | ActionKind::DoubleActivated if self.shots.open => {
                let Some(i) = self.nodes.items.iter().position(|n| *n == a.node) else {
                    return Ok(false);
                };
                if let Some(shot) = self.shots.list.get(i) {
                    self.wish = Some(Wish::Open {
                        app: shot.app(),
                        uri: shot.uri(),
                    });
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// A click on the newest shot's small picture opens the gallery.
    pub(crate) fn click_last(&mut self, pos: Point) -> Result<bool, UiError> {
        let Some(node) = self.nodes.last else {
            return Ok(false);
        };
        self.ui.layout();
        if self.ui.rect(node).is_some_and(|r| r.contains(pos)) {
            self.show_gallery(true)?;
            return Ok(true);
        }
        Ok(false)
    }
}
