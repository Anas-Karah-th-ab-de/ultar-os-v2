//! An app window of the viewed device: a text field and a button on a green ground.

use crate::display::Display;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::proto::{Request, WindowState};
use ultar_surface::ui::UiWindow;
use ultar_ui::event::ActionKind;
use ultar_ui::geom::Rect;
use ultar_ui::layout::{Flex, Padding};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{ColorRole, InputMode, Space, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::widgets::{Button, Label, TextField};
use ultar_ui::{Lang, Size};

/// What the app has got so far, and where its button is (points of the window).
#[derive(Clone, Default, Debug)]
pub struct Seen {
    pub text: String,
    pub presses: u32,
    pub button: Rect,
    pub size: (f32, f32),
}

pub struct App {
    seen: Arc<Mutex<Seen>>,
    orders: Sender<WindowState>,
    stop: Arc<AtomicBool>,
}

/// The window on the compositor at `socket` (a tree stays in its thread).
fn open(socket: &Path, title: &str) -> UiWindow {
    let client = Client::connect(socket, "org.ultar.editor").unwrap();
    let env = PaintEnv::new(Lang::En, ThemeKind::Dark);
    let tr = ultar_i18n::Translator::new(Lang::En);
    let mut ui = Ui::new(env, InputMode::Pointer, Size::new(420.0, 260.0), tr).unwrap();
    // green at every edge: the test finds the picture of the window by it
    ui.set_background(ColorRole::Success);
    let edge = Padding::all(Space::S24);
    ui.set_root_flex(Flex::column().padding(edge).gap(Space::S12));
    UiWindow::new(client, &WindowConfig::toplevel(title), ui).unwrap()
}

fn live(
    mut window: UiWindow,
    seen: &Mutex<Seen>,
    orders: &Receiver<WindowState>,
    stop: &AtomicBool,
) -> Option<()> {
    let ui = window.ui_mut();
    let root = ui.root();
    let field = ui.add(root, TextField::new(Label::data("Note"))).ok()?;
    let button = ui.add(root, Button::new(Label::data("Save"))).ok()?;
    while !stop.load(Ordering::SeqCst) {
        let actions = window.dispatch(Some(Duration::from_millis(20))).ok()?;
        if let Ok(state) = orders.try_recv() {
            let surface = window.window().surface();
            let set = Request::SetState { surface, state };
            window.client_mut().send(&set).ok()?;
        }
        let ui = window.ui_mut();
        ui.layout();
        let pressed = |a: &&ultar_ui::event::Action| {
            a.node == button && a.kind == ActionKind::Activated
        };
        let mut now = seen.lock().unwrap();
        now.presses += actions.iter().filter(pressed).count() as u32;
        now.text = ui.text(field).ok()?.to_owned();
        now.button = ui.rect(button)?;
        now.size = (ui.size().w, ui.size().h);
    }
    Some(())
}

impl App {
    /// Opens a window titled `title`.
    pub fn open(display: &Display, title: &str) -> App {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (orders, inbox) = channel();
        let (shared, flag) = (seen.clone(), stop.clone());
        let (socket, title) = (display.socket.clone(), title.to_owned());
        std::thread::spawn(move || live(open(&socket, &title), &shared, &inbox, &flag));
        App { seen, orders, stop }
    }

    pub fn seen(&self) -> Seen {
        self.seen.lock().unwrap().clone()
    }

    /// The person here makes the window as large as the screen, or small again.
    pub fn set(&self, state: WindowState) {
        self.orders.send(state).unwrap();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}
