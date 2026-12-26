//! Toplevel windows: mapping, configure, states, snapping, focus.

use super::window::{content_of, Window};
use super::{ClientId, State, SurfaceKey};
use crate::decor::TITLEBAR;
use crate::geom::Rect;
use crate::output::DisplayMode;
use crate::wm::{self, Snap};
use ultar_surface::proto::{Configure, Event, OutputId, Role, WindowState};

/// Share of the work area a new window gets when the app has no wish.
const NEW_WINDOW_SHARE: (i32, i32) = (3, 5);
/// How long an app that was asked to close a window is taken to be closing it: time to ask "Save
/// the changes?" and to save. What the launcher makes of an end within it: `ultar-launcher`,
/// `windows.rs`.
const CLOSING_MS: u64 = 60_000;

/// Where a system dialog stands on the phone: it covers the work area under its trusted title bar
/// and shows its question as a sheet from the bottom edge (docs/archiv/ui/mesh.md §2.4). The work
/// area is drawn in by the ring's width, so the security frame is seen on all four sides (UI plan
/// §3.3) – not cut off by the screen's edges.
pub(super) fn in_ring(work: Rect) -> Rect {
    let t = crate::decor_marks::FRAME.ceil() as i32;
    Rect::new(work.x + t, work.y + t, work.w - 2 * t, work.h - 2 * t)
}

impl State {
    /// Index of the window of a surface.
    pub fn window_index(&self, key: SurfaceKey) -> Option<usize> {
        self.windows.iter().position(|w| w.key == key)
    }

    /// The output a window is on (most of its frame), else the primary; mirrors show that one.
    pub fn window_output(&self, frame: Rect) -> Option<OutputId> {
        if self.layout.mode() == DisplayMode::Mirror {
            return self.layout.primary().map(|o| o.id);
        }
        let best = self
            .layout
            .enabled()
            .map(|o| {
                (
                    o.id,
                    frame.intersect(&o.logical_rect()).map_or(0, |r| r.area()),
                )
            })
            .max_by_key(|&(_, area)| area)
            .filter(|&(_, area)| area > 0)
            .map(|(id, _)| id);
        best.or_else(|| self.layout.primary().map(|o| o.id))
    }

    /// The area windows may use on an output: without the panels that are shown and above the
    /// keyboard on the screen.
    pub fn work_area(&self, output: OutputId) -> Rect {
        self.above_keyboard(self.free_area(output), output)
    }

    /// An output without the panels that are shown (a panel hidden in place reserves nothing,
    /// `panel_hide.rs`), whether or not the keyboard on the screen is there.
    pub(super) fn free_area(&self, output: OutputId) -> Rect {
        let Some(o) = self.layout.get(output) else {
            return Rect::new(0, 0, 1, 1);
        };
        let panels = self.panels_on(output).into_iter();
        panels.fold(o.logical_rect(), |area, (edge, size)| {
            layers::reserve(area, edge, size, self.rtl())
        })
    }

    pub(super) fn create_toplevel(&mut self, key: SurfaceKey) {
        let secure = self
            .surface(key)
            .is_some_and(|s| s.role == Role::SystemDialog);
        let id = self.next_window_id();
        let mut window = Window::new(key, id, self.new_window_workspace(secure));
        window.secure = secure;
        let at = self.stack_end(secure);
        self.windows.insert(at, window);
        if self.put_expected(key) {
            return;
        }
        self.place_unmapped(key);
        if let Some(i) = self.window_index(key) {
            if self.session.shell.phone.on && !secure {
                self.phone_window(i);
            }
        }
    }

    /// The frame of a window that has no content yet: the usual share of the work area, its
    /// content no smaller than the least size the app asked for (and the frame never larger
    /// than the work area), centred and cascaded. Called when the toplevel is created and
    /// again when the app states its size limits or takes over its header before its first
    /// frame: a window opens large enough for what the app says it needs instead of cutting
    /// it off. A window that draws its own header has the title bar's room in its content.
    pub(super) fn place_unmapped(&mut self, key: SurfaceKey) {
        if let Some((i, frame)) = self.first_frame(key) {
            self.windows[i].pending = None;
            self.windows[i].frame = frame;
            self.windows[i].back.frame = frame;
            self.configure_window(i, frame);
        }
    }

    /// The window of `key` with the frame it opens with; `None`: it has content already, or
    /// another shape than a free window.
    pub(super) fn first_frame(&self, key: SurfaceKey) -> Option<(usize, Rect)> {
        let i = self.window_index(key)?;
        let w = &self.windows[i];
        if w.mapped || w.state != WindowState::Normal || w.snap.is_some() || w.place.bare {
            return None;
        }
        if w.secure {
            return self.dialog_frame(key).map(|frame| (i, frame));
        }
        let own = if w.decorated() { 0 } else { TITLEBAR };
        let work = self.work_area(self.layout.primary()?.id);
        let size = (
            work.w * NEW_WINDOW_SHARE.0 / NEW_WINDOW_SHARE.1,
            (work.h - TITLEBAR) * NEW_WINDOW_SHARE.0 / NEW_WINDOW_SHARE.1 + own,
        );
        let limits = self.surface(key).map(|s| s.limits).unwrap_or_default();
        let (w, h) = wm::clamp_size(size.0, size.1, limits.min, limits.max, work);
        let frame = if let Some(wish) = self.windows[i].place.wish {
            self.kept_frame(key, wish)
        } else {
            wm::place_new(work, w, h - own, TITLEBAR, i)
        };
        Some((i, frame))
    }

    /// The frame of a system dialog: in the middle, as large as its program says the question
    /// needs (without a word: half of a usual window) and never larger than the work area. Until
    /// 25.12.2026 always half a window: on 1280 × 800 it cut off the answers. The keyboard on the
    /// screen pushes it up as far as it reaches over it.
    ///
    /// On a phone it covers the work area under its trusted title bar ([`in_ring`]).
    fn dialog_frame(&self, key: SurfaceKey) -> Option<Rect> {
        let output = self.layout.primary()?.id;
        let work = self.work_area(output);
        if self.session.shell.phone.on {
            return Some(in_ring(work));
        }
        let free = self.free_area(output);
        let room = Rect::new(work.x, work.y, work.w, work.h - TITLEBAR);
        let half = |side: i32| side * NEW_WINDOW_SHARE.0 / NEW_WINDOW_SHARE.1 / 2;
        let limits = self.surface(key).map(|s| s.limits).unwrap_or_default();
        let wish = match limits.min {
            (0, 0) => (half(free.w), half(free.h - TITLEBAR)),
            (w, h) => (w as i32, h as i32),
        };
        let (w, h) = wm::clamp_size(wish.0, wish.1, limits.min, limits.max, room);
        let h = h + TITLEBAR;
        let (x, y) = (free.x + (free.w - w) / 2, free.y + (free.h - h) / 2);
        Some(Rect::new(x, y.min(work.max_y() - h), w, h))
    }

    /// The question of a system dialog that is shown needs another size than it had, or the work
    /// area changed (the keyboard on the screen took its room).
    pub(super) fn fit_dialog(&mut self, key: SurfaceKey) {
        let shown = |i: &usize| self.windows[*i].secure && self.windows[*i].mapped;
        let Some(i) = self.window_index(key).filter(shown) else {
            return;
        };
        let Some(frame) = self.dialog_frame(key) else {
            return;
        };
        let asked = self.windows[i]
            .pending
            .map_or(self.windows[i].frame, |p| p.1);
        if (frame.w, frame.h) != (asked.w, asked.h) {
            self.configure_window(i, frame);
        } else if frame != asked {
            // the same size: its program has nothing to draw anew
            self.move_frame(i, frame.x, frame.y);
        }
    }

    /// Where a new window goes whose first picture has another size than it was offered (programs of
    /// other systems bring their own): in the middle for that size, and on the screen as a whole when
    /// it fits. `None`: it took the size, or its place is given – kept by the person, a system dialog.
    fn place_of_own_size(&self, index: usize, cw: i32, ch: i32) -> Option<(i32, i32)> {
        let w = &self.windows[index];
        let free = w.floating() && w.state == WindowState::Normal && w.snap.is_none();
        if !free || w.secure || w.place.bare || w.place.wish.is_some() {
            return None;
        }
        let h = ch + if w.decorated() { TITLEBAR } else { 0 };
        let offered = w.pending.map_or(w.frame, |p| p.1);
        if (offered.w, offered.h) == (cw, h) {
            return None;
        }
        let work = self.work_area(self.layout.primary()?.id);
        let frame = wm::place_new(work, cw, h - TITLEBAR, TITLEBAR, index);
        Some((frame.x, frame.y))
    }

    /// Sends a configure for the window at `index` asking for `frame`.
    pub(super) fn configure_window(&mut self, index: usize, frame: Rect) {
        let Some(w) = self.windows.get(index) else {
            return;
        };
        let (key, state) = (w.key, w.state);
        let content = content_of(frame, w.decorated());
        let scale = self
            .window_output(frame)
            .and_then(|o| self.layout.get(o))
            .map_or(1000, |o| o.scale_milli);
        let activated = self.focus == Some(key);
        let rtl = self.rtl();
        let serial = self.next_serial();
        if let Some(s) = self.surface_mut(key) {
            s.configure_sent = serial;
            s.configure_scales.push((serial, scale));
            if s.configure_scales.len() > 16 {
                s.configure_scales.remove(0);
            }
        }
        self.windows[index].pending = Some((serial, frame));
        let event = Event::Configure(Configure {
            surface: key.surface,
            serial,
            width: content.w.max(1) as u32,
            height: content.h.max(1) as u32,
            scale_milli: scale,
            state,
            activated,
            rtl,
        });
        self.send(key.client, event);
    }

    /// After a commit of a toplevel: map it, or adopt the geometry the
    /// client acknowledged. Returns the content origin for damage.
    pub(super) fn window_committed(&mut self, key: SurfaceKey) -> Option<Rect> {
        let index = self.window_index(key)?;
        let (size, acked) = {
            let s = self.surface(key)?;
            (s.logical_size(), s.configure_acked)
        };
        let Some((cw, ch)) = size else {
            // Detached: unmap.
            let area = self.windows[index].painted_area();
            self.windows[index].mapped = false;
            self.damage_logical(area);
            if self.windows[index].secure {
                self.damage_all();
            }
            return None;
        };
        let before = self.windows[index].painted_area();
        let was_mapped = self.windows[index].mapped;
        let own = (!was_mapped)
            .then(|| self.place_of_own_size(index, cw, ch))
            .flatten();
        let w = &mut self.windows[index];
        let mut origin = (w.frame.x, w.frame.y);
        if let Some((serial, target)) = w.pending {
            if acked >= serial {
                origin = (target.x, target.y);
                w.pending = None;
            }
        }
        origin = own.unwrap_or(origin);
        let title = if w.decorated() { TITLEBAR } else { 0 };
        w.frame = Rect::new(origin.0, origin.1, cw, ch + title);
        w.mapped = true;
        if w.floating() && w.state == WindowState::Normal {
            w.back.frame = w.frame;
        }
        let after = w.painted_area();
        if was_mapped && before != after {
            self.damage_logical(before);
        }
        if !was_mapped {
            self.damage_logical(after);
            self.window_mapped(index);
            return None;
        }
        if before != after {
            self.damage_logical(after);
            return None;
        }
        Some(self.windows[index].content())
    }

    /// A window appeared: system dialogs and windows of the app the user
    /// works with (or with an activation token) get the focus, in front; any other
    /// window opens behind the one in use (keys stay where the user typed).
    fn window_mapped(&mut self, index: usize) {
        let w = &mut self.windows[index];
        let (key, secure) = (w.key, w.secure);
        let grant = w.activate_on_map.take();
        let token = grant.is_some_and(|g| self.session.valid(&g, self.now));
        if secure {
            self.damage_all();
        }
        let choice = self.picker_may_focus(key);
        if secure || token || choice || self.may_take_focus(key.client) {
            self.focus_window(key);
        } else {
            self.put_behind(index);
        }
    }

    /// What comes without the person's sign never covers what somebody is typing in: the window
    /// goes right behind the one in use and waits there until somebody turns to it – the bar
    /// marks its app (`ShellWindow::waiting`).
    fn put_behind(&mut self, index: usize) {
        let Some(front) = self.in_use().filter(|&front| front != index) else {
            return;
        };
        let mut window = self.windows.remove(index);
        window.place.waiting = true;
        let area = window.painted_area();
        let below = if index < front { front - 1 } else { front };
        // (never among those that stay on top)
        let below = below.min(self.stack_end(false));
        self.windows.insert(below, window);
        self.damage_logical(area);
    }

    /// Index of the window in use; with a choice of a file (`picker.rs`) in front, of the
    /// window of the app that waits for it.
    fn in_use(&self) -> Option<usize> {
        let front = self.window_index(self.focus?)?;
        let asker = self.windows[front].picker.as_ref().map(|p| p.asker);
        let waits = |w: &Window| w.visible() && self.uid_of(w.key.client) == asker;
        let app = asker.and_then(|_| self.windows[..front].iter().rposition(waits));
        app.or(Some(front))
    }

    /// Moves the keyboard focus (sends focus events, re-renders the title
    /// bars, offers the clipboard to a newly focused client). With
    /// `keyboard.per_window` the window left keeps its layout and the one
    /// entered gets its own back.
    pub fn set_focus(&mut self, key: Option<SurfaceKey>) {
        let key = key.map(|k| self.picker_over(k.client).unwrap_or(k));
        if self.focus == key {
            return;
        }
        let old = self.focus;
        if self.keyboard.per_window {
            if let Some(i) = old.and_then(|k| self.window_index(k)) {
                self.windows[i].layout = Some(self.keyboard.layout_index);
            }
            if let Some(i) = key.and_then(|k| self.window_index(k)) {
                let remembered = self.windows[i].layout;
                if let Some(l) = remembered.filter(|l| *l < self.config.layouts.len()) {
                    self.keyboard.layout_index = l;
                }
            }
        }
        self.focus = key;
        self.session.focus_serial = self.next_serial();
        self.flash_tag(key);
        for (k, focused) in [(old, false), (key, true)] {
            let Some(k) = k else { continue };
            self.send(
                k.client,
                Event::KeyboardFocus {
                    surface: k.surface,
                    focused,
                },
            );
            if let Some(i) = self.window_index(k) {
                self.windows[i].place.waiting &= !focused;
                let frame = self.windows[i]
                    .pending
                    .map_or(self.windows[i].frame, |p| p.1);
                self.configure_window(i, frame);
                let title = Rect::new(frame.x, frame.y, frame.w, TITLEBAR);
                self.damage_logical(title);
            }
        }
        if let Some(k) = key {
            if old.map(|o| o.client) != Some(k.client) {
                let mimes = self.transfers.selection_mimes();
                self.send(k.client, Event::SelectionOffer { mimes });
                // another device's entry names its device for the new window too
                if let Some(origin) = self.transfers.selection_origin(self.now) {
                    self.send(k.client, Event::SelectionOrigin(Some(origin)));
                }
            }
        }
        self.update_ime();
    }

    /// Focuses the topmost visible window (after the focused one went); one that is only kept
    /// on top comes after the others.
    pub(super) fn focus_topmost(&mut self) {
        let visible = || self.windows.iter().rev().filter(|w| w.visible());
        let next = visible()
            .find(|w| !w.place.on_top)
            .or_else(|| visible().next())
            .map(|w| w.key);
        self.set_focus(next);
    }

    /// Changes the state of a window (the compositor decides; the client
    /// draws the new size when it gets the configure).
    pub fn set_window_state(&mut self, index: usize, state: WindowState, snap: Option<Snap>) {
        self.set_state_by(index, state, snap, true);
    }

    /// Changes the state; `by_user` is false for an app's own request (a
    /// restored window then gets the focus only if it may take it, else it comes back
    /// behind the one in use). System dialogs stay as they are.
    pub(super) fn set_state_by(
        &mut self,
        index: usize,
        state: WindowState,
        snap: Option<Snap>,
        by_user: bool,
    ) {
        let Some(w) = self.windows.get(index).filter(|w| !w.secure) else {
            return;
        };
        let (key, old_state, frame) = (w.key, w.state, w.frame);
        if state == WindowState::Minimized {
            return self.put_away(index);
        }
        let Some(output) = self.window_output(frame) else {
            return;
        };
        let w = &mut self.windows[index];
        if w.floating() && old_state == WindowState::Normal {
            w.back.frame = frame;
        }
        let area = w.painted_area();
        w.state = state;
        w.snap = if state == WindowState::Normal {
            snap
        } else {
            None
        };
        // The look changes at once (shadow, corners, title bar), the size
        // only when the app has drawn it.
        let restyled = w.painted_area();
        self.damage_logical(restyled);
        let target = match (state, snap) {
            (WindowState::Maximized, _) => self.maximized_area(index, output),
            (WindowState::Fullscreen, _) => {
                self.layout.get(output).map_or(frame, |o| o.logical_rect())
            }
            (_, Some(s)) => wm::snap_rect(s, self.work_area(output)),
            _ => self.windows[index].back.frame,
        };
        self.damage_logical(area);
        self.configure_window(index, target);
        if state == WindowState::Fullscreen && self.focus == Some(key) {
            self.flash_tag(Some(key));
        }
        if old_state == WindowState::Minimized {
            if by_user || self.may_take_focus(key.client) {
                self.focus_window(key);
            } else {
                self.put_behind(index);
            }
        }
    }

    /// Minimises the window at `index`; one that waited behind the window in use does no more.
    fn put_away(&mut self, index: usize) {
        let w = &mut self.windows[index];
        if w.picker.is_some() {
            return; // the app that asked waits behind it
        }
        let (key, area) = (w.key, w.painted_area());
        w.back.state = w.state;
        w.state = WindowState::Minimized;
        w.place.waiting = false;
        self.damage_logical(area);
        if self.focus == Some(key) {
            self.focus_topmost();
        }
    }

    /// Restores a minimised window (dock click, Alt+Tab).
    pub fn unminimize(&mut self, index: usize) {
        if let Some(w) = self.windows.get(index) {
            if w.state == WindowState::Minimized {
                let (state, snap) = (w.back.state, w.snap);
                self.set_window_state(index, state, snap);
            }
        }
    }

    /// Marks the windows of a client as (not) responding.
    pub(super) fn set_unresponsive(&mut self, client: ClientId, unresponsive: bool) {
        let mut changed = Vec::new();
        for w in self.windows.iter_mut().filter(|w| w.key.client == client) {
            if w.unresponsive != unresponsive {
                w.unresponsive = unresponsive;
                changed.push(Rect::new(w.frame.x, w.frame.y, w.frame.w, TITLEBAR));
            }
        }
        for r in changed {
            self.damage_logical(r);
        }
    }

    /// Asks the app to close the window (title bar close, Alt+F4).
    pub fn request_close(&mut self, key: SurfaceKey) {
        if let Some(i) = self.window_index(key) {
            self.windows[i].place.closing_until = self.now + CLOSING_MS;
        }
        self.send(
            key.client,
            Event::CloseRequested {
                surface: key.surface,
            },
        );
    }

    /// Removes a surface (window or layer) and its damage.
    pub(super) fn destroy_surface(&mut self, key: SurfaceKey) {
        self.session.manage.idle.forget(key);
        if let Some(i) = self.window_index(key) {
            let w = self.windows.remove(i);
            self.session.cursor.forget(key);
            if w.visible() {
                self.damage_logical(w.painted_area());
            }
            if w.secure {
                self.damage_all();
            }
        }
        if let Some(area) = self.layer_rect(key) {
            self.damage_logical(area);
        }
        self.layers.retain(|k| *k != key);
        self.shell_surface_gone(key);
        self.drag_surface_gone(key);
        let charge = self.surface(key).map_or(0, |s| s.charge());
        if let Some(c) = self.clients.get_mut(&key.client) {
            c.surfaces.remove(&key.surface);
            c.bytes = c.bytes.saturating_sub(charge);
        }
        if self.pointer.focus.is_some_and(|f| f.key == key) {
            self.pointer.focus = None;
        }
        if self.focus == Some(key) {
            self.focus = None;
            self.focus_topmost();
        }
    }
}

use super::layers;
