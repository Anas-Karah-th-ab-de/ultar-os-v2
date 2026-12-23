//! The painter: the only drawing interface widgets use. It takes logical points and colour
//! roles, applies the scale factor and the active palette, and snaps edges to device pixels.

use crate::canvas::Canvas;
use crate::color::Color;
use crate::geom::{PixelRect, Point, Rect};
use crate::icon::{IconCache, IconId, QuarterTurns};
use crate::text::{FontRole, Overflow, TextAlign, TextEngine, TextLayout, TextStyle, Weight};
use crate::tokens::{
    shadow, size, typography, ColorRole, Palette, Radius, Theme, ThemeKind, TypeSize,
};
use std::f32::consts::TAU;
use std::rc::Rc;
use ultar_i18n::{Direction, Lang};

/// The drawing resources that live as long as a UI: text engine and icon cache.
pub struct Resources {
    /// Text shaping, layout and glyph cache.
    pub text: TextEngine,
    /// Icon outlines and masks.
    pub icons: IconCache,
}

/// What a text looks like, in token terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextSpec {
    /// Size step.
    pub size: TypeSize,
    /// Weight.
    pub weight: Weight,
    /// Font role.
    pub role: FontRole,
    /// Overflow rule.
    pub overflow: Overflow,
}

impl TextSpec {
    /// Regular text of the given size that is clipped when too long.
    pub const fn new(size: TypeSize) -> TextSpec {
        TextSpec {
            size,
            weight: Weight::Regular,
            role: FontRole::Text,
            overflow: Overflow::Clip,
        }
    }

    /// The same spec with another weight.
    pub const fn weight(mut self, weight: Weight) -> TextSpec {
        self.weight = weight;
        self
    }

    /// The same spec with another overflow rule.
    pub const fn overflow(mut self, overflow: Overflow) -> TextSpec {
        self.overflow = overflow;
        self
    }

    /// The same spec with another font role.
    pub const fn role(mut self, role: FontRole) -> TextSpec {
        self.role = role;
        self
    }

    /// A title: bold, in the title family (`family_arabic_title` for Arabic).
    pub const fn title(size: TypeSize) -> TextSpec {
        TextSpec::new(size)
            .weight(Weight::Bold)
            .role(FontRole::Title)
    }
}

/// Language, direction, theme and scale a frame is painted with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaintEnv {
    /// Language (decides line height and default direction).
    pub lang: Lang,
    /// Layout direction.
    pub direction: Direction,
    /// Active theme.
    pub theme: ThemeKind,
    /// Device pixels per logical point.
    pub scale: f32,
    /// accessibility.high_contrast: [`crate::tokens::HIGH_CONTRAST`] instead of the theme's palette.
    pub high_contrast: bool,
    /// accessibility.large_text: every text (and its line box) this many times larger (1 = off).
    pub text_scale: f32,
    /// appearance.accent_color: the accent roles of the theme (gold: the palette's own).
    pub accent: crate::tokens::Accent,
}

impl PaintEnv {
    /// The environment for a language at scale 1.
    pub fn new(lang: Lang, theme: ThemeKind) -> PaintEnv {
        PaintEnv {
            lang,
            direction: lang.direction(),
            theme,
            scale: 1.0,
            high_contrast: false,
            text_scale: 1.0,
            accent: crate::tokens::Accent::Gold,
        }
    }

    /// The colour of a role: the palette's, with the chosen accent (not in high contrast).
    pub fn color(&self, role: ColorRole) -> Color {
        if self.high_contrast {
            return self.palette().get(role);
        }
        self.accent.apply(self.theme, self.palette(), role)
    }

    /// The palette of the active theme.
    pub fn palette(&self) -> &'static Palette {
        if self.high_contrast {
            return &crate::tokens::HIGH_CONTRAST;
        }
        crate::pack::palette(self.theme)
    }

    /// The size of `size` text in logical points for this language: Arabic-script text is
    /// set `type.arabic_offset` points larger (design plan §3.2 "Arabisch je +1": Naskh has a
    /// smaller x-height than Latin and would look one step smaller at the same size).
    /// Large text (`text_scale`) applies on top; the device scale does not.
    pub fn type_points(&self, size: crate::tokens::TypeSize) -> f32 {
        let offset = if self.lang.is_arabic_script() {
            f32::from(typography::ARABIC_OFFSET)
        } else {
            0.0
        };
        (size.points() + offset) * self.text_scale
    }

    /// The pixel text style for a spec.
    /// Arabic smaller than the body size is drawn one weight step heavier (token
    /// `type.small_weight_arabic`): Naskh at 13 points has 30 % less ink than Latin.
    pub fn text_style(&self, spec: TextSpec) -> TextStyle {
        let small_arabic = self.lang.is_arabic_script() && spec.size < typography::BODY;
        let weight = if small_arabic && spec.weight == Weight::Regular {
            Weight::from_value(typography::SMALL_WEIGHT_ARABIC)
        } else {
            spec.weight
        };
        let mut style = TextStyle::new(self.type_points(spec.size) * self.scale, self.lang)
            .with_weight(weight)
            .with_role(spec.role)
            .with_overflow(spec.overflow);
        style.direction = self.direction;
        style
    }
}

/// Shapes `text` for `spec`; `max_width` is in logical points.
pub fn layout_text(
    resources: &mut Resources,
    env: &PaintEnv,
    text: &str,
    spec: TextSpec,
    max_width: Option<f32>,
) -> Rc<TextLayout> {
    let style = env.text_style(spec);
    resources.text.ensure_script(env.lang.script());
    resources
        .text
        .layout(text, &style, max_width.map(|w| w * env.scale))
}

/// Shapes `text` for `spec` as a paragraph of direction `base` (instead of the direction of
/// the user interface); `max_width` is in logical points.
pub fn layout_directed(
    resources: &mut Resources,
    env: &PaintEnv,
    text: &str,
    spec: TextSpec,
    max_width: Option<f32>,
    base: Direction,
) -> Rc<TextLayout> {
    let mut style = env.text_style(spec);
    style.direction = base;
    resources
        .text
        .layout(text, &style, max_width.map(|w| w * env.scale))
}

/// Draws one frame (or a damaged part of it) in logical points.
pub struct Painter<'a> {
    canvas: &'a mut Canvas,
    resources: &'a mut Resources,
    env: PaintEnv,
    /// Opacity applied to every drawing call (requested opacity relative to the group).
    opacity: f32,
    /// The opacity last asked for with [`Painter::set_opacity`].
    requested: f32,
    /// Opacity of the open group (1 outside a group).
    group: f32,
}

/// Slant of italic text (tangent): the fonts have no italic faces.
pub const SLANT: f32 = 0.21;

/// A part of the surface drawn as one layer and faded at the end (see [`Painter::begin_group`]).
#[derive(Debug)]
pub struct Group {
    backdrop: crate::canvas::Backdrop,
    opacity: f32,
    outer: f32,
}

impl<'a> Painter<'a> {
    /// A painter over `canvas` for the given environment.
    pub fn new(canvas: &'a mut Canvas, resources: &'a mut Resources, env: PaintEnv) -> Painter<'a> {
        Painter {
            canvas,
            resources,
            env,
            opacity: 1.0,
            requested: 1.0,
            group: 1.0,
        }
    }

    /// The environment of this frame.
    pub fn env(&self) -> &PaintEnv {
        &self.env
    }

    /// The colour of a role in the active theme. The current opacity is applied once, by the
    /// drawing calls (`fill`, `stroke`, `line`, `spinner`, `text`, `icon`), not here: applying
    /// it in both places painted disabled widgets at opacity² (0.16 instead of 0.4).
    pub fn color(&self, role: ColorRole) -> Color {
        self.env.color(role)
    }

    /// Sets the opacity applied to all following drawing (disabled widgets) and returns the
    /// previous value. Inside a group the value is relative to the group: a widget that asks
    /// for the group's own opacity is drawn at full strength and dimmed once, as a whole.
    pub fn set_opacity(&mut self, opacity: f32) -> f32 {
        let previous = std::mem::replace(&mut self.requested, opacity.clamp(0.0, 1.0));
        self.apply_opacity();
        previous
    }

    fn apply_opacity(&mut self) {
        self.opacity = if self.group > 0.0 {
            (self.requested / self.group).min(1.0)
        } else {
            0.0
        };
    }

    /// Starts a group over `rect` (logical points, cut to the clip): everything drawn until
    /// [`Painter::end_group`] is dimmed to `opacity` as one layer (CSS `opacity`), so a border
    /// over a fill is not dimmed twice. `None` when nothing of `rect` is visible.
    pub fn begin_group(&mut self, rect: Rect, opacity: f32) -> Option<Group> {
        let area = PixelRect::covering(&self.snap(rect));
        let backdrop = self.canvas.save_backdrop(area)?;
        let outer = std::mem::replace(&mut self.group, opacity.clamp(0.0, 1.0));
        self.apply_opacity();
        Some(Group {
            backdrop,
            opacity: self.group,
            outer,
        })
    }

    /// Ends a group started with [`Painter::begin_group`] and dims what was drawn in it.
    pub fn end_group(&mut self, group: Group) {
        self.canvas.fade_to_backdrop(&group.backdrop, group.opacity);
        self.group = group.outer;
        self.apply_opacity();
    }

    /// The width of borders and separators in logical points (token `size.border`).
    pub fn hairline(&self) -> f32 {
        size::BORDER
    }

    /// Converts a logical rectangle to pixels with all edges on the pixel grid.
    fn snap(&self, rect: Rect) -> Rect {
        let s = self.env.scale;
        let (x0, y0) = ((rect.x * s).round(), (rect.y * s).round());
        let (x1, y1) = ((rect.right() * s).round(), (rect.bottom() * s).round());
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    fn radius(&self, radius: Option<Radius>) -> f32 {
        radius.map_or(0.0, |r| r.points() * self.env.scale)
    }

    /// Restricts drawing to `rect` (intersected with the current clip); returns the previous
    /// clip for [`Painter::restore_clip`].
    pub fn clip(&mut self, rect: Rect) -> PixelRect {
        let previous = self.canvas.clip();
        let wanted = PixelRect::covering(&self.snap(rect)).intersect(&previous);
        self.canvas.set_clip(wanted);
        previous
    }

    /// The part of the surface that is drawn now (the current clip), in logical points.
    /// Widgets with many rows draw only the rows inside it.
    pub fn visible(&self) -> Rect {
        let clip = self.canvas.clip().to_rect();
        let s = self.env.scale;
        Rect::new(clip.x / s, clip.y / s, clip.w / s, clip.h / s)
    }

    /// Copies `rect` (logical points) of `source`, a canvas of the same size, into the
    /// canvas – pixels are replaced, not blended (the backdrop under a dialog).
    pub fn copy_from(&mut self, source: &Canvas, rect: Rect) {
        let area = PixelRect::covering(&self.snap(rect)).intersect(&self.canvas.clip());
        self.canvas.blit(source, area, area.x0, area.y0);
    }

    /// Draws an opaque picture (`0xXXRRGGBB` little-endian rows, e.g. a window thumbnail)
    /// stretched onto `rect`; see [`Canvas::draw_scaled`].
    pub fn image(&mut self, rect: Rect, width: u32, height: u32, xrgb: &[u8]) {
        let area = PixelRect::covering(&self.snap(rect));
        self.canvas.draw_scaled(area, width, height, xrgb);
    }

    /// Draws a picture (a thumbnail) into `rect` (logical points), scaled to fill it and
    /// faded by the painter's opacity.
    pub fn preview(&mut self, picture: &crate::widgets::Preview, rect: Rect) {
        let area = PixelRect::covering(&self.snap(rect));
        if self.opacity >= 1.0 {
            self.canvas
                .draw_rgba(picture.rgba(), picture.width(), picture.height(), area);
            return;
        }
        let alpha = self.opacity.clamp(0.0, 1.0);
        let faded: Vec<u8> = picture
            .rgba()
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2], (f32::from(p[3]) * alpha).round() as u8])
            .collect();
        self.canvas
            .draw_rgba(&faded, picture.width(), picture.height(), area);
    }

    /// Width and height in device pixels of what `rect` covers.
    pub fn pixel_size(&self, rect: Rect) -> (u32, u32) {
        let area = PixelRect::covering(&self.snap(rect));
        (area.width().max(0) as u32, area.height().max(0) as u32)
    }

    /// Draws straight-alpha RGBA of `width` × `height` pixels into the device pixels of
    /// `rect`, blended over what is there (the brand logo, already scaled to the size).
    /// The painter's opacity fades it (a disabled or quiet picture).
    pub fn rgba(&mut self, rgba: &[u8], width: u32, height: u32, rect: Rect) {
        let area = PixelRect::covering(&self.snap(rect));
        if self.opacity >= 1.0 {
            self.canvas.draw_rgba(rgba, width, height, area);
            return;
        }
        let alpha = self.opacity.clamp(0.0, 1.0);
        let faded: Vec<u8> = rgba
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2], (f32::from(p[3]) * alpha).round() as u8])
            .collect();
        self.canvas.draw_rgba(&faded, width, height, area);
    }

    /// Draws `source` (device pixels, e.g. a web page frame) with its top start corner at
    /// the device pixel of `rect`'s top-left corner, cut to `rect` and the clip. Pixels are
    /// replaced; where `source` does not reach, nothing is drawn.
    pub fn draw_canvas(&mut self, source: &Canvas, rect: Rect) {
        let device = self.snap(rect);
        let area = PixelRect::covering(&device).intersect(&self.canvas.clip());
        let (x0, y0) = (device.x as i32, device.y as i32);
        let from = PixelRect::new(area.x0 - x0, area.y0 - y0, area.x1 - x0, area.y1 - y0);
        self.canvas.blit(source, from, area.x0, area.y0);
    }

    /// Restores a clip returned by [`Painter::clip`].
    pub fn restore_clip(&mut self, previous: PixelRect) {
        self.canvas.set_clip(previous);
    }

    /// Replaces every pixel of the current clip with `color` (no blending): the start of a
    /// transparent region.
    pub fn clear(&mut self, color: Color) {
        self.canvas.clear(color);
    }

    /// Fills a rectangle; `radius` rounds its corners.
    pub fn fill(&mut self, rect: Rect, radius: Option<Radius>, color: Color) {
        let r = self.radius(radius);
        let device = self.snap(rect);
        let color = color.with_alpha(self.opacity);
        if crate::audit::active() && color.a == u8::MAX {
            crate::audit::note_cover(rect.intersect(&self.visible()));
        }
        // A square rectangle on whole pixels (the background of a region) is covered fully:
        // the same pixels by the row blend, which a large surface shares among the cores.
        let whole = |v: f32| (v - v.round()).abs() < 1e-3;
        let aligned = [device.x, device.y, device.right(), device.bottom()]
            .into_iter()
            .all(whole);
        if r <= 0.0 && aligned && !device.is_empty() {
            let area = PixelRect::new(
                device.x.round() as i32,
                device.y.round() as i32,
                device.right().round() as i32,
                device.bottom().round() as i32,
            );
            self.canvas.blend_rect(area, color);
        } else {
            self.canvas.fill_rrect(device, r, color);
        }
    }

    /// Blends `color` over a rectangle whose edges lie on device pixels (a damage region):
    /// the same pixels as [`Painter::fill`] without corners, for large areas faster.
    pub fn dim(&mut self, rect: Rect, color: Color) {
        let r = self.snap(rect);
        let area = PixelRect::new(
            r.x.round() as i32,
            r.y.round() as i32,
            r.right().round() as i32,
            r.bottom().round() as i32,
        );
        self.canvas.blend_rect(area, color.with_alpha(self.opacity));
    }

    /// Strokes the inside border of a rectangle with `width` logical points.
    pub fn stroke(&mut self, rect: Rect, radius: Option<Radius>, width: f32, color: Color) {
        let r = self.radius(radius);
        let w = (width * self.env.scale).max(1.0);
        self.canvas
            .stroke_rrect(self.snap(rect), r, w, color.with_alpha(self.opacity));
    }

    /// Paints the one shadow level under a floating rectangle: the equivalent of the CSS
    /// `box-shadow: 0 offset_y blur` of the artboards. A CSS blur of `blur` fades from full
    /// to nothing across `2 × blur`, centred on the (offset) outline, so the shadow reaches
    /// `blur` points beside and `offset_y + blur` below the rectangle.
    ///
    /// Every caller fills `rect` with an opaque panel right after; at full opacity the part
    /// that panel covers (inside the rounded corners) is not shaded at all.
    pub fn shadow(&mut self, rect: Rect, radius: Option<Radius>) {
        let s = self.env.scale;
        let r = self.radius(radius);
        let alpha = Theme::shadow_alpha(self.env.theme) * self.opacity;
        let moved = self.snap(rect.offset(0.0, shadow::OFFSET_Y));
        let fade = 2.0 * shadow::BLUR * s;
        let color = Color::BLACK.with_alpha(alpha);
        if self.opacity < 1.0 {
            self.canvas.shadow(moved, r, fade, color);
            return;
        }
        let inner = self.snap(rect);
        let hole = PixelRect::new(
            (inner.x + r).ceil() as i32 + 1,
            (inner.y + r).ceil() as i32 + 1,
            (inner.right() - r).floor() as i32 - 1,
            (inner.bottom() - r).floor() as i32 - 1,
        );
        if hole.is_empty() {
            self.canvas.shadow(moved, r, fade, color);
        } else {
            self.canvas.shadow_around(moved, r, fade, color, hole);
        }
    }

    /// Strokes a straight line with round caps.
    pub fn line(&mut self, from: Point, to: Point, width: f32, color: Color) {
        let s = self.env.scale;
        let (a, b) = (
            Point::new(from.x * s, from.y * s),
            Point::new(to.x * s, to.y * s),
        );
        self.canvas
            .line(a, b, width * s, color.with_alpha(self.opacity));
    }

    /// Draws the progress ring: three quarters of a circle inside `rect`, turned by `phase`
    /// (0..1 = one revolution).
    pub fn spinner(&mut self, rect: Rect, phase: f32, color: Color) {
        const STEPS: usize = 24;
        const SWEEP: f32 = crate::tokens::state::SPINNER_SWEEP;
        let s = self.env.scale;
        let width = size::STROKE * rect.w.min(rect.h) / size::ICON_SMALL * s;
        let radius = rect.w.min(rect.h) * s / 2.0 - width;
        let center = rect.center();
        let mut points = [Point::default(); STEPS + 1];
        for (i, p) in points.iter_mut().enumerate() {
            let angle = (phase + SWEEP * i as f32 / STEPS as f32) * TAU;
            *p = Point::new(
                center.x * s + radius * libm::cosf(angle),
                center.y * s + radius * libm::sinf(angle),
            );
        }
        self.canvas
            .stroke_polyline(&points, false, width, color.with_alpha(self.opacity));
    }

    /// Shapes text for this frame; `max_width` in logical points.
    pub fn layout(&mut self, text: &str, spec: TextSpec, max_width: Option<f32>) -> Rc<TextLayout> {
        layout_text(self.resources, &self.env, text, spec, max_width)
    }

    /// Shapes text as a paragraph of direction `base`; `max_width` in logical points.
    pub fn layout_directed(
        &mut self,
        text: &str,
        spec: TextSpec,
        max_width: Option<f32>,
        base: Direction,
    ) -> Rc<TextLayout> {
        layout_directed(self.resources, &self.env, text, spec, max_width, base)
    }

    /// Draws a layout into `rect`, vertically centred, lines aligned by `align`.
    pub fn text(&mut self, layout: &TextLayout, rect: Rect, align: TextAlign, color: Color) {
        let s = self.env.scale;
        let top = ((rect.y + rect.h / 2.0) * s - layout.height / 2.0).round();
        let area = Rect::new(
            (rect.x * s).round(),
            top,
            (rect.w * s).round(),
            layout.height,
        );
        if crate::audit::active() && self.opacity > 0.05 {
            self.note_text(layout, rect, area, align);
        }
        self.resources.text.draw(
            self.canvas,
            layout,
            area,
            align,
            color.with_alpha(self.opacity),
        );
    }

    /// Draws a layout as [`Painter::text`] does, slanted: italic for fonts without an italic
    /// face (none of the system's has one). Every row of a line is moved by its height above
    /// the line's baseline.
    pub fn text_slanted(
        &mut self,
        layout: &TextLayout,
        rect: Rect,
        align: TextAlign,
        color: Color,
    ) {
        let s = self.env.scale;
        let (w, h) = ((rect.w * s).round(), layout.height.ceil() + 1.0);
        let lean = (layout.height * SLANT).ceil();
        let left = (rect.x * s).round() - lean;
        let top = ((rect.y + rect.h / 2.0) * s - layout.height / 2.0).round();
        let wide = (w + 2.0 * lean).max(1.0) as u32;
        let Ok(mut ink) = Canvas::new(wide, h.max(1.0) as u32, crate::canvas::PixelFormat::Bgrx8)
        else {
            return;
        };
        ink.clear(Color::rgb(255, 255, 255));
        let area = Rect::new(lean, 0.0, w, layout.height);
        self.resources
            .text
            .draw(&mut ink, layout, area, align, Color::BLACK);
        let color = color.with_alpha(self.opacity);
        for (row, pixels) in ink.data().chunks_exact(wide as usize * 4).enumerate() {
            let y = row as f32;
            let mut lines = layout.lines.iter();
            let line = lines.find(|l| y < l.top + l.height).or(layout.lines.last());
            let base = line.map_or(layout.height, |l| l.baseline);
            let mask: Vec<u8> = pixels.chunks_exact(4).map(|p| 255 - p[1]).collect();
            let _ = self.canvas.fill_mask(
                (left + (base - y) * SLANT).round() as i32,
                top as i32 + row as i32,
                wide as usize,
                1,
                &mask,
                color,
            );
        }
    }

    /// Tells the layout audit where a text was drawn ([`crate::audit`]).
    fn note_text(&self, layout: &TextLayout, rect: Rect, area: Rect, align: TextAlign) {
        let s = self.env.scale;
        let lines = layout
            .lines
            .iter()
            .map(|line| {
                let x = area.x + layout.line_offset(line, area.w, align);
                Rect::new(x, area.y + line.top, line.width, line.height).scale(1.0 / s)
            })
            .collect();
        crate::audit::note_text(crate::audit::DrawnText {
            text: layout.text.clone(),
            area: rect,
            lines,
            truncated: layout.truncated,
            clip: self.visible(),
            order: 0,
        });
    }

    /// Draws an icon of `points` edge length centred in `rect`. Directional icons are
    /// mirrored when the frame is right-to-left.
    pub fn icon(
        &mut self,
        icon: IconId,
        rect: Rect,
        points: f32,
        turns: QuarterTurns,
        color: Color,
    ) {
        let s = self.env.scale;
        let edge = (points * s).round();
        let stroke = size::STROKE * points / size::ICON * s;
        let flip = icon.mirrored() && self.env.direction.is_rtl();
        let mask = self.resources.icons.mask(icon, edge, stroke, flip, turns);
        let center = rect.center();
        let x = (center.x * s - edge / 2.0).round() as i32;
        let y = (center.y * s - edge / 2.0).round() as i32;
        // The mask is square with `edge * edge` entries by construction.
        let _ = self.canvas.fill_mask(
            x,
            y,
            mask.edge,
            mask.edge,
            &mask.data,
            color.with_alpha(self.opacity),
        );
    }
}
