//! A call that is answered only after the person decided in the system dialog: it runs on a
//! thread of its own, the window stays usable, and the next looks of the app take the answer.

use super::{PortError, PortResult};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// One question at a time.
#[derive(Debug)]
pub struct Asking<T>(Option<Receiver<PortResult<T>>>);

impl<T> Default for Asking<T> {
    fn default() -> Self {
        Asking(None)
    }
}

impl<T: Send + 'static> Asking<T> {
    /// A question waits for its answer.
    pub fn busy(&self) -> bool {
        self.0.is_some()
    }

    /// Starts `ask` on the thread `name`; an earlier question must be answered first
    /// ([`Asking::busy`]).
    pub fn begin(
        &mut self,
        name: &str,
        ask: impl FnOnce() -> PortResult<T> + Send + 'static,
    ) -> PortResult<()> {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let _ = tx.send(ask());
            })
            .map_err(|_| PortError::Failed)?;
        self.0 = Some(rx);
        Ok(())
    }

    /// The answer once it is there.
    pub fn answer(&mut self) -> Option<PortResult<T>> {
        let answer = match self.0.as_ref()?.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(PortError::Failed),
        };
        self.0 = None;
        Some(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_comes_once_and_then_another_question_may_be_asked() {
        let mut asking: Asking<u8> = Asking::default();
        assert!(!asking.busy() && asking.answer().is_none());
        let (go, wait) = channel::<()>();
        asking
            .begin("test-ask", move || {
                let _ = wait.recv();
                Ok(7)
            })
            .unwrap();
        assert!(asking.busy() && asking.answer().is_none(), "still open");
        go.send(()).unwrap();
        let answer = loop {
            if let Some(answer) = asking.answer() {
                break answer;
            }
            std::thread::yield_now();
        };
        assert_eq!(answer, Ok(7));
        assert!(!asking.busy() && asking.answer().is_none());
    }
}
