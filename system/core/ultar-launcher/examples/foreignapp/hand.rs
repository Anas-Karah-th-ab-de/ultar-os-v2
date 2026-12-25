//! `foreignapp --hand`: somebody else works the app. The QEMU driver
//! (`tools/kern-test/foreign-fenster.py`) clicks and types on the screen of the machine and asks
//! here, a line at a time on the console, what the screen cannot show:
//!
//! * `wer` – the processes of the app's cell by name; without any, how the launcher saw it end;
//! * `zu` – waits until the app has ended by itself (its window was closed);
//! * `weiter` – the driver is done; the launcher stops the app, if it still runs.

use crate::world::{self, World};
use std::io::BufRead;
use std::time::Duration;

/// How long an app has to end after its window was closed.
const CLOSING: Duration = Duration::from_secs(60);

/// Gives the app to the driver until it says `weiter`.
pub fn over(world: &World) {
    println!("FOREIGN-APP: HAND {}", world.id());
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        match line.trim() {
            "wer" => println!("FOREIGN-APP: WER {}", who(world)),
            "zu" => {
                let ended = world::poll(CLOSING, || world.cell_pids().is_empty());
                let state = if ended { "ended" } else { "still runs" };
                println!("FOREIGN-APP: ZU {state}: {}", names(world).join(" "));
            }
            "weiter" => return,
            _ => {}
        }
    }
}

fn who(world: &World) -> String {
    let names = names(world);
    if names.is_empty() {
        return format!("nobody ({:?})", world.app());
    }
    names.join(" ")
}

fn names(world: &World) -> Vec<String> {
    let mut names: Vec<String> = world.cell_pids().into_iter().map(world::comm).collect();
    names.sort_unstable();
    names
}
