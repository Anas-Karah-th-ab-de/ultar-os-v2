//! Input routing: pointer focus and grabs, keyboard focus and shortcuts,
//! touch contacts. A client only ever gets events for its own surfaces,
//! with coordinates relative to them.

use super::{ClientId, Placed, State, SurfaceKey};
use crate::decor::{self, Button, Part};
use crate::geom::Rect;

use ultar_hal::{InputEvent, InputEventKind, PointerButton};
use ultar_surface::proto::{Event, Modifiers, FIXED_ONE};

/// The primary button's Linux code.
pub const BTN_PRIMARY: u16 = 0x110;
/// The secondary button's Linux code.
pub const BTN_SECONDARY: u16 = 0x111;
/// Least opacity (of 255) a pixel needs to take input: fainter pixels are
/// not really seen by the user and belong to what is below.
pub const HIT_ALPHA: u32 = 32;
/// Points the pointer must travel before a title press becomes a move.
const DRAG_START: f64 = 4.0;

/// What the pointer is doing with a button held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerGrab {
    /// Pressed on content: events go to that surface until release.
    Implicit(SurfaceKey),
    /// Pressed on a title bar, not moved far yet.
    TitlePress {
        /// The window.
        key: SurfaceKey,
        /// Where the press happened.
        start: (f64, f64),
    },
    /// Moving a window; offset from pointer to frame origin.
    Move {
        /// The window.
        key: SurfaceKey,
        /// Offset.
        offset: (f64, f64),
    },
    /// Resizing a window.
    Resize {
        /// The window.
        key: SurfaceKey,
        /// Edges (bits of `ResizeEdges`).
        edges: u8,
        /// Pointer at the start.
        start: (f64, f64),
        /// Frame at the start.
        frame: Rect,
    },
    /// Pressed on a title bar button.
    Button {
        /// The window.
        key: SurfaceKey,
        /// The button.
        button: Button,
    },
    /// Dragging data offered by a client.
    Drag(ClientId),
}

impl PointerGrab {
    /// The client the grab belongs to.
    pub fn client(&self) -> Option<ClientId> {
        Some(match self {
            PointerGrab::Implicit(k)
            | PointerGrab::TitlePress { key: k, .. }
            | PointerGrab::Move { key: k, .. }
            | PointerGrab::Resize { key: k, .. }
            | PointerGrab::Button { key: k, .. } => k.client,
            PointerGrab::Drag(c) => *c,
        })
    }
}

/// The surface under the pointer and what part of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointerFocus {
    /// The surface.
    pub key: SurfaceKey,
    /// Content or decoration part.
    pub part: Part,
}

/// Pointer state.
#[derive(Clone, Debug)]
pub struct Pointer {
    /// Position (logical points).
    pub x: f64,
    /// Position (logical points).
    pub y: f64,
    /// What is under it.
    pub focus: Option<PointerFocus>,
    /// Buttons held.
    pub held: u8,
    /// Active grab.
    pub grab: Option<PointerGrab>,
    /// Last title bar press (for double click).
    pub(super) last_title: Option<(SurfaceKey, u64)>,
    /// Where a dragged window would snap.
    pub snap_preview: Option<Rect>,
    /// Speed of relative devices (`Request::ConfigurePointer`; 0 = as reported).
    pub speed: i8,
    /// Scroll deltas are reversed (`Request::ConfigurePointer`).
    pub natural_scroll: bool,
    /// The right button is the primary one (`pointer.primary_button` = `right`).
    pub swap_buttons: bool,
    /// Edge of the pointer image (`pointer.size`, `accessibility.large_pointer`).
    pub size: ultar_surface::proto::PointerSize,
    /// Milliseconds between two clicks of a double click (`accessibility.double_click_ms`).
    pub double_click_ms: u16,
    /// The acceleration profile and its last motion time (`pointer.acceleration`).
    pub accel: super::Acceleration,
    /// Last input was touch (pointer hidden).
    pub hidden: bool,
    /// Touch contacts and the surface each one belongs to.
    pub(super) touches: std::collections::HashMap<u32, SurfaceKey>,
}

impl Default for Pointer {
    /// The defaults of the settings schema.
    fn default() -> Self {
        Pointer {
            x: 0.0,
            y: 0.0,
            focus: None,
            held: 0,
            grab: None,
            last_title: None,
            snap_preview: None,
            speed: 0,
            natural_scroll: false,
            swap_buttons: false,
            size: ultar_surface::proto::PointerSize::Normal,
            double_click_ms: ultar_surface::proto::DEFAULT_DOUBLE_CLICK_MS,
            accel: super::Acceleration::default(),
            hidden: false,
            touches: std::collections::HashMap::new(),
        }
    }
}

pub(super) fn fixed(v: f64) -> i32 {
    (v * f64::from(FIXED_ONE))
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// How far the pointer moves per reported unit: speed 0 is 1, every 5 steps double or halve
/// it (-10 a quarter, 10 four times).
pub fn speed_factor(speed: i8) -> f64 {
    2f64.powf(f64::from(speed.clamp(-10, 10)) / 5.0)
}

fn button_code(b: PointerButton) -> u16 {
    match b {
        PointerButton::Primary => BTN_PRIMARY,
        PointerButton::Secondary => 0x111,
        PointerButton::Middle => 0x112,
        PointerButton::Other(c) => c,
    }
}

impl State {
    /// Routes one input event.
    pub fn input(&mut self, event: &InputEvent) {
        // input on dark screens only lights them (state/idle.rs); devices coming and going
        // are no input of a person
        let person = !matches!(
            event.kind,
            InputEventKind::DeviceAdded | InputEventKind::DeviceRemoved
        );
        if person && self.session.manage.idle.on_input(self.now) {
            return;
        }
        match event.kind {
            InputEventKind::PointerMotion { dx, dy } => {
                let accel = self.pointer.accel.factor(dx, dy, event.time_us);
                let factor = speed_factor(self.pointer.speed) * accel;
                let (x, y) = (
                    self.pointer.x + f64::from(dx) * factor,
                    self.pointer.y + f64::from(dy) * factor,
                );
                self.pointer_to(x, y);
            }
            InputEventKind::PointerAbsolute { x, y } => {
                let (x, y) = self.absolute(x, y);
                self.pointer_to(x, y);
            }
            InputEventKind::PointerButton { button, pressed } => {
                let code = button_code(button);
                // The right button primary (left-handed): the two buttons are swapped
                // everywhere – decorations, grabs and what the clients are told.
                let code = match (self.pointer.swap_buttons, code) {
                    (true, BTN_PRIMARY) => BTN_SECONDARY,
                    (true, BTN_SECONDARY) => BTN_PRIMARY,
                    _ => code,
                };
                self.pressed_by_hand();
                self.button(code, pressed)
            }
            InputEventKind::Scroll { dx, dy } => {
                let sign = if self.pointer.natural_scroll {
                    -1.0
                } else {
                    1.0
                };
                self.scroll(sign * f64::from(dx), sign * f64::from(dy))
            }
            InputEventKind::Key { code, state } => {
                self.keyboard.events = self.keyboard.events.wrapping_add(1);
                self.key_helper_input(code, state, event.time_us);
            }
            InputEventKind::TouchDown { slot, x, y } => self.touch_down(u32::from(slot), x, y),
            InputEventKind::TouchMove { slot, x, y } => self.touch_move(u32::from(slot), x, y),
            InputEventKind::TouchUp { slot } => self.touch_up(u32::from(slot)),
            InputEventKind::TouchCancel => self.touch_cancel(),
            InputEventKind::DeviceAdded | InputEventKind::DeviceRemoved => {}
        }
    }

    /// Maps a normalised absolute position onto the primary output.
    pub(super) fn absolute(&self, x: u16, y: u16) -> (f64, f64) {
        let r = self
            .layout
            .primary()
            .map_or(Rect::new(0, 0, 1, 1), |o| o.logical_rect());
        (
            f64::from(r.x) + f64::from(x) * f64::from(r.w) / 65536.0,
            f64::from(r.y) + f64::from(y) * f64::from(r.h) / 65536.0,
        )
    }

    /// The topmost surface at a logical point and the part hit. Fully
    /// transparent pixels are not hit (they belong to what is below);
    /// nothing below a system dialog is hit (it is modal).
    pub fn hit_test(&self, x: f64, y: f64) -> Option<(SurfaceKey, Part, Rect)> {
        let (px, py) = (x.floor() as i32, y.floor() as i32);
        let rtl = self.rtl();
        for placed in self.input_scene().iter().rev() {
            if let Some(i) = placed.window {
                let w = &self.windows[i];
                let f = w.frame;
                let resizable = (w.floating() || w.snap.is_some()) && !w.secure;
                let part = decor::hit(f.w, f.h, px - f.x, py - f.y, w.decorated(), resizable, rtl);
                let part = match part {
                    Some(Part::Button(b)) if w.framed() && b != Button::Close => Some(Part::Title),
                    // behind the file choice its app waits for: a press only raises both
                    Some(Part::Content) if self.picker_over(w.key.client).is_some() => {
                        Some(Part::Title)
                    }
                    other => other,
                };
                if let Some(part) = part {
                    if part != Part::Content || self.solid_at(placed, x, y) {
                        return Some((w.key, part, placed.content));
                    }
                }
                if w.secure {
                    return None;
                }
            } else if placed.content.contains(px, py)
                && self.solid_at(placed, x, y)
                && self.picker_over(placed.key.client).is_none()
            {
                // the edge line of a hidden panel stands for the whole panel
                let whole = self
                    .hidden_edge(placed.key)
                    .and(self.layer_rect(placed.key));
                return Some((placed.key, Part::Content, whole.unwrap_or(placed.content)));
            }
        }
        None
    }

    /// False where the surface's pixel at a logical point is (nearly)
    /// transparent: opacity below [`HIT_ALPHA`].
    fn solid_at(&self, placed: &Placed, x: f64, y: f64) -> bool {
        let Some(s) = self.surface(placed.key) else {
            return false;
        };
        if s.opaque || self.panel_hidden(placed.key) {
            return true;
        }
        let Some(img) = s.image.as_ref() else {
            return false;
        };
        let c = self.whole(placed);
        let ix = (x - f64::from(c.x)) * f64::from(img.width()) / f64::from(c.w.max(1));
        let iy = (y - f64::from(c.y)) * f64::from(img.height()) / f64::from(c.h.max(1));
        img.pixel(ix.floor() as i32, iy.floor() as i32)
            .is_some_and(|p| p >> 24 >= HIT_ALPHA)
    }

    /// The point of a surface's content that is drawn at a logical point ([`State::whole`]).
    pub(super) fn point_on(&self, key: SurfaceKey, (x, y): (f64, f64)) -> Option<(i32, i32)> {
        let whole = match self.window_index(key) {
            Some(i) => self.windows[i].content(),
            None => self.layer_whole(key)?,
        };
        Some((fixed(x - f64::from(whole.x)), fixed(y - f64::from(whole.y))))
    }

    pub(super) fn surface_point(&self, key: SurfaceKey) -> Option<(i32, i32)> {
        self.point_on(key, (self.pointer.x, self.pointer.y))
    }

    pub(super) fn damage_cursor(&mut self) {
        self.damage_cursor_sized(self.pointer.size);
    }

    /// Damages the area a pointer image of `size` covers (the old size too when the
    /// size changes, so a shrinking pointer leaves no trace).
    pub(super) fn damage_cursor_sized(&mut self, size: ultar_surface::proto::PointerSize) {
        // The magnifier scales the output around the pointer: every move of the
        // pointer (or change of its image) redraws the whole magnified view.
        if self.session.visual.zoom_active() {
            self.damage_all();
            return;
        }
        if self.config.cursor && !self.pointer.hidden {
            let (x, y) = (self.pointer.x, self.pointer.y);
            let r = crate::cursor::cursor_rect_of(self.session.cursor.shown(), x, y, size);
            self.damage_logical(r);
        }
    }

    /// Moves the pointer to a logical position (clamped to the outputs).
    pub fn pointer_to(&mut self, x: f64, y: f64) {
        let before = (self.pointer.x, self.pointer.y);
        let free = self.pointer.grab.is_none();
        self.pointer_go(x, y);
        self.pointer_moved(before, free && self.pointer.grab.is_none());
    }

    fn pointer_go(&mut self, x: f64, y: f64) {
        let b = self.layout.bounds();
        self.damage_cursor();
        self.pointer.hidden = false;
        self.pointer.x = x.clamp(f64::from(b.x), f64::from(b.max_x() - 1).max(f64::from(b.x)));
        self.pointer.y = y.clamp(f64::from(b.y), f64::from(b.max_y() - 1).max(f64::from(b.y)));
        self.damage_cursor();
        let (px, py) = (self.pointer.x, self.pointer.y);
        if self.edge_move(super::phone::Contact::Pointer, px, py) {
            return;
        }
        match self.pointer.grab {
            Some(PointerGrab::Implicit(key)) => self.send_motion(key),
            Some(PointerGrab::TitlePress { key, start }) => {
                let moved = (self.pointer.x - start.0).hypot(self.pointer.y - start.1);
                if moved >= DRAG_START {
                    self.begin_move_at(key, Some(start));
                }
            }
            Some(PointerGrab::Move { key, offset }) => self.drag_window(key, offset),
            Some(PointerGrab::Resize {
                key,
                edges,
                start,
                frame,
            }) => self.drag_resize(key, edges, start, frame),
            Some(PointerGrab::Button { key, button }) => self.hover_button(key, Some(button)),
            Some(PointerGrab::Drag(_)) => self.drag_motion(),
            None => self.update_hover(),
        }
    }

    fn send_motion(&mut self, key: SurfaceKey) {
        if let Some((x, y)) = self.surface_point(key) {
            self.send(
                key.client,
                Event::PointerMotion {
                    surface: key.surface,
                    x,
                    y,
                },
            );
        }
    }

    pub(super) fn update_hover(&mut self) {
        let hit = self.hit_test(self.pointer.x, self.pointer.y);
        let new = hit.map(|(key, part, _)| super::input::PointerFocus { key, part });
        let old = self.pointer.focus;
        let old_content = old.filter(|f| f.part == Part::Content).map(|f| f.key);
        let new_content = new.filter(|f| f.part == Part::Content).map(|f| f.key);
        if old_content != new_content {
            if let Some(k) = old_content {
                self.send(k.client, Event::PointerLeave { surface: k.surface });
            }
            if let Some(k) = new_content {
                if let Some((x, y)) = self.surface_point(k) {
                    self.send(
                        k.client,
                        Event::PointerEnter {
                            surface: k.surface,
                            x,
                            y,
                        },
                    );
                }
            }
        } else if let Some(k) = new_content {
            self.send_motion(k);
        }
        let hover = |f: Option<PointerFocus>| match f.map(|f| f.part) {
            Some(Part::Button(b)) => f.map(|f| (f.key, b)),
            _ => None,
        };
        if hover(old) != hover(new) {
            if let Some((k, _)) = hover(old) {
                self.hover_button(k, None);
            }
            if let Some((k, b)) = hover(new) {
                self.hover_button(k, Some(b));
            }
        }
        self.pointer.focus = new;
    }

    pub(super) fn hover_button(&mut self, key: SurfaceKey, button: Option<Button>) {
        let over = self.hit_test(self.pointer.x, self.pointer.y);
        let Some(i) = self.window_index(key) else {
            return;
        };
        let shown = match (button, over) {
            (Some(b), Some((k, Part::Button(h), _))) if k == key && h == b => Some(b),
            _ => None,
        };
        if self.windows[i].title.buttons.hover != shown {
            self.windows[i].title.buttons.hover = shown;
            let f = self.windows[i].frame;
            self.damage_logical(Rect::new(f.x, f.y, f.w, decor::TITLEBAR));
        }
    }

    /// Records a user action serial for a client and pings it if needed.
    pub(super) fn user_serial(&mut self, client: ClientId) -> u32 {
        let serial = self.next_serial();
        let now = self.now;
        let ping = self.next_serial();
        let mut send_ping = false;
        if let Some(c) = self.clients.get_mut(&client) {
            c.remember_serial(serial, now);
            if c.ping.is_none() {
                c.ping = Some((ping, now));
                send_ping = true;
            }
        }
        if send_ping {
            self.send(client, Event::Ping { serial: ping });
        }
        serial
    }

    pub(super) fn button(&mut self, code: u16, pressed: bool) {
        let gesture = super::phone::Contact::Pointer;
        if self.session.hold.is_some() {
            // a click lets go of a window held from its menu and does nothing else
            if pressed {
                self.end_hold(true);
            }
            return;
        }
        if pressed {
            self.pointer.held = self.pointer.held.saturating_add(1);
            // Phone mode: a mouse drag from a screen edge is the shell's gesture too.
            let (x, y) = (self.pointer.x, self.pointer.y);
            let first = self.pointer.held == 1 && self.pointer.grab.is_none();
            if first
                && code == BTN_PRIMARY
                && !self.pointer.hidden
                && self.edge_begin(gesture, x, y)
            {
                return;
            }
            if self.pointer.held == 1 && self.pointer.grab.is_none() {
                self.press(code);
                return;
            }
        } else {
            self.pointer.held = self.pointer.held.saturating_sub(1);
            if self.edge_end(gesture) {
                return;
            }
        }
        let grab = self.pointer.grab;
        if let Some(PointerGrab::Implicit(key)) = grab {
            let serial = self.user_serial(key.client);
            self.send(
                key.client,
                Event::PointerButton {
                    surface: key.surface,
                    button: code,
                    pressed,
                    serial,
                },
            );
        }
        if self.pointer.held == 0 {
            self.release(grab);
        }
    }

    /// A window may have opened or gone under the resting pointer: who is there now hears of the
    /// pointer before a button or the wheel. Toolkits drop a press on a surface the pointer never
    /// entered (the first click on a new window was lost).
    fn meet_pointer(&mut self) {
        let hit = self.hit_test(self.pointer.x, self.pointer.y);
        if self.pointer.focus != hit.map(|(key, part, _)| PointerFocus { key, part }) {
            self.update_hover();
        }
    }

    fn press(&mut self, code: u16) {
        self.meet_pointer();
        let hit = self.hit_test(self.pointer.x, self.pointer.y);
        self.shell_press(hit.map(|h| h.0));
        let Some((key, part, _)) = hit else {
            return;
        };
        let on_top = self.is_raised(key);
        if self.window_index(key).is_some() && (self.focus != Some(key) || !on_top) {
            self.user_focus(key);
        }
        let super_held = self.keyboard.modifiers & Modifiers::SUPER != 0;
        let grab = match part {
            Part::Content if super_held && self.window_index(key).is_some() => {
                self.begin_move(key);
                return;
            }
            Part::Content => {
                let serial = self.user_serial(key.client);
                self.send(
                    key.client,
                    Event::PointerButton {
                        surface: key.surface,
                        button: code,
                        pressed: true,
                        serial,
                    },
                );
                PointerGrab::Implicit(key)
            }
            Part::Title if code == BTN_PRIMARY => {
                if self.title_double_click(key) {
                    return;
                }
                PointerGrab::TitlePress {
                    key,
                    start: (self.pointer.x, self.pointer.y),
                }
            }
            Part::Title | Part::Button(_) if code == BTN_SECONDARY => {
                self.ask_window_menu(key, Some((self.pointer.x, self.pointer.y)));
                return;
            }
            Part::Button(button) if code == BTN_PRIMARY => {
                self.hover_button(key, Some(button));
                PointerGrab::Button { key, button }
            }
            Part::Border(edges) if code == BTN_PRIMARY => self.resize_grab(key, edges),
            _ => return,
        };
        self.pointer.grab = Some(grab);
    }

    pub(super) fn scroll(&mut self, dx: f64, dy: f64) {
        if self.pointer.grab.is_none() {
            self.meet_pointer();
        }
        let target = match self.pointer.grab {
            Some(PointerGrab::Implicit(k)) => Some(k),
            _ => self
                .pointer
                .focus
                .filter(|f| f.part == Part::Content)
                .map(|f| f.key),
        };
        if let Some(k) = target {
            let line = f64::from(ultar_ui::tokens::size::SCROLL_LINE);
            let event = Event::PointerAxis {
                surface: k.surface,
                dx: fixed(dx * line),
                dy: fixed(dy * line),
            };
            self.send(k.client, event);
        }
    }
}
