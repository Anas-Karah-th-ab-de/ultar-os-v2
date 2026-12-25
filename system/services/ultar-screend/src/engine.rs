//! One remote-view session of the source: look at the screen (or the one window), carry out
//! what the viewer did, send what changed. Pure logic over two small traits ([`Screen`],
//! [`Sink`]), so the whole behaviour is tested without a compositor or a bus.

use crate::diff::{Differ, Rect};
use crate::pace::Pacer;
use crate::screen::{Screen, ScreenError};
use std::time::Duration;
use ultar_bus::messages::mesh_view::RemoteInput;

/// Most rectangles tried in one look.
pub const RECTS_PER_LOOK: usize = 64;

/// Where the rectangles go (the mesh).
pub trait Sink {
    /// The picture has this size from now on; `false`: the session is over.
    fn size(&mut self, width: u32, height: u32) -> bool;
    /// Offers a rectangle; `true` when the mesh took it (`false`: slow link, try again).
    fn picture(&mut self, rect: Rect, data: Vec<u8>) -> bool;
}

/// What the loop does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Wait this long, then look again.
    Wait(Duration),
    /// The session locked: the view ends now.
    Locked,
    /// The compositor, the output or the window is gone: the view ends now.
    Gone,
}

/// A session.
pub struct Engine<S: Screen> {
    screen: S,
    differ: Differ,
    pacer: Pacer,
}

impl<S: Screen> Engine<S> {
    /// Looks once to learn the size of the picture; it is announced to the viewer by the
    /// caller (`mesh.view_ready`) and streamed by [`Engine::step`].
    pub fn begin(mut screen: S) -> Result<(Self, (u32, u32)), ScreenError> {
        let first = screen.grab(&mut || None)?;
        let size = (first.width, first.height);
        let engine = Self {
            screen,
            differ: Differ::new(size.0, size.1),
            pacer: Pacer::default(),
        };
        Ok((engine, size))
    }

    /// One look: the viewer's `inputs` are carried out as soon as the picture proved that
    /// the session is not locked, changed rectangles go to `sink`. A picture of another
    /// size (the person changed the window or the display) is announced and sent whole.
    pub fn step(
        &mut self,
        inputs: &mut dyn FnMut() -> Option<RemoteInput>,
        sink: &mut dyn Sink,
    ) -> Step {
        let frame = match self.screen.grab(inputs) {
            Ok(f) => f,
            Err(ScreenError::Locked) => return Step::Locked,
            Err(ScreenError::Gone) => return Step::Gone,
        };
        let size = (frame.width, frame.height);
        if size != self.differ.size() {
            if !sink.size(size.0, size.1) {
                return Step::Gone;
            }
            self.differ = Differ::new(size.0, size.1);
        }
        let rects = self.differ.changed(&frame.data, RECTS_PER_LOOK);
        let mut taken = 0;
        for rect in &rects {
            let data = self.differ.extract(&frame.data, *rect);
            if !sink.picture(*rect, data) {
                break;
            }
            self.differ.commit(&frame.data, *rect);
            taken += 1;
        }
        // The mesh keeps only a few rectangles on their way, so a large change never goes in one
        // look. The link is slow when it took none since the last look; as long as it takes some,
        // the rest follows at full speed (a whole screen needed ten seconds on a fast link).
        match (rects.is_empty(), taken) {
            (true, _) => self.pacer.idle(),
            (false, 0) => self.pacer.slow(),
            (false, _) => self.pacer.busy(),
        }
        Step::Wait(self.pacer.interval())
    }
}
