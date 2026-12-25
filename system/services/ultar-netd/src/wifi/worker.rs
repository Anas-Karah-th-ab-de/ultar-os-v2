//! The Wi-Fi cards on their own thread: it sleeps in `poll` on the radios'
//! sockets, the DHCP sockets and a wake-up socket until the next deadline,
//! and tells the service loop whenever a connection changed.

use super::cards::{Card, Cards};
use super::cards_host::Hosting;
use super::core::Command;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Longest sleep without anything due.
const IDLE_MS: u64 = 60_000;

/// Called with the new state of every card, and of the hotspot's network.
pub type OnChange = Box<dyn Fn(Vec<Card>, Option<Hosting>) + Send>;

/// The service's side of the worker.
pub struct WifiHandle {
    tx: Sender<Command>,
    wake: Arc<Mutex<UnixStream>>,
    stop: Arc<AtomicBool>,
}

impl WifiHandle {
    /// Hands a command to the worker; when it has ended the command is
    /// answered as refused.
    pub fn send(&self, command: Command) {
        if let Err(e) = self.tx.send(command) {
            e.0.refuse();
        }
        self.poke();
    }

    fn poke(&self) {
        if let Ok(mut w) = self.wake.lock() {
            let _ = w.write(&[1]);
        }
    }
}

impl Drop for WifiHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.poke();
    }
}

/// Starts the worker with `cards`; `changed` hears every new state (the first
/// right away).
pub fn start(cards: Cards, changed: OnChange) -> std::io::Result<WifiHandle> {
    let (tx, rx) = channel();
    let (wake_tx, wake_rx) = UnixStream::pair()?;
    wake_tx.set_nonblocking(true)?;
    wake_rx.set_nonblocking(true)?;
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    std::thread::Builder::new()
        .name("wifi".into())
        .stack_size(256 * 1024)
        .spawn(move || run(cards, &rx, wake_rx, &thread_stop, &changed))?;
    Ok(WifiHandle {
        tx,
        wake: Arc::new(Mutex::new(wake_tx)),
        stop,
    })
}

fn wait(cards: &Cards, wake: &UnixStream, ms: u64) {
    let timeout = Timespec {
        tv_sec: (ms / 1000) as i64,
        tv_nsec: ((ms % 1000) * 1_000_000) as i64,
    };
    let mut fds = vec![PollFd::new(wake, PollFlags::IN)];
    for fd in cards.fds() {
        fds.push(PollFd::from_borrowed_fd(fd, PollFlags::IN));
    }
    let _ = poll(&mut fds, Some(&timeout));
}

fn run(
    mut cards: Cards,
    rx: &Receiver<Command>,
    mut wake: UnixStream,
    stop: &AtomicBool,
    changed: &OnChange,
) {
    let started = Instant::now();
    let now = || started.elapsed().as_millis() as u64;
    let mut last = (cards.status(), cards.hosting());
    changed(last.0.clone(), last.1.clone());
    while !stop.load(Ordering::SeqCst) {
        let t = now();
        let due = cards
            .next_deadline()
            .map_or(IDLE_MS, |d| d.saturating_sub(t).min(IDLE_MS));
        wait(&cards, &wake, due);
        let mut buf = [0u8; 64];
        while matches!(wake.read(&mut buf), Ok(n) if n > 0) {}
        let t = now();
        for command in rx.try_iter() {
            cards.command(command, t);
        }
        cards.tick(t);
        let now = (cards.status(), cards.hosting());
        if now != last {
            changed(now.0.clone(), now.1.clone());
            last = now;
        }
    }
    cards.end();
}
