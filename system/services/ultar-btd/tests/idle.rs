//! 4.2b: the stack thread sleeps while nothing is due - no 50 ms poll - and a wish of the
//! service wakes it at once. The controller answers every command (like `live.rs`); its
//! transport counts how often the thread waits. The whole program is measured in `process.rs`.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_btd::runner::{sleep_for, Stack, Transport, Wait, Waker, IDLE_MAX};
use ultar_btd::stack::hci::op;
use ultar_btd::stack::hid::NoInput;
use ultar_btd::stack::host::{Cmd, Config, CMD_MS};

fn evt(code: u8, params: &[u8]) -> Vec<u8> {
    [&[0x04, code, params.len() as u8][..], params].concat()
}

/// Answers every command at once. `wakes`: waits on the wake pipe like the real transports
/// (`false`: looks every 50 ms, as the trait's default did until 25.12.2026).
struct Answering {
    inbox: VecDeque<Vec<u8>>,
    waits: Arc<AtomicU32>,
    wakes: bool,
    /// What the first access takes: an Intel controller gets its firmware then.
    first: Duration,
    /// Its answers after that are not there before this.
    busy: Option<Instant>,
}

impl Answering {
    fn access(&mut self) {
        if !self.first.is_zero() {
            std::thread::sleep(std::mem::take(&mut self.first));
            self.busy = Some(Instant::now() + Duration::from_millis(100));
        }
    }

    /// The next answer, if it comes within `timeout`.
    fn answer(&mut self, timeout: Duration) -> Option<Vec<u8>> {
        let left = self
            .busy
            .map(|t| t.saturating_duration_since(Instant::now()));
        if left.is_some_and(|left| left > timeout) {
            return None;
        }
        std::thread::sleep(left.unwrap_or_default());
        self.busy = None;
        self.inbox.pop_front()
    }
}

impl Transport for Answering {
    fn read(&mut self, timeout: Duration) -> std::io::Result<Option<Vec<u8>>> {
        self.access();
        if let Some(p) = self.answer(timeout) {
            return Ok(Some(p));
        }
        std::thread::sleep(timeout);
        Ok(None)
    }

    fn write(&mut self, p: &[u8]) -> std::io::Result<()> {
        self.access();
        let opcode = u16::from_le_bytes([p[1], p[2]]);
        if opcode == op::READ_BD_ADDR {
            self.inbox
                .push_back(evt(0x0E, &[1, p[1], p[2], 0, 1, 2, 3, 4, 5, 6]));
        } else {
            self.inbox.push_back(evt(0x0E, &[1, p[1], p[2], 0]));
        }
        Ok(())
    }

    fn read_or_wake(&mut self, timeout: Option<Duration>, waker: &Waker) -> std::io::Result<Wait> {
        self.waits.fetch_add(1, Ordering::Relaxed);
        if !self.wakes {
            let wait = timeout
                .unwrap_or(Duration::MAX)
                .min(Duration::from_millis(50));
            return Ok(match self.read(wait)? {
                Some(p) => Wait::Packet(p),
                None => Wait::Timeout,
            });
        }
        if let Some(p) = self.answer(timeout.unwrap_or(Duration::MAX)) {
            return Ok(Wait::Packet(p));
        }
        Ok(if waker.wait(timeout)? {
            Wait::Woken
        } else {
            Wait::Timeout
        })
    }
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn spawn(wakes: bool, name: &str) -> (Stack, Arc<AtomicU32>, std::path::PathBuf) {
    spawn_told(wakes, name, Arc::default(), Duration::ZERO)
}

/// Like [`spawn`]; `told` counts how often the service would look, `first`: what the first access
/// takes.
fn spawn_told(
    wakes: bool,
    name: &str,
    told: Arc<AtomicU32>,
    first: Duration,
) -> (Stack, Arc<AtomicU32>, std::path::PathBuf) {
    let waits = Arc::new(AtomicU32::new(0));
    let t = Answering {
        inbox: VecDeque::new(),
        waits: waits.clone(),
        wakes,
        first,
        busy: None,
    };
    let dir = std::env::temp_dir().join(format!("btd-idle-{name}-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let stack = Stack::spawn(
        Box::new(t),
        dir.join("bonds"),
        Box::new(NoInput),
        Config::default(),
        Box::new(move || {
            told.fetch_add(1, Ordering::Relaxed);
        }),
    )
    .unwrap();
    until("ready", || stack.snapshot().ready);
    (stack, waits, dir)
}

#[test]
fn an_idle_stack_sleeps_and_a_wish_wakes_it_at_once() {
    let (stack, waits, dir) = spawn(true, "wake");
    // let the last answers settle, then count over 600 ms
    std::thread::sleep(Duration::from_millis(100));
    let before = waits.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(600));
    let idle = waits.load(Ordering::Relaxed) - before;
    assert!(idle <= 1, "{idle} waits in 600 ms while nothing is due");
    // a wish is answered without waiting for a timer (the answer would take up to a minute)
    let t = Instant::now();
    stack.command(Cmd::Scan(true)).unwrap();
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    until("scanning", || stack.snapshot().scanning);
    stack.command(Cmd::Scan(false)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_service_is_told_of_a_change_at_once_and_of_a_burst_once() {
    let told = Arc::new(AtomicU32::new(0));
    let (stack, _, dir) = spawn_told(true, "told", told.clone(), Duration::ZERO);
    until("told that it is ready", || told.load(Ordering::Relaxed) > 0);
    std::thread::sleep(Duration::from_millis(700));
    let before = told.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(told.load(Ordering::Relaxed), before, "nothing changed");
    let t = Instant::now();
    stack.command(Cmd::Scan(true)).unwrap();
    until("told of the scan", || {
        told.load(Ordering::Relaxed) == before + 1
    });
    // (not at the thread's next look, a minute later; a busy machine may take half a second)
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    // off and on many times and off in the end (what comes back within one round of the thread is no
    // change): at most the news of one and a half seconds
    for on in [&[false, true].repeat(10)[..], &[false]].concat() {
        stack.command(Cmd::Scan(on)).unwrap();
    }
    until("the last change is told too", || {
        std::thread::sleep(Duration::from_millis(700));
        let s = stack.snapshot();
        !s.scanning && told.load(Ordering::Relaxed) > before + 1
    });
    let more = told.load(Ordering::Relaxed) - before - 1;
    assert!(more <= 3, "told {more} times of one burst");
    // let go, the thread ends and says so
    let shared = stack.shared.clone();
    let so_far = told.load(Ordering::Relaxed);
    drop(stack);
    until("ended", || shared.lock().unwrap().ended);
    until("told of the end", || told.load(Ordering::Relaxed) > so_far);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The clock of the stack goes on with its thread. What begins after a rest begins now: on
/// 25.12.2026 it began when the thread had fallen asleep, a command counted as not answered before
/// it was out, and a scan after 20 s of rest ended at once.
#[test]
fn what_begins_after_a_rest_has_its_whole_time() {
    let (stack, _, dir) = spawn(true, "rest");
    std::thread::sleep(Duration::from_millis(CMD_MS + 500));
    stack.command(Cmd::Scan(true)).unwrap();
    until("scanning", || stack.snapshot().scanning);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(stack.take_failures(), [], "every command was answered");
    assert!(stack.snapshot().scanning);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The firmware of an Intel controller is loaded with the first access; however long that takes, the
/// controller has its whole time to answer the first command.
#[test]
fn a_controller_whose_firmware_takes_long_becomes_usable() {
    let long = Duration::from_millis(CMD_MS + 500);
    let (stack, _, dir) = spawn_told(true, "firmware", Arc::default(), long);
    assert_eq!(stack.take_failures(), [], "every command was answered");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gegenprobe_the_fallback_polls_every_50_ms() {
    // the same count on a transport that cannot wait for a wake: the loop runs as before
    let (stack, waits, dir) = spawn(false, "poll");
    std::thread::sleep(Duration::from_millis(100));
    let before = waits.load(Ordering::Relaxed);
    // (one that sleeps waits once a minute)
    until("polls", || waits.load(Ordering::Relaxed) - before >= 12);
    stack.command(Cmd::Scan(true)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_sleep_ends_at_the_next_due_time_and_never_runs_away() {
    assert_eq!(sleep_for(None, 5), IDLE_MAX);
    assert_eq!(sleep_for(Some(4_000), 1_000), Duration::from_secs(3));
    // already due: no sleep
    assert_eq!(sleep_for(Some(1_000), 4_000), Duration::ZERO);
    assert_eq!(sleep_for(Some(u64::MAX), 0), IDLE_MAX);
}
