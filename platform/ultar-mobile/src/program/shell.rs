//! `ultar-mobile` on the compositor: the status bar (panel at the top), the navigation bar
//! (panel at the bottom), the home screen (background, between the bars) and, while open,
//! the quick settings, recent apps or search as a sheet over the home screen. Apps open as
//! windows between the bars; the bars stay.

mod pills;
mod starts;

use super::bus::Link;
use super::figure::Shape;
pub use super::person::run;
use super::sheet::Sheet;
use super::shown::Shown;
use super::{local_now, ms_to_minute, screen_size, zone_offset, Options, ProgramError};
use crate::app::{apply_click, apply_swipe, Effect};
use crate::app_home::HomeAction;
use crate::click::Click;
use crate::model::{Mobile, Screen, WinAction, Window};
use crate::view::{self, metrics, Built, Part};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use ultar_hal_system::load::Sampler;
use ultar_i18n::Translator;
use ultar_shell_host::{Host, HostEvent};
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{
    Edge, Event, Request, Role, SurfaceId, SwipeEdge, WindowAction, WindowState,
};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::geom::{Point, Size};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};

/// Application id of the phone shell.
pub const APP_ID: &str = "org.ultar.mobile";
/// Longest wait of one turn (the bus is polled at least this often).
const TURN: Duration = Duration::from_millis(250);
/// How often the device card is read again.
const SAMPLE: Duration = Duration::from_secs(5);

/// The surfaces of the shell.
#[derive(Debug)]
pub(super) struct Surfaces {
    pub(super) status: SurfaceId,
    nav: SurfaceId,
    home: SurfaceId,
    pub(super) sheet: Option<Sheet>,
    /// The helper's figure.
    pub(super) figure: Option<Shape>,
    /// The small surfaces below the status bar (`shell/pills.rs`).
    pills: pills::Pills,
}

/// The running phone shell.
pub struct ShellProgram {
    pub(super) host: Host<Shown>,
    /// The state (tests, diagnosis).
    pub model: Mobile,
    pub(super) env: PaintEnv,
    pub(super) tr: Translator,
    link: Option<Link>,
    pub(super) s: Surfaces,
    pub(super) built: BTreeMap<SurfaceId, Built>,
    pub(super) screen: Size,
    sampler: Sampler,
    sampled: Instant,
    /// Seconds east of UTC of the time zone (read again every minute).
    offset: i32,
    /// Where the person's arrangement of the home screen is kept.
    pub(super) home_file: Option<std::path::PathBuf>,
    /// The starts on their way, and the sign for windows others open for the person.
    starts: starts::Starts,
}

impl std::fmt::Debug for ShellProgram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShellProgram")
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

impl ShellProgram {
    /// Connects to the compositor and the bus and shows the bars and the home screen.
    pub fn start(options: &Options) -> Result<ShellProgram, ProgramError> {
        let mut host: Host<Shown> = Host::connect(&options.compositor, APP_ID)?;
        let theme = if options.light {
            ThemeKind::Light
        } else {
            ThemeKind::Dark
        };
        let mut env = PaintEnv::new(options.lang, theme);
        let mut tr = crate::i18n::translator_or_keys(options.lang);
        let screen = screen_size(host.client.outputs());
        let (mut model, home_file) = first_model(options);
        let mut link = options.bus.as_deref().and_then(Link::connect);
        if let Some(link) = link.as_mut() {
            link.start_look(theme).put(&mut env, &mut tr);
            link.load(&mut model, &tr, host.client.outputs());
        }
        let offset = zone_offset(link.as_ref().map_or(super::tz::DEFAULT, Link::zone));
        model.now = local_now(offset);
        let blank = || -> Result<Shown, ProgramError> {
            let ui = Ui::new(env, InputMode::Touch, Size::new(1.0, 1.0), tr.clone())?;
            Ok(Shown::new(ui, &Built::default()))
        };
        let panel = |edge, size| WindowConfig::with_role(Role::Panel { edge, size }, "", false);
        let status = host.open(&panel(Edge::Top, metrics::status() as u32), blank()?, None)?;
        let nav = host.open(&panel(Edge::Bottom, metrics::nav() as u32), blank()?, None)?;
        // Phone mode: apps fill the space between the bars without title bars, and the
        // compositor reports the edge swipes (the window list came with the welcome).
        host.client.send(&Request::SetPhoneMode { on: true })?;
        let bg = WindowConfig::with_role(Role::Background, "", false);
        let home = host.open(&bg, blank()?, None)?;
        let mut shell = ShellProgram {
            starts: starts::Starts::new(link.as_ref().map(|link| &link.client)),
            host,
            model,
            env,
            tr,
            link,
            s: Surfaces {
                status,
                nav,
                home,
                sheet: None,
                figure: None,
                pills: Default::default(),
            },
            built: BTreeMap::new(),
            screen,
            sampler: Sampler::default(),
            sampled: Instant::now(),
            offset,
            home_file,
        };
        shell.sample();
        shell.show()?;
        Ok(shell)
    }

    /// Runs until `stop` says so or the compositor goes.
    pub fn run(&mut self, stop: &dyn Fn() -> bool) -> Result<(), ProgramError> {
        while !stop() {
            self.turn()?;
        }
        Ok(())
    }

    /// One turn: compositor events, the bus, the clock.
    pub fn turn(&mut self) -> Result<(), ProgramError> {
        let wait = self
            .starts
            .signs
            .rest(Duration::from_millis(ms_to_minute()).min(TURN));
        let mut changed = false;
        for event in self.host.dispatch(Some(wait))? {
            changed |= self.event(event)?;
        }
        if let Some(link) = self.link.as_mut() {
            changed |= link.poll(&mut self.model, &self.tr);
        }
        self.serve_starts();
        self.send_signs();
        let next = crate::app_leave::look(&mut self.model);
        self.effects(&next);
        changed |= !next.is_empty();
        // A notice of the mesh ends by itself.
        let shown = self.model.mesh.notice_at(self.model.now_ms);
        self.model.now_ms = super::now_ms();
        changed |= shown != self.model.mesh.notice_at(self.model.now_ms);
        let now = local_now(self.offset);
        if now != self.model.now {
            let zone = self.link.as_ref().map_or(super::tz::DEFAULT, Link::zone);
            self.offset = zone_offset(zone);
            self.model.now = local_now(self.offset);
            changed = true;
        }
        if self.sampled.elapsed() >= SAMPLE {
            changed |= self.sample();
        }
        if std::mem::take(&mut self.model.launcher.dirty) {
            if let Some(file) = &self.home_file {
                crate::model::home::save(
                    file,
                    &self.model.launcher.layout,
                    &self.model.launcher.dock,
                );
            }
        }
        if changed {
            self.show()?;
        }
        self.show_helper()?;
        self.host.draw()?;
        Ok(())
    }

    /// Says whose home screen this is once the bars and the home screen have their first
    /// picture (`person.rs`).
    pub(super) fn tell_drawn(&mut self, person: &Option<String>) {
        let drawn = [self.s.status, self.s.nav, self.s.home].iter().all(|id| {
            let surface = self.host.surface(*id);
            surface.is_some_and(|s| s.window.configure().is_some())
        });
        if drawn {
            self.link.iter_mut().for_each(|l| l.drawn_for(person));
        }
    }

    /// The accounts that were removed, when that was said anew.
    pub(super) fn removed(&self) -> Vec<String> {
        self.link.as_ref().map_or_else(Vec::new, Link::removed)
    }

    /// Passes the recording marks on to the compositor, which draws them over everything
    /// (rule R8: the shell has the right `ui.shell`, no app has).
    fn send_signs(&mut self) {
        if let Some(sensors) = self.model.status.signs.take_change() {
            if self
                .host
                .client
                .send(&Request::SensorMarks { sensors })
                .is_err()
            {
                // not told: try again on the next turn
                self.model.status.signs.sent = None;
            }
        }
    }

    fn sample(&mut self) -> bool {
        self.sampled = Instant::now();
        let (cpu, ram) = self.sampler.sample();
        let before = (self.model.status.cpu, self.model.status.ram);
        self.model.status.cpu = cpu.unwrap_or(before.0);
        self.model.status.ram = ram.unwrap_or(before.1);
        before != (self.model.status.cpu, self.model.status.ram)
    }

    /// A swipe over a surface: one that starts on the status bar comes from the top edge, one on
    /// the navigation bar from the bottom edge. `true` when the model changed.
    fn swiped(&mut self, id: SurfaceId, delta: Point) -> bool {
        let from = if id == self.s.status {
            Point::new(0.0, 0.0)
        } else if id == self.s.nav {
            Point::new(0.0, self.screen.h)
        } else {
            Point::new(0.0, self.screen.h / 2.0)
        };
        let rtl = self.env.direction == ultar_i18n::Direction::Rtl;
        let per = self.per_page();
        let at = (from, self.screen.h);
        let (changed, effects) = apply_swipe(&mut self.model, at, delta, rtl, per);
        self.effects(&effects);
        changed
    }

    /// Handles one event; `true` when the model changed.
    fn event(&mut self, event: HostEvent) -> Result<bool, ProgramError> {
        Ok(match event {
            HostEvent::Action(id, action) => self.action(id, &action),
            HostEvent::Swipe(id, delta) => self.swiped(id, delta),
            HostEvent::Resized(..) => true,
            HostEvent::Compositor(Event::WindowsChanged { windows }) => {
                self.link.iter_mut().for_each(|l| l.show(&windows));
                let list = windows
                    .into_iter()
                    .map(|w| Window {
                        id: w.id,
                        app: super::bus::shell_id(&w.app_id),
                        title: w.title,
                        minimized: w.state == WindowState::Minimized,
                        focused: w.focused,
                        waiting: w.waiting,
                    })
                    .collect();
                self.model.set_windows(list);
                true
            }
            // Phone mode: up from the bottom edge = home, held = recent apps, in from a side = back.
            HostEvent::Compositor(Event::EdgeSwipe { edge, held }) => {
                let click = match (edge, held) {
                    (SwipeEdge::Bottom, false) => Click::Home,
                    (SwipeEdge::Bottom, true) => Click::Recents,
                    (SwipeEdge::Side, _) => Click::Back,
                };
                self.click(click)
            }
            HostEvent::Compositor(Event::Output(_) | Event::OutputRemoved { .. }) => {
                self.screen = screen_size(self.host.client.outputs());
                true
            }
            HostEvent::Compositor(Event::ActivationToken { token }) => self.signed(token),
            // Locked: back on the home screen after the next unlock. Or something else came in
            // front of the sheet: an app over the whole screen, the window a viewer shows.
            HostEvent::Compositor(
                Event::SessionLocked { locked: true } | Event::ShellFocusLost { .. },
            ) => {
                self.model.go(Screen::Home);
                true
            }
            _ => false,
        })
    }

    fn action(&mut self, id: SurfaceId, action: &Action) -> bool {
        let Some(built) = self.built.get(&id) else {
            return false;
        };
        let node = action.node;
        match action.kind {
            ActionKind::ValueChanged(v) if Some(node) == built.brightness => {
                let v = v.clamp(0.0, 100.0) as u8;
                self.model.quick.brightness = v;
                self.effects(&[Effect::Brightness(v)]);
                false
            }
            ActionKind::ValueChanged(v) if Some(node) == built.volume => {
                let v = v.clamp(0.0, 100.0) as u8;
                self.model.quick.volume = v;
                self.effects(&[Effect::Volume(v)]);
                false
            }
            ActionKind::TextChanged if Some(node) == built.search => {
                let text = self
                    .host
                    .view(id)
                    .and_then(|ui| ui.text(node).ok())
                    .unwrap_or_default();
                self.model.query = text.to_owned();
                true
            }
            ActionKind::DragEnded { delta, target } => self.drag_ended(id, (node, delta, target)),
            ActionKind::TextChanged if Some(node) == built.ask => {
                let text = self.host.view(id).and_then(|ui| ui.text(node).ok());
                self.model.status.helper.typed(text.unwrap_or_default());
                false
            }
            ActionKind::Submitted if Some(node) == built.ask => self.click(Click::HelperSend),
            ActionKind::Submitted if Some(node) == built.wifi_password => self.join(id),
            ActionKind::Activated if built.click(node) == Some(&Click::WifiJoin) => self.join(id),
            ActionKind::Closed if self.model.power_menu => {
                self.model.power_menu = false;
                true
            }
            // A device of the choice (the radio group of the sheet).
            ActionKind::Selected(i) if Some(node) == built.targets => {
                self.click(Click::MeshChoose(i))
            }
            // A size of the helper's model card.
            ActionKind::Selected(i) if Some(node) == built.tiers => self.click(Click::ModelTier(i)),
            ActionKind::Activated | ActionKind::Toggled(_) => {
                let Some(click) = built.click(node).cloned() else {
                    return false;
                };
                self.click(click)
            }
            ref kind => {
                let meant = crate::app_home::action(built, node, kind);
                self.home_action(id, node, meant)
            }
        }
    }

    /// A drag on surface `id` ended: an app dropped on the home screen moves
    /// (`app_home::drop`), else a drag that means a click is that click.
    fn drag_ended(&mut self, id: SurfaceId, drag: (NodeId, Point, Option<NodeId>)) -> bool {
        if self.s.figure.as_ref().is_some_and(|figure| figure.id == id) {
            self.move_figure(drag.1);
            return false;
        }
        let Some(built) = self.built.get(&id) else {
            return false;
        };
        let rtl = self.env.direction == ultar_i18n::Direction::Rtl;
        let per = self.per_page();
        if let Some(changed) = crate::app_home::drop(&mut self.model, built, drag, rtl, per) {
            return changed;
        }
        let Some(click) = crate::app::drag_click(built.click(drag.0), drag.1) else {
            return false;
        };
        self.click(click)
    }

    /// The password step's "join" on surface `id`: the typed password leaves the field
    /// (wiped) straight into the one `net.join` call.
    fn join(&mut self, id: SurfaceId) -> bool {
        let field = self.built.get(&id).and_then(|b| b.wifi_password);
        let Some((ui, field)) = self.host.view_mut(id).zip(field) else {
            return false;
        };
        let typed = ui.text(field).unwrap_or_default().to_owned();
        let _ = ui.set_text(field, "");
        let mut effects = Vec::new();
        let changed = crate::app::join_typed(&mut self.model, typed, &mut effects);
        self.effects(&effects);
        changed
    }

    /// Where the node of `click` is on the screen (points): the sheet first, then the bars,
    /// then the home screen (tests drive the touch screen with it).
    pub fn locate(&mut self, click: &Click) -> Option<ultar_ui::geom::Rect> {
        if let Some(rect) = self.locate_pill(click) {
            return Some(rect);
        }
        // A device of the choice is a card of the radio group, not a node of its own.
        if let Click::MeshChoose(i) = click {
            let sheet = self.s.sheet?.id;
            self.built.get(&sheet)?.targets?;
            let mut cards: Vec<_> = self
                .host
                .view_mut(sheet)?
                .a11y_tree()
                .into_iter()
                .filter(|n| n.role == ultar_ui::ui::Role::Radio && n.part.is_some())
                .collect();
            cards.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
            let r = cards.get(*i)?.rect;
            return Some(ultar_ui::geom::Rect::new(
                r.x,
                r.y + metrics::status(),
                r.w,
                r.h,
            ));
        }
        let order = [
            self.s.sheet.map(|sheet| sheet.id),
            Some(self.s.status),
            Some(self.s.nav),
            Some(self.s.home),
        ];
        for id in order.into_iter().flatten() {
            let Some(node) = self.built.get(&id).and_then(|b| b.node(click)) else {
                continue;
            };
            let r = self.host.view(id)?.rect(node)?;
            let dy = if self.s.sheet.is_some_and(|sheet| sheet.id == id) {
                metrics::status()
            } else if id == self.s.nav {
                self.screen.h - metrics::nav()
            } else {
                0.0
            };
            return Some(ultar_ui::geom::Rect::new(r.x, r.y + dy, r.w, r.h));
        }
        None
    }

    /// An action of the arranging (an app's menu, the folder's name); `true`: rebuild.
    fn home_action(&mut self, id: SurfaceId, node: NodeId, meant: Option<HomeAction>) -> bool {
        match meant {
            Some(HomeAction::Click(c)) => self.click(c),
            Some(HomeAction::Rename) => {
                let ui = self.host.view(id);
                let text = ui.and_then(|ui| ui.text(node).ok()).unwrap_or_default();
                let text = text.to_owned();
                crate::app_home::rename(&mut self.model, &text)
            }
            None => false,
        }
    }

    /// Carries out a click; `true` when the model changed.
    pub fn click(&mut self, click: Click) -> bool {
        if let Click::HelperExample(i) = click {
            return crate::app_helper::example(&mut self.model, i, &self.tr);
        }
        let mut effects = Vec::new();
        let per = self.per_page();
        let changed = apply_click(&mut self.model, click, per, &mut effects);
        self.effects(&effects);
        changed
    }

    fn effects(&mut self, effects: &[Effect]) {
        for e in effects {
            if let Effect::Window(window, action) = e {
                let action = match action {
                    WinAction::Activate => WindowAction::Activate,
                    WinAction::Minimize => WindowAction::Minimize,
                    WinAction::Close => WindowAction::Close,
                    WinAction::Back => WindowAction::Back,
                };
                let request = Request::WindowAction {
                    window: *window,
                    action,
                };
                let _ = self.host.client.send(&request);
            } else if let Effect::Invoke(_, _, sender) = e {
                self.starts.signs.pressed(sender.clone());
            } else if starts::opens_app(e) {
                self.start_signed(e);
            }
        }
        let Some(link) = &self.link else { return };
        for e in effects.iter().filter(|e| !starts::opens_app(e)) {
            match e {
                Effect::MeshSend { app, device } => {
                    // The window's title when the app has one (a document, a page), else its name.
                    let window = self.model.windows.iter().rev().find(|w| &w.app == app);
                    let title = match window.filter(|w| !w.title.is_empty()) {
                        Some(w) => w.title.clone(),
                        None => match self.model.app(app) {
                            Some(a) => a
                                .key
                                .as_ref()
                                .map_or_else(|| a.name.clone(), |k| self.tr.t(k).into_owned()),
                            None => app.clone(),
                        },
                    };
                    if let Some(outcome) = link.send(app, &title, device.clone()) {
                        self.model.mesh.sent(app, outcome, self.model.now_ms);
                        if self.model.mesh.choice.is_some() {
                            // The choice survives `go` (it is cleared only on other screens).
                            self.model.go(Screen::Mesh);
                        }
                    }
                }
                other => link.run(other, None),
            }
        }
    }

    /// The person's look (`ultar-look`) for every surface built from now on; the theme tile
    /// shows the theme in effect.
    fn follow_look(&mut self) {
        if let Some(link) = self.link.as_mut() {
            let before = self.tr.lang();
            link.look().put(&mut self.env, &mut self.tr);
            if self.tr.lang() != before {
                link.write_again();
            }
        }
        let dark = self.env.theme == ThemeKind::Dark;
        self.model
            .quick
            .set(crate::model::quick::Toggle::Dark, dark);
    }

    /// Builds every surface again; opens or closes the sheet.
    pub(super) fn show(&mut self) -> Result<(), ProgramError> {
        self.follow_look();
        let w = self.screen.w;
        let mut home = self.model.clone();
        home.screen = Screen::Home;
        home.power_menu = false;
        let (status, b) = self.new_tree(Size::new(w, metrics::status()), Part::Status)?;
        self.put(self.s.status, status, b);
        let (nav, b) = self.new_tree(Size::new(w, metrics::nav()), Part::Nav)?;
        self.put(self.s.nav, nav, b);
        let (bg, b) = {
            let mut ui = Ui::new(self.env, InputMode::Touch, self.screen, self.tr.clone())?;
            let built = view::build(&mut ui, &home, Part::Background)?;
            (ui, built)
        };
        self.put(self.s.home, bg, b);
        self.show_sheet()?;
        self.show_pills()
    }

    /// Apps on a page of the home screen's grid, as it was built last.
    fn per_page(&self) -> usize {
        let home = self.built.get(&self.s.home);
        home.map(|b| b.fit).unwrap_or_default().per_page()
    }

    fn put(&mut self, id: SurfaceId, ui: Ui, built: Built) {
        self.host.replace(id, Shown::new(ui, &built), None);
        self.built.insert(id, built);
    }
}

/// What the person kept: the arrangement of the home screen, and where the helper's figure stands.
pub(super) fn restore(model: &mut Mobile, file: Option<&std::path::Path>) {
    model.restore_home(file);
    let figure = crate::model::helper::figure_file(file);
    model.status.helper.figure.at = figure.and_then(|f| crate::model::helper::load_figure(&f));
}

/// The model at the start: unlocked, the person's arrangement of the home screen (and where it
/// is kept), no torch until the power service says.
fn first_model(options: &Options) -> (Mobile, Option<std::path::PathBuf>) {
    let mut model = Mobile::default();
    let file = crate::model::home::file(options.state.as_deref(), options.user.as_deref());
    restore(&mut model, file.as_deref());
    model.unlocked();
    model.hardware.torch = false;
    (model, file)
}
