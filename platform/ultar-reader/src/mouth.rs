//! One line after the other, and silence at once: a line that interrupts ends what is being
//! said and forgets what was still to come. The lines are spoken on a thread of their own.

use crate::script::pieces;
use crate::voice::Voice;
use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use ultar_i18n::Lang;

/// Most lines waiting; beyond it nothing more is taken.
const MAX_WAITING: usize = 1000;

/// What is spoken.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    Words(String),
    Letters(Vec<String>),
}

struct Queue {
    lines: VecDeque<Line>,
    lang: Lang,
    rate: u16,
    speaking: bool,
    closed: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    /// Counts the interruptions: a line belongs to the turn it began in.
    turn: AtomicU64,
}

fn lock(shared: &Shared) -> MutexGuard<'_, Queue> {
    shared.queue.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The time one line has: over as soon as something interrupts.
pub struct Turn {
    shared: Arc<Shared>,
    number: u64,
}

impl Turn {
    /// The line is not wanted any more.
    pub fn over(&self) -> bool {
        self.shared.turn.load(Ordering::SeqCst) != self.number
    }
}

/// The mouth of the reader; it falls silent for ever when it is dropped.
pub struct Mouth {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Mouth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Mouth")
    }
}

impl Mouth {
    /// Speaks with `voice`, in the voices that fit `lang`.
    pub fn new(voice: Box<dyn Voice>, lang: Lang) -> io::Result<Mouth> {
        let queue = Queue {
            lines: VecDeque::new(),
            lang,
            rate: 100,
            speaking: false,
            closed: false,
        };
        let shared = Arc::new(Shared {
            queue: Mutex::new(queue),
            wake: Condvar::new(),
            turn: AtomicU64::new(0),
        });
        let own = shared.clone();
        let thread = std::thread::Builder::new().name("reader-voice".into());
        thread.spawn(move || talk(&own, voice))?;
        Ok(Mouth { shared })
    }

    /// Says `line` after what is already waiting; with `stop` at once, instead of it.
    pub fn say(&self, line: &str, stop: bool) {
        self.add(Line::Words(line.to_owned()), stop);
    }

    /// Says single characters, one after the other.
    pub fn spell(&self, letters: Vec<String>) {
        self.add(Line::Letters(letters), true);
    }

    fn add(&self, line: Line, stop: bool) {
        if stop {
            self.hush();
        }
        let mut queue = lock(&self.shared);
        if queue.lines.len() < MAX_WAITING {
            queue.lines.push_back(line);
        }
        drop(queue);
        self.shared.wake.notify_all();
    }

    /// Silence: nothing is said any more until the next line.
    pub fn hush(&self) {
        let mut queue = lock(&self.shared);
        queue.lines.clear();
        self.shared.turn.fetch_add(1, Ordering::SeqCst);
    }

    /// The language of the voice for Latin letters, and the speed in percent, from the next line
    /// on.
    pub fn set(&self, lang: Lang, rate: u16) {
        let mut queue = lock(&self.shared);
        (queue.lang, queue.rate) = (lang, rate);
    }

    /// Nothing is said and nothing waits.
    pub fn quiet(&self) -> bool {
        let queue = lock(&self.shared);
        queue.lines.is_empty() && !queue.speaking
    }
}

impl Drop for Mouth {
    fn drop(&mut self) {
        self.hush();
        lock(&self.shared).closed = true;
        self.shared.wake.notify_all();
    }
}

/// Speaks line after line until the mouth is gone.
fn talk(shared: &Arc<Shared>, mut voice: Box<dyn Voice>) {
    loop {
        let mut queue = lock(shared);
        queue.speaking = false;
        while queue.lines.is_empty() && !queue.closed {
            let waited = shared.wake.wait(queue);
            queue = waited.unwrap_or_else(PoisonError::into_inner);
        }
        if queue.closed {
            return;
        }
        let Some(line) = queue.lines.pop_front() else {
            continue;
        };
        let turn = Turn {
            shared: shared.clone(),
            number: shared.turn.load(Ordering::SeqCst),
        };
        queue.speaking = true;
        let (lang, rate) = (queue.lang, queue.rate);
        drop(queue);
        let (texts, letters) = match line {
            Line::Words(text) => (vec![text], false),
            Line::Letters(all) => (all, true),
        };
        for piece in texts.iter().flat_map(|t| pieces(t, lang)) {
            if turn.over() {
                break;
            }
            voice.speak(&piece, rate, letters, &turn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::Piece;
    use std::time::{Duration, Instant};

    type Said = Arc<Mutex<Vec<(String, String, u16)>>>;

    /// Notes what it is given; `long` lasts until it is interrupted.
    struct Note(Said);

    impl Voice for Note {
        fn there(&self) -> bool {
            true
        }
        fn speak(&mut self, piece: &Piece, rate: u16, _letters: bool, turn: &Turn) {
            let said = (piece.lang.clone(), piece.text.clone(), rate);
            self.0.lock().unwrap().push(said);
            while piece.text.contains("long") && !turn.over() {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    fn until(what: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !what() {
            assert!(Instant::now() < end, "too slow");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn texts(said: &Said) -> Vec<String> {
        said.lock().unwrap().iter().map(|s| s.1.clone()).collect()
    }

    #[test]
    fn lines_follow_each_other_and_an_interruption_drops_the_rest() {
        let said = Said::default();
        let mouth = Mouth::new(Box::new(Note(said.clone())), Lang::En).unwrap();
        mouth.say("one", false);
        mouth.say("two", false);
        until(|| mouth.quiet() && texts(&said).len() == 2);
        assert_eq!(texts(&said), ["one", "two"]);
        mouth.say("a long line", false);
        mouth.say("never said", false);
        until(|| texts(&said).len() == 3);
        mouth.say("now", true);
        until(|| mouth.quiet() && texts(&said).len() == 4);
        assert_eq!(texts(&said)[3], "now");
        mouth.say("another long line", false);
        until(|| texts(&said).len() == 5);
        mouth.hush();
        until(|| mouth.quiet());
        assert_eq!(texts(&said).len(), 5);
    }

    #[test]
    fn every_piece_has_its_voice_and_the_speed_of_now() {
        let said = Said::default();
        let mouth = Mouth::new(Box::new(Note(said.clone())), Lang::Ar).unwrap();
        mouth.set(Lang::Ar, 150);
        mouth.say("افتح Files", false);
        mouth.spell(vec!["a".into(), "ب".into()]);
        until(|| mouth.quiet() && said.lock().unwrap().len() >= 2);
        let all = said.lock().unwrap().clone();
        let last = &all[all.len() - 2..];
        assert_eq!(last[0], ("en".into(), "a".into(), 150));
        assert_eq!(last[1], ("ar".into(), "ب".into(), 150));
    }
}
