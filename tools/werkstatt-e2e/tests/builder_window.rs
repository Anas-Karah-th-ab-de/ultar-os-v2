//! The App-Builder's own window (OFFEN-PLAN 11.13): its program connects to a real compositor as
//! the launcher starts it, shows itself with text, and ends when its window is closed.

mod world;

use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use world::Screen;

/// The program, built if needed (a test of another package has no `CARGO_BIN_EXE_` for it).
fn program() -> PathBuf {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut build = Command::new(cargo);
    build.args(["build", "-q", "-p", "ultar-appbuilder", "--features", "gui"]);
    assert!(build.status().unwrap().success(), "the App-Builder builds");
    let exe = std::env::current_exe().unwrap();
    exe.ancestors().nth(2).unwrap().join("ultar-appbuilder")
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(120), "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_window_of_the_app_builder_shows_and_closes() {
    let program = program();
    let dir = world::dir("builder");
    let screen = Screen::new();
    let socket = dir.join("compositor.sock");
    screen.listen(&socket);
    let empty = screen.colours();
    let mut child = Command::new(program);
    child.env("ULTAR_COMPOSITOR_SOCKET", &socket);
    child.env("ULTAR_APP_DATA", dir.join("data"));
    child.env("ULTAR_LANG", "de");
    child.env_remove("ULTAR_BUS_SOCKET");
    let mut running = Running(child.spawn().unwrap());
    until("the window", || screen.shown());
    until("its text", || screen.colours() > empty + 20);
    assert!(running.0.try_wait().unwrap().is_none(), "it stays");
    screen.close();
    let mut ended = None;
    until("the end", || {
        ended = running.0.try_wait().unwrap();
        ended.is_some()
    });
    assert!(ended.unwrap().success());
    let _ = std::fs::remove_dir_all(&dir);
}
