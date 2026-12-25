//! WebKit behind [`Engine`]: the safe interface of `ultar-hal-wpe` (which holds the C layer and
//! every `unsafe` call into it) in the host's terms.

use crate::args::Args;
use crate::engine::{Engine, Happened, Picture};
use crate::input::Key;
use crate::{events, runtime};
use std::path::Path;
use ultar_hal_wpe::{Config, Frame, Pointer, Wpe};
use ultar_web::engine::page_ui::{EditCommand, PageAnswer};
use ultar_web::engine::{Filter, PointerInput, TabId};
use ultar_web::ipc::HostLink;

/// Starts WebKit for the options of the browser; `link` is watched for commands.
pub fn start(args: &Args, link: &HostLink) -> Result<Wpe, String> {
    let meminfo = ultar_hal_wpe::meminfo().unwrap_or_default();
    Wpe::start(&Config {
        profile: args.profile.as_deref(),
        filter: args.filter.as_deref(),
        proxy: args.proxy.as_deref(),
        direct: args.direct,
        spatial: args.spatial,
        socket: Some(link.fd()),
        memory_limit_mb: runtime::page_memory_limit_mb(&meminfo),
    })
}

impl Picture for Frame<'_> {
    fn width(&self) -> u32 {
        Frame::width(self)
    }

    fn height(&self) -> u32 {
        Frame::height(self)
    }

    fn copy_row(&self, y: u32, row: &mut [u8]) -> bool {
        Frame::copy_row(self, y, row)
    }
}

/// The browser's pointer input as the layer takes it.
fn pointer(input: PointerInput) -> Pointer {
    let (kind, button, x, y, dx, dy) = match input {
        PointerInput::Move { x, y } => (0, 0, x, y, 0.0, 0.0),
        PointerInput::Down { x, y, button } => (1, button, x, y, 0.0, 0.0),
        PointerInput::Up { x, y, button } => (2, button, x, y, 0.0, 0.0),
        PointerInput::Scroll { x, y, dx, dy } => (3, 0, x, y, dx, dy),
    };
    Pointer {
        kind,
        button: u32::from(button),
        x: f64::from(x),
        y: f64::from(y),
        dx: f64::from(dx),
        dy: f64::from(dy),
        modifiers: 0,
    }
}

impl Engine for Wpe {
    type Picture<'a> = Frame<'a>;

    fn iterate(&mut self, may_block: bool) {
        Wpe::iterate(self, may_block);
    }

    fn next(&mut self) -> Option<Happened> {
        loop {
            // a kind this host does not know is skipped
            if let Some(happened) = events::happened(self.next_event()?) {
                return Some(happened);
            }
        }
    }

    fn create_tab(&mut self, tab: TabId, private: bool) -> bool {
        self.tab_create(tab.0, private)
    }

    fn create_home_tab(&mut self, tab: TabId, gate: u16) -> bool {
        self.tab_create_home(tab.0, gate)
    }

    fn close_tab(&mut self, tab: TabId) {
        self.tab_close(tab.0);
    }

    fn load(&mut self, tab: TabId, address: &str) {
        self.tab_load(tab.0, address);
    }

    fn back(&mut self, tab: TabId) {
        self.tab_back(tab.0);
    }

    fn forward(&mut self, tab: TabId) {
        self.tab_forward(tab.0);
    }

    fn reload(&mut self, tab: TabId) {
        self.tab_reload(tab.0);
    }

    fn stop(&mut self, tab: TabId) {
        self.tab_stop(tab.0);
    }

    fn resize(&mut self, tab: TabId, width: u32, height: u32, scale: f32) {
        self.tab_resize(tab.0, width, height, f64::from(scale));
    }

    fn visible(&mut self, tab: TabId, visible: bool) {
        self.tab_visible(tab.0, visible);
    }

    fn pointer(&mut self, tab: TabId, input: PointerInput) {
        self.tab_pointer(tab.0, pointer(input));
    }

    fn key(&mut self, tab: TabId, key: Key) {
        let key = ultar_hal_wpe::Key {
            pressed: key.pressed,
            keycode: key.keycode,
            keyval: key.keyval,
            modifiers: key.modifiers,
        };
        self.tab_key(tab.0, key);
    }

    fn filter(&self) -> Filter {
        events::filter(Wpe::filter(self))
    }

    fn protection(&mut self, tab: TabId, on: bool) {
        self.tab_protection(tab.0, on);
    }

    fn zoom(&mut self, tab: TabId, percent: u16) {
        self.tab_zoom(tab.0, percent);
    }

    fn picture(&mut self, tab: TabId) -> Option<Frame<'_>> {
        self.tab_frame(tab.0)
    }

    fn picture_done(&mut self, tab: TabId) {
        self.tab_frame_done(tab.0);
    }

    fn answer_permission(&mut self, request: u32, allow: bool) {
        self.permission_answer(request, allow);
    }

    fn download_to(&mut self, id: u32, path: Option<&Path>) {
        self.download_destination(id, path);
    }

    fn cancel_download(&mut self, id: u32) {
        self.download_cancel(id);
    }

    fn answer_page(&mut self, request: u32, answer: &PageAnswer) {
        match answer {
            PageAnswer::Dialog { ok, text } => self.dialog_answer(request, *ok, text),
            PageAnswer::Choose(index) => self.options_answer(request, *index),
            PageAnswer::Files(paths) => {
                let paths: Vec<&Path> = paths.iter().map(Path::new).collect();
                self.files_answer(request, &paths);
            }
        }
    }

    fn edit(&mut self, tab: TabId, command: EditCommand) {
        self.tab_edit(tab.0, u32::from(command.code()));
    }

    fn insert(&mut self, tab: TabId, text: &str) {
        self.tab_insert(tab.0, text);
    }

    fn download(&mut self, tab: TabId, url: &str) {
        self.tab_download(tab.0, url);
    }
}
