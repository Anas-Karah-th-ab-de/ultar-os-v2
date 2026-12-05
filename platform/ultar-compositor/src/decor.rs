//! Window decorations drawn by the compositor (DESKTOP-SPEC §5.2): title
//! in the middle, buttons at the **end** of the title bar – minimise,
//! maximise/restore, close – mirrored in Arabic (buttons on the left).
//! Every colour, size and icon comes from the toolkit's tokens.

use crate::decor_marks::{self, Badge};
use crate::geom::Rect;
use crate::labels::{Label, Labels};
use crate::pixels::Image;
use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::icon::{IconCache, IconId, QuarterTurns};
use ultar_ui::paint::{PaintEnv, Painter, Resources, TextSpec};
use ultar_ui::text::{Overflow, TextAlign, TextEngine};
use ultar_ui::tokens::{size, ColorRole, Radius, Space, ThemeKind, TypeSize};
use ultar_ui::{Direction, Lang};

/// Height of the title bar in logical points (token `size.titlebar_height`).
pub const TITLEBAR: i32 = size::TITLEBAR_HEIGHT as i32;
/// Edge of a title bar button (square; boards: 32, the pointer target).
pub const BUTTON: i32 = size::TARGET_POINTER_MIN as i32;
/// Gap between the buttons and from the end edge; also their distance from the top
/// (boards: 4, buttons centred in the 40-point bar).
pub const BUTTON_GAP: i32 = Space::S4.points() as i32;
/// Width the three buttons take at the end of the bar, gaps included.
pub const BUTTON_ROW: i32 = 3 * BUTTON + 3 * BUTTON_GAP;
/// Width of the grab zone along window borders (DESKTOP-SPEC: 8).
pub fn border_grab() -> i32 {
    Space::S8.points() as i32
}

/// A title bar button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    /// Minimise.
    Minimize,
    /// Maximise or restore.
    Maximize,
    /// Close.
    Close,
}

/// What a point of a decorated window is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// The app's pixels.
    Content,
    /// The title bar (drag to move, double click to maximise).
    Title,
    /// A button.
    Button(Button),
    /// A border; bits as `ResizeEdges`.
    Border(u8),
}

/// Button positions relative to the frame (logical points), in reading
/// order from the end: close is outermost.
pub fn buttons(frame_w: i32, rtl: bool) -> [(Button, Rect); 3] {
    let order = [Button::Close, Button::Maximize, Button::Minimize];
    let place = |i: i32| {
        let from_end = BUTTON_GAP + (BUTTON + BUTTON_GAP) * i + BUTTON;
        let x = if rtl {
            from_end - BUTTON
        } else {
            frame_w - from_end
        };
        Rect::new(x, BUTTON_GAP, BUTTON, BUTTON)
    };
    [
        (order[0], place(0)),
        (order[1], place(1)),
        (order[2], place(2)),
    ]
}

/// Finds the part under a point (logical, relative to the frame). `title`
/// is false for undecorated windows (fullscreen); `resizable` adds the
/// border zones.
pub fn hit(
    frame_w: i32,
    frame_h: i32,
    x: i32,
    y: i32,
    title: bool,
    resizable: bool,
    rtl: bool,
) -> Option<Part> {
    let grab = border_grab();
    let inside = x >= 0 && y >= 0 && x < frame_w && y < frame_h;
    if !inside {
        // The resize zone is the band of `grab` points around the frame
        // (where the shadow is drawn).
        let near = x >= -grab && y >= -grab && x < frame_w + grab && y < frame_h + grab;
        if !(resizable && near) {
            return None;
        }
        let mut edges = 0u8;
        if y < 0 {
            edges |= 1;
        }
        if y >= frame_h {
            edges |= 2;
        }
        if x < 0 {
            edges |= 4; // physical: left edge
        }
        if x >= frame_w {
            edges |= 8; // physical: right edge
        }
        return Some(Part::Border(edges));
    }
    if title && y < TITLEBAR {
        let hit_button = buttons(frame_w, rtl)
            .into_iter()
            .find(|(_, r)| r.contains(x, y))
            .map(|(b, _)| Part::Button(b));
        return Some(hit_button.unwrap_or(Part::Title));
    }
    Some(Part::Content)
}

/// Everything the look of a title bar depends on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TitleKey {
    /// Width in device pixels.
    pub width: u32,
    /// Scale × 1000.
    pub scale_milli: u32,
    /// Title text (already cut to the protocol limit).
    pub title: String,
    /// The window has the keyboard focus.
    pub focused: bool,
    /// Button under the pointer.
    pub hover: Option<Button>,
    /// Button held down.
    pub pressed: Option<Button>,
    /// Maximised (restore icon).
    pub maximized: bool,
    /// The app does not answer pings.
    pub unresponsive: bool,
    /// A system dialog: the security header ("Ultar asks" with the shield) at the start,
    /// close button only.
    pub secure: bool,
    /// The origin badge (from the launcher's file or the shell, never from the app).
    pub badge: Option<Badge>,
}

/// Draws title bars with the toolkit.
pub struct DecorRenderer {
    resources: Resources,
    lang: Lang,
    theme: ThemeKind,
    labels: Labels,
}

impl std::fmt::Debug for DecorRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DecorRenderer")
            .field("lang", &self.lang)
            .finish()
    }
}

impl DecorRenderer {
    /// A renderer for a system language and theme; `None` if the toolkit's
    /// fonts or icons cannot be loaded.
    pub fn new(lang: Lang, theme: ThemeKind) -> Option<DecorRenderer> {
        Some(DecorRenderer {
            resources: Resources {
                text: TextEngine::new().ok()?,
                icons: IconCache::new().ok()?,
            },
            lang,
            theme,
            labels: Labels::new(lang),
        })
    }

    /// Right-to-left layout (Arabic and other RTL system languages).
    pub fn rtl(&self) -> bool {
        self.lang.direction() == Direction::Rtl
    }

    /// The ground colour of the theme (background without wallpaper).
    pub fn ground(&self) -> u32 {
        let env = PaintEnv::new(self.lang, self.theme);
        to_pixel(env.palette().get(ColorRole::Ground))
    }

    /// The scrim laid over everything below a system dialog.
    pub fn scrim(&self) -> u32 {
        let env = PaintEnv::new(self.lang, self.theme);
        let alpha = match self.theme {
            ThemeKind::Dark => ultar_ui::tokens::state::SCRIM_DARK,
            ThemeKind::Light => ultar_ui::tokens::state::SCRIM_LIGHT,
        };
        to_pixel(env.palette().get(ColorRole::Ground).with_alpha(alpha))
    }

    /// The protected colour: the frame and header of a system dialog (R8, nothing else).
    pub fn protected(&self) -> u32 {
        let env = PaintEnv::new(self.lang, self.theme);
        to_pixel(env.palette().get(ColorRole::Protected))
    }

    /// Shadow opacity of the theme.
    pub fn shadow_alpha(&self) -> f32 {
        match self.theme {
            ThemeKind::Dark => ultar_ui::tokens::shadow::ALPHA_DARK,
            ThemeKind::Light => ultar_ui::tokens::shadow::ALPHA_LIGHT,
        }
    }

    /// Renders a title bar (opaque, device pixels).
    pub fn render(&mut self, key: &TitleKey) -> Option<Image> {
        let scale = key.scale_milli as f32 / 1000.0;
        let height = (TITLEBAR as f32 * scale).round() as u32;
        let mut canvas = Canvas::new(key.width.max(1), height.max(1), PixelFormat::Bgrx8).ok()?;
        let mut env = PaintEnv::new(self.lang, self.theme);
        env.scale = scale;
        let rtl = self.rtl();
        env.direction = if rtl { Direction::Rtl } else { Direction::Ltr };
        let width = key.width as f32 / scale;
        let mut painter = Painter::new(&mut canvas, &mut self.resources, env);
        let bar = ultar_ui::Rect::new(0.0, 0.0, width, TITLEBAR as f32);
        let background = if key.focused {
            ColorRole::Raised
        } else {
            ColorRole::Surface
        };
        painter.fill(bar, None, painter.color(background));
        let line = ultar_ui::Rect::new(0.0, TITLEBAR as f32 - size::BORDER, width, size::BORDER);
        painter.fill(line, None, painter.color(ColorRole::Line));
        let text_role = if key.focused && !key.unresponsive {
            ColorRole::Text
        } else {
            ColorRole::TextMuted
        };
        let mark = start_marks(&mut painter, &self.labels, key, (width, rtl));
        // A system dialog has only the close button at the end.
        let end = if key.secure {
            (BUTTON + 2 * BUTTON_GAP) as f32
        } else {
            BUTTON_ROW as f32
        };
        let start = if key.secure {
            mark
        } else {
            mark.max(BUTTON_ROW as f32)
        };
        let room = (width - start - end).max(0.0);
        let spec = TextSpec::new(TypeSize::S15).overflow(Overflow::Ellipsis);
        let layout = painter.layout(&key.title, spec, Some(room));
        let x = if rtl { end } else { start };
        let text_rect = ultar_ui::Rect::new(x, 0.0, room, TITLEBAR as f32);
        painter.text(
            &layout,
            text_rect,
            TextAlign::Center,
            painter.color(text_role),
        );
        for (button, r) in buttons(width as i32, rtl) {
            if !key.secure || button == Button::Close {
                draw_button(&mut painter, key, button, r, text_role, rtl);
            }
        }
        Image::from_bytes(canvas.width(), canvas.height(), canvas.data(), true)
    }
}

/// Draws the marks at the start of a title bar – the security header of a system dialog,
/// else the origin badge – and returns the points they take.
fn start_marks(
    painter: &mut Painter<'_>,
    labels: &Labels,
    key: &TitleKey,
    (width, rtl): (f32, bool),
) -> f32 {
    if key.secure {
        let asks = labels.text(Label::SecureAsks);
        decor_marks::draw_secure_header(painter, &asks, width, rtl)
    } else if let Some(badge) = key.badge {
        let label = labels.text(Label::Badge(badge));
        decor_marks::draw_badge(painter, badge, &label, width, rtl)
    } else {
        0.0
    }
}

impl DecorRenderer {
    /// Renders the origin tag of a window without the compositor's title bar (its own
    /// header, or fullscreen): a pill with the badge's icon and name (device pixels,
    /// premultiplied, transparent around the pill). See [`crate::origin_tag`].
    pub fn render_tag(&mut self, badge: Badge, scale_milli: u32) -> Option<Image> {
        let scale = scale_milli as f32 / 1000.0;
        let rtl = self.rtl();
        let label = self.labels.text(Label::Badge(badge));
        let (s4, s8) = (Space::S4.points(), Space::S8.points());
        let spec = TextSpec::new(TypeSize::S13).overflow(Overflow::Ellipsis);
        let mut env = PaintEnv::new(self.lang, self.theme);
        env.scale = scale;
        let room = crate::origin_tag::MAX_TEXT;
        let text_w = {
            let mut probe = Canvas::new(1, 1, PixelFormat::Rgba8).ok()?;
            let mut painter = Painter::new(&mut probe, &mut self.resources, env);
            painter.layout(&label, spec, Some(room)).width.min(room)
        };
        let (w, h) = (
            s8 + size::ICON_SMALL + s4 + text_w + s8,
            crate::origin_tag::HEIGHT,
        );
        let px = |v: f32| ((v * scale).round() as u32).max(1);
        let mut canvas = Canvas::new(px(w), px(h), PixelFormat::Rgba8).ok()?;
        let mut painter = Painter::new(&mut canvas, &mut self.resources, env);
        let pill = ultar_ui::Rect::new(0.0, 0.0, w, h);
        painter.fill(pill, Some(Radius::Round), painter.color(ColorRole::Line));
        let inner = ultar_ui::Rect::new(
            size::BORDER,
            size::BORDER,
            w - 2.0 * size::BORDER,
            h - 2.0 * size::BORDER,
        );
        painter.fill(inner, Some(Radius::Round), painter.color(ColorRole::Raised));
        let ink = painter.color(ColorRole::TextMuted);
        let icon_x = if rtl { w - s8 - size::ICON_SMALL } else { s8 };
        let icon = ultar_ui::Rect::new(icon_x, 0.0, size::ICON_SMALL, h);
        painter.icon(
            badge.icon(),
            icon,
            size::ICON_SMALL,
            QuarterTurns::None,
            ink,
        );
        let text_x = if rtl { s8 } else { s8 + size::ICON_SMALL + s4 };
        let layout = painter.layout(&label, spec, Some(room));
        painter.text(
            &layout,
            ultar_ui::Rect::new(text_x, 0.0, text_w, h),
            TextAlign::Center,
            ink,
        );
        let bgra: Vec<u8> = canvas
            .data()
            .chunks_exact(4)
            .flat_map(|p| {
                // straight RGBA to premultiplied BGRA
                let a = u16::from(p[3]);
                let m = |c: u8| ((u16::from(c) * a + 127) / 255) as u8;
                [m(p[2]), m(p[1]), m(p[0]), p[3]]
            })
            .collect();
        Image::from_bytes(canvas.width(), canvas.height(), &bgra, false)
    }
}

/// Logical edge of a display number card (drawn 2.5 times enlarged).
pub const NUMBER_CARD: f32 = 64.0;
/// Enlargement of the display number card.
pub const NUMBER_ZOOM: f32 = 2.5;

impl DecorRenderer {
    /// Renders the card with a display's number (`display.identify`):
    /// a raised card with the number in the largest type size, enlarged.
    pub fn render_number(&mut self, number: u8, scale_milli: u32) -> Option<Image> {
        let scale = scale_milli as f32 / 1000.0 * NUMBER_ZOOM;
        let edge = (NUMBER_CARD * scale).round() as u32;
        let mut canvas = Canvas::new(edge.max(1), edge.max(1), PixelFormat::Bgrx8).ok()?;
        let mut env = PaintEnv::new(self.lang, self.theme);
        env.scale = scale;
        let mut painter = Painter::new(&mut canvas, &mut self.resources, env);
        let card = ultar_ui::Rect::new(0.0, 0.0, NUMBER_CARD, NUMBER_CARD);
        painter.fill(card, None, painter.color(ColorRole::Raised));
        let edge_line = ultar_ui::Rect::new(0.0, NUMBER_CARD - 4.0, NUMBER_CARD, 4.0);
        painter.fill(edge_line, None, painter.color(ColorRole::Accent));
        let spec = TextSpec::new(TypeSize::S28);
        let layout = painter.layout(&number.to_string(), spec, Some(NUMBER_CARD));
        let text = painter.color(ColorRole::Text);
        painter.text(&layout, card, TextAlign::Center, text);
        Image::from_bytes(canvas.width(), canvas.height(), canvas.data(), true)
    }
}

/// Draws one title bar button (hover/press fill, icon; restore = two
/// squares when maximised).
fn draw_button(
    painter: &mut Painter<'_>,
    key: &TitleKey,
    button: Button,
    r: Rect,
    text_role: ColorRole,
    rtl: bool,
) {
    let rect = ultar_ui::Rect::new(r.x as f32, r.y as f32, r.w as f32, r.h as f32);
    let active = key.hover == Some(button) || key.pressed == Some(button);
    let mut icon_role = text_role;
    if active {
        let fill = if button == Button::Close {
            ColorRole::Danger
        } else {
            ColorRole::Hover
        };
        // Boards: a rounded control (radius 8), not a square block.
        painter.fill(rect, Some(Radius::Control), painter.color(fill));
        if button == Button::Close {
            icon_role = ColorRole::Ground;
        }
    }
    let icon = match button {
        Button::Minimize => IconId::Min,
        Button::Maximize => IconId::Max,
        Button::Close => IconId::Close,
    };
    let color = painter.color(icon_role);
    painter.icon(icon, rect, size::ICON_SMALL, QuarterTurns::None, color);
    if button == Button::Maximize && key.maximized {
        // Restore = two squares (DESKTOP-SPEC §4): the second square
        // one border step up and towards the end.
        let shift = 2.0 * size::BORDER * 2.0;
        let dx = if rtl { -shift } else { shift };
        let second = ultar_ui::Rect::new(rect.x + dx, rect.y - shift, rect.w, rect.h);
        painter.icon(
            icon,
            second,
            size::ICON_SMALL - 2.0 * shift,
            QuarterTurns::None,
            color,
        );
    }
}

/// Converts a toolkit colour to a premultiplied pixel.
pub fn to_pixel(c: ultar_ui::Color) -> u32 {
    let a = u32::from(c.a);
    let pm = |v: u8| (u32::from(v) * a + 127) / 255;
    a << 24 | pm(c.r) << 16 | pm(c.g) << 8 | pm(c.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_sit_at_the_end_and_mirror_in_rtl() {
        let ltr = buttons(400, false);
        assert_eq!(ltr[0], (Button::Close, Rect::new(364, 4, 32, 32)));
        assert_eq!(ltr[2], (Button::Minimize, Rect::new(292, 4, 32, 32)));
        let rtl = buttons(400, true);
        assert_eq!(rtl[0], (Button::Close, Rect::new(4, 4, 32, 32)));
        assert_eq!(rtl[2], (Button::Minimize, Rect::new(76, 4, 32, 32)));
    }

    #[test]
    fn hit_testing() {
        let h = |x, y| hit(400, 300, x, y, true, true, false);
        assert_eq!(h(200, 20), Some(Part::Title));
        assert_eq!(h(380, 20), Some(Part::Button(Button::Close)));
        assert_eq!(
            hit(400, 300, 20, 20, true, true, true),
            Some(Part::Button(Button::Close))
        );
        assert_eq!(h(200, 200), Some(Part::Content));
        assert_eq!(h(-3, 150), Some(Part::Border(4)));
        assert_eq!(h(402, 150), Some(Part::Border(8)));
        assert_eq!(h(200, 303), Some(Part::Border(2)));
        assert_eq!(h(-3, 303), Some(Part::Border(6)));
        assert_eq!(h(200, -3), Some(Part::Border(1)));
        assert_eq!(h(-30, 150), None);
        assert_eq!(hit(400, 300, -3, 150, false, false, false), None);
        assert_eq!(
            hit(400, 300, 200, 10, false, false, false),
            Some(Part::Content)
        );
    }

    #[test]
    fn title_bars_render_with_tokens() {
        let mut r = DecorRenderer::new(Lang::Ar, ThemeKind::Dark).unwrap();
        assert!(r.rtl());
        let key = TitleKey {
            width: 400,
            scale_milli: 1000,
            title: "الملفات".into(),
            focused: true,
            hover: Some(Button::Close),
            pressed: None,
            maximized: true,
            unresponsive: false,
            secure: false,
            badge: None,
        };
        let img = r.render(&key).unwrap();
        assert_eq!((img.width(), img.height()), (400, 40));
        // Close (hovered, danger) sits on the left in Arabic.
        let danger = to_pixel(
            PaintEnv::new(Lang::Ar, ThemeKind::Dark)
                .palette()
                .get(ColorRole::Danger),
        );
        // Inside the rounded close button (4..36), not in its corner or beside it.
        assert_eq!(img.pixel(8, 20), Some(danger));
        assert_ne!(img.pixel(4, 4), Some(danger));
        assert_ne!(img.pixel(2, 20), Some(danger));
        assert_ne!(img.pixel(380, 20), Some(danger));
        let doubled = r
            .render(&TitleKey {
                scale_milli: 2000,
                width: 800,
                ..key.clone()
            })
            .unwrap();
        assert_eq!(doubled.height(), 80);
        let en = DecorRenderer::new(Lang::En, ThemeKind::Light).unwrap();
        assert!(!en.rtl());
        assert!(en.shadow_alpha() < r.shadow_alpha());
        assert_eq!(to_pixel(ultar_ui::Color::rgba(255, 0, 0, 128)), 0x8080_0000);
        assert_eq!(r.ground() >> 24, 0xff);
    }

    /// Every pixel of `a` in the box that differs from `b`.
    fn changed(a: &Image, b: &Image, xs: std::ops::Range<i32>) -> Vec<u32> {
        (0..40)
            .flat_map(|y| xs.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| a.pixel(x, y) != b.pixel(x, y))
            .filter_map(|(x, y)| a.pixel(x, y))
            .collect()
    }

    /// The security header (S21): shield and "Ultar asks" at the start, in the protected
    /// colour; only close is drawn.
    #[test]
    fn system_dialogs_carry_the_security_header() {
        let mut r = DecorRenderer::new(Lang::Ar, ThemeKind::Dark).unwrap();
        let key = TitleKey {
            width: 400,
            scale_milli: 1000,
            title: "كلمة المرور".into(),
            focused: true,
            hover: None,
            pressed: None,
            maximized: false,
            unresponsive: false,
            secure: true,
            badge: None,
        };
        let secure = r.render(&key).unwrap();
        let plain = r
            .render(&TitleKey {
                secure: false,
                ..key.clone()
            })
            .unwrap();
        // Arabic: the start is on the physical right, the buttons left.
        // (anti-aliased ink: green clearly above red, as the protected colour is)
        let green =
            |p: &u32| (p >> 8 & 0xff) > (p >> 16 & 0xff) + 0x30 && (p >> 8 & 0xff) > (p & 0xff);
        assert!(green(&r.protected()));
        let mark = changed(&secure, &plain, 300..400);
        assert!(
            mark.iter().filter(|p| green(p)).count() > 10,
            "shield and words in the protected colour"
        );
        // Minimise and maximise are not drawn (only close).
        assert!(!changed(&secure, &plain, 40..120).is_empty());
    }

    /// The origin badge (S22) is drawn at the start, never in the protected colour; a
    /// window without one keeps the plain bar.
    #[test]
    fn origin_badges_sit_at_the_start() {
        for (lang, rtl) in [(Lang::Ar, true), (Lang::En, false)] {
            let mut r = DecorRenderer::new(lang, ThemeKind::Dark).unwrap();
            let key = TitleKey {
                width: 400,
                scale_milli: 1000,
                title: "WhatsApp".into(),
                focused: true,
                hover: None,
                pressed: None,
                maximized: false,
                unresponsive: false,
                secure: false,
                badge: Some(Badge::Android),
            };
            let badged = r.render(&key).unwrap();
            let plain = r
                .render(&TitleKey {
                    badge: None,
                    ..key.clone()
                })
                .unwrap();
            let start = if rtl { 300..400 } else { 0..100 };
            let pill = changed(&badged, &plain, start);
            assert!(pill.len() > 50, "{lang:?}: badge drawn");
            assert!(!pill.contains(&r.protected()), "{lang:?}: not green");
        }
    }
}
