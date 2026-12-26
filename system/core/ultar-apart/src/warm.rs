//! One helper for many questions: for what is small and comes one after the other – the pictures
//! of a document, of a call, of a folder. It is started with the first question and stays; one it
//! does not survive has no answer, and the next gets a new helper.

use crate::{Helper, Lost};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, sync_channel, Sender, SyncSender};
use std::sync::OnceLock;
use std::time::Duration;

/// The program of the helpers and the flag they are started with: a `static` of the module that
/// reads hostile input. Until the program is known ([`Origin::here`]) there are no helpers, and
/// whoever asks reads for itself (tests).
#[derive(Debug)]
pub struct Origin {
    flag: &'static str,
    program: OnceLock<PathBuf>,
}

impl Origin {
    /// Helpers that are started with `flag`.
    pub const fn new(flag: &'static str) -> Origin {
        Origin {
            flag,
            program: OnceLock::new(),
        }
    }

    /// Whether this process is one of them: the first thing `main` asks, it calls [`crate::serve`]
    /// then.
    pub fn is_helper(&self) -> bool {
        std::env::args().nth(1).as_deref() == Some(self.flag)
    }

    /// From now on helpers are this program, started once more.
    pub fn here(&self) {
        if let Ok(own) = std::env::current_exe() {
            self.set(own);
        }
    }

    /// From now on helpers are `program`; the first one that is set counts.
    pub fn set(&self, program: PathBuf) {
        let _ = self.program.set(program);
    }

    /// A helper to be asked again and again.
    pub fn warm(&'static self) -> Warm {
        Warm {
            origin: self,
            helper: None,
        }
    }
}

/// A helper somebody waits for.
struct Order {
    program: PathBuf,
    flag: &'static str,
    done: SyncSender<Result<Helper, Lost>>,
}

/// As [`Helper::start`], for whoever asks. A helper ends with the thread that started it, and the
/// one that asks may be gone before the next question comes: this is done by a thread that stays.
fn start(program: &Path, flag: &'static str) -> Result<Helper, Lost> {
    static ORDERS: OnceLock<Option<Sender<Order>>> = OnceLock::new();
    let orders = ORDERS.get_or_init(|| {
        let (orders, next) = channel::<Order>();
        let work = move || {
            for order in next {
                let _ = order.done.send(Helper::start(&order.program, order.flag));
            }
        };
        let thread = std::thread::Builder::new().name("apart-start".into());
        thread.spawn(work).is_ok().then_some(orders)
    });
    let Some(orders) = orders else {
        return Helper::start(program, flag);
    };
    let (done, started) = sync_channel(1);
    let program = program.into();
    let order = Order {
        program,
        flag,
        done,
    };
    orders.send(order).map_err(|_| Lost::Start)?;
    started.recv().unwrap_or(Err(Lost::Start))
}

/// A helper that is there again after a question it did not survive.
#[derive(Debug)]
pub struct Warm {
    origin: &'static Origin,
    helper: Option<Helper>,
}

impl Warm {
    /// As [`Helper::ask`]. [`Lost::Start`]: there is no second process, whoever asks has to read
    /// for itself.
    pub fn ask(
        &mut self,
        question: &[u8],
        most: usize,
        time: Duration,
        stop: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, Lost> {
        let mut helper = match self.helper.take() {
            Some(helper) => helper,
            None => {
                let program = self.origin.program.get().ok_or(Lost::Start)?;
                start(program, self.origin.flag)?
            }
        };
        let answer = helper.ask(question, most, time, stop)?;
        self.helper = Some(helper);
        Ok(answer)
    }

    /// The helper's process id while there is one (tests look whether it is gone).
    pub fn id(&self) -> Option<u32> {
        self.helper.as_ref().map(Helper::id)
    }
}
