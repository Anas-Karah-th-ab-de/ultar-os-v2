//! Reading beside the window: a picture is asked for, read on a thread of its own, and its lines
//! (or why there are none) come back when they are there.

use crate::port::{Reader, TextError};
use crate::shot::Shot;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use ultar_bus::messages::ocr::TextLine;

/// Where the reading stands.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum State {
    /// Not asked for.
    #[default]
    Off,
    /// The service is reading.
    Reading,
    /// The lines found, their places in the picture's own pixels (none: no text on it).
    Lines(Vec<TextLine>),
    /// Why it could not be read.
    Failed(TextError),
}

type Answer = Result<Vec<TextLine>, TextError>;

/// One picture's text at a time.
#[derive(Default)]
pub struct Scan {
    reader: Option<Arc<Reader>>,
    state: State,
    run: Option<Receiver<Answer>>,
    /// Reads at once instead of beside (tests).
    inline: bool,
}

impl Scan {
    /// Who reads (`None`: nobody does on this device).
    pub fn set_reader(&mut self, reader: Option<Arc<Reader>>) {
        self.reader = reader;
    }

    /// Reads at once, not on a thread (tests).
    pub fn at_once(mut self) -> Scan {
        self.inline = true;
        self
    }

    /// There is a reader to ask.
    pub fn can(&self) -> bool {
        self.reader.is_some()
    }

    /// Where the reading stands.
    pub fn state(&self) -> &State {
        &self.state
    }

    /// The service is reading: the window looks again soon ([`Scan::poll`]).
    pub fn reading(&self) -> bool {
        self.state == State::Reading
    }

    /// The lines found so far.
    pub fn lines(&self) -> &[TextLine] {
        match &self.state {
            State::Lines(lines) => lines,
            _ => &[],
        }
    }

    /// Reads the picture `shot` makes (on the reading's thread: decoding takes its time as well;
    /// `None`: there is no picture). A reading under way is forgotten.
    pub fn start(&mut self, shot: impl FnOnce() -> Option<Shot> + Send + 'static) {
        self.run = None;
        let Some(reader) = self.reader.clone() else {
            self.state = State::Failed(TextError::NoService);
            return;
        };
        let work = move || shot().ok_or(TextError::Failed)?.read(&*reader);
        if self.inline {
            self.take(work());
            return;
        }
        let (tx, rx) = channel();
        let thread = std::thread::Builder::new().name("textscan".into());
        let run = thread.spawn(move || {
            // (nobody waits any more: the picture was put away)
            let _ = tx.send(work());
        });
        (self.state, self.run) = match run {
            Ok(_) => (State::Reading, Some(rx)),
            Err(_) => (State::Failed(TextError::Failed), None),
        };
    }

    /// Puts the text away; an answer that is still to come is dropped.
    pub fn stop(&mut self) {
        self.state = State::Off;
        self.run = None;
    }

    /// Takes the answer if it is there; `true`: the state changed.
    pub fn poll(&mut self) -> bool {
        let Some(run) = &self.run else {
            return false;
        };
        let answer = match run.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err(TextError::Failed),
        };
        self.run = None;
        self.take(answer);
        true
    }

    fn take(&mut self, answer: Answer) {
        self.state = match answer {
            Ok(lines) => State::Lines(lines),
            Err(e) => State::Failed(e),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn shot() -> Option<Shot> {
        Some(Shot::from_rgba(4, 4, &[255; 64]))
    }

    fn one_line() -> Arc<Reader> {
        let line = TextLine {
            text: "Tee".into(),
            ..TextLine::default()
        };
        Arc::new(move |_| Ok(vec![line.clone()]))
    }

    #[test]
    fn a_picture_is_read_beside_the_window() {
        let mut scan = Scan::default();
        scan.start(shot);
        assert_eq!(scan.state(), &State::Failed(TextError::NoService));
        scan.set_reader(Some(one_line()));
        assert!(scan.can());
        scan.start(shot);
        assert!(scan.reading());
        let end = Instant::now() + Duration::from_secs(20);
        while !scan.poll() {
            assert!(Instant::now() < end, "the answer comes");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(scan.lines()[0].text, "Tee");
        scan.stop();
        assert_eq!(scan.state(), &State::Off);
    }

    #[test]
    fn what_goes_wrong_is_said() {
        let mut scan = Scan::default().at_once();
        scan.set_reader(Some(one_line()));
        scan.start(|| None);
        assert_eq!(scan.state(), &State::Failed(TextError::Failed));
        scan.set_reader(Some(Arc::new(|_| Err(TextError::NoModels))));
        scan.start(shot);
        assert_eq!(scan.state(), &State::Failed(TextError::NoModels));
        // the answer for a picture that was put away does not come back
        let mut scan = Scan::default();
        scan.set_reader(Some(one_line()));
        scan.start(shot);
        scan.stop();
        std::thread::sleep(Duration::from_millis(50));
        assert!(!scan.poll());
        assert_eq!(scan.state(), &State::Off);
    }
}
