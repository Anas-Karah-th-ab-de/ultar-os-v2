//! The screen (right `ui.capture`) or the one window the person chose (right
//! `ui.remote-input`) as the compositor shows it, and the viewer's hand on it: one connection
//! for the whole session, its end lets go of everything held. While the session is locked
//! the compositor sends no picture: that is how a lock is noticed. The viewer's input goes
//! out only after the first piece of a fresh picture arrived, and the compositor takes none
//! while locked, so nothing is ever typed into a lock screen.

use crate::input;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::mesh_view::RemoteInput;
use ultar_surface::client::Client;
use ultar_surface::proto::{Event, OutputId, Request};

/// Longest wait for the first piece of a picture; longer means the screen is locked.
pub const FIRST_PIECE: Duration = Duration::from_secs(2);
/// Longest wait for the next piece of a picture that has begun.
pub const NEXT_PIECE: Duration = Duration::from_secs(5);
/// Largest picture accepted (8K).
pub const MAX_SIDE: u32 = 8192;

/// A picture: `width * height` pixels `B, G, R, X`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// The pixels.
    pub data: Vec<u8>,
}

/// Why no picture came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenError {
    /// The compositor sent nothing in time: the session is locked.
    Locked,
    /// No compositor, no output, the window closed, or something malformed.
    Gone,
}

/// A screen that can be looked at and operated.
pub trait Screen: Send {
    /// Takes a picture. Once it has begun to arrive (so the session is not locked) and
    /// before it is complete, everything `inputs` has is carried out, in order.
    fn grab(
        &mut self,
        inputs: &mut dyn FnMut() -> Option<RemoteInput>,
    ) -> Result<Frame, ScreenError>;
}

/// Puts the chunks of one picture together, checking every one.
#[derive(Default)]
pub struct Assembler {
    frame: Option<Frame>,
}

impl Assembler {
    /// Adds the chunk starting at `row`; `Err` when it does not belong to a sane picture.
    pub fn add(
        &mut self,
        width: u32,
        height: u32,
        row: u32,
        data: &[u8],
    ) -> Result<(), ScreenError> {
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(ScreenError::Gone);
        }
        let f = self.frame.get_or_insert_with(|| Frame {
            width,
            height,
            data: Vec::new(),
        });
        let stride = width as usize * 4;
        let expected = (f.data.len() / stride) as u32;
        let rows_ok = data.len().is_multiple_of(stride);
        let fits = f.data.len() + data.len() <= stride * height as usize;
        if f.width != width || f.height != height || row != expected || !rows_ok || !fits {
            return Err(ScreenError::Gone);
        }
        f.data.extend_from_slice(data);
        Ok(())
    }

    /// The finished picture; `Err` when rows are missing.
    pub fn finish(self) -> Result<Frame, ScreenError> {
        let f = self.frame.ok_or(ScreenError::Gone)?;
        if f.data.len() == f.width as usize * f.height as usize * 4 {
            Ok(f)
        } else {
            Err(ScreenError::Gone)
        }
    }
}

/// The compositor's primary output, or one window of it.
pub struct Compositor {
    client: Client,
    output: OutputId,
    /// The window the person chose; 0: the whole output.
    window: u32,
    /// The window was brought to the front (once, when the view begins).
    raised: bool,
}

impl Compositor {
    /// Connects to the compositor at `socket` for `window`, or for the primary output.
    pub fn open(socket: &Path, window: Option<u32>) -> Result<Self, ScreenError> {
        let mut client = Client::connect(socket, "ultar-screend").map_err(|_| ScreenError::Gone)?;
        let mut outputs = Vec::new();
        // The outputs arrive right after the connection.
        while let Ok(Some(event)) = client.next_event(Some(Duration::from_millis(300))) {
            if let Event::Output(info) = event {
                outputs.push(info);
            }
        }
        let chosen = outputs.iter().find(|o| o.primary).or(outputs.first());
        let output = chosen.ok_or(ScreenError::Gone)?.id;
        Ok(Self {
            client,
            output,
            window: window.unwrap_or(0),
            raised: false,
        })
    }

    /// Asks for the next picture; its number in the answers.
    fn ask(&mut self) -> Result<u32, ScreenError> {
        let (request, id) = if self.window == 0 {
            let output = self.output;
            (Request::Capture { output }, output.0)
        } else {
            let (window, raise) = (self.window, !self.raised);
            self.raised = true;
            (Request::CaptureWindow { window, raise }, window)
        };
        self.client.send(&request).map_err(|_| ScreenError::Gone)?;
        Ok(id)
    }

    fn carry_out(&mut self, input: RemoteInput) {
        let window = self.window;
        for input in input::steps(input).into_iter().flatten() {
            // A compositor that is gone is noticed at the next piece of the picture.
            let _ = self.client.send(&Request::ViewerInput { window, input });
        }
    }
}

impl Screen for Compositor {
    fn grab(
        &mut self,
        inputs: &mut dyn FnMut() -> Option<RemoteInput>,
    ) -> Result<Frame, ScreenError> {
        let id = self.ask()?;
        let mut picture = Assembler::default();
        let mut first = true;
        loop {
            let wait = if first { FIRST_PIECE } else { NEXT_PIECE };
            match self.client.next_event(Some(wait)) {
                Ok(Some(Event::CaptureData {
                    output: OutputId(o),
                    width,
                    height,
                    row,
                    data,
                    last,
                })) if o == id => {
                    picture.add(width, height, row, &data)?;
                    if first {
                        first = false;
                        while let Some(input) = inputs() {
                            self.carry_out(input);
                        }
                    }
                    if last {
                        return picture.finish();
                    }
                }
                Ok(Some(_)) => {}
                Ok(None) if first => return Err(ScreenError::Locked),
                Ok(None) | Err(_) => return Err(ScreenError::Gone),
            }
        }
    }
}

/// Where the compositor listens (`--compositor`).
pub fn socket(arg: Option<PathBuf>) -> PathBuf {
    arg.or_else(|| std::env::var_os("ULTAR_COMPOSITOR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/run/ultar/ui/compositor.sock"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn chunks_are_checked() {
        let mut a = Assembler::default();
        assert_eq!(a.add(0, 1, 0, &[]), Err(ScreenError::Gone));
        assert_eq!(a.add(MAX_SIDE + 1, 1, 0, &[]), Err(ScreenError::Gone));
        a.add(2, 2, 0, &[1; 8]).unwrap();
        assert_eq!(a.add(2, 2, 0, &[1; 8]), Err(ScreenError::Gone), "row again");
        assert_eq!(
            a.add(3, 2, 1, &[1; 12]),
            Err(ScreenError::Gone),
            "other size"
        );
        assert_eq!(
            a.add(2, 2, 1, &[1; 7]),
            Err(ScreenError::Gone),
            "half a row"
        );
        assert_eq!(
            a.add(2, 2, 1, &[1; 16]),
            Err(ScreenError::Gone),
            "too many rows"
        );
        a.add(2, 2, 1, &[2; 8]).unwrap();
        assert_eq!(a.finish().unwrap().data.len(), 16);
    }

    #[test]
    fn a_picture_with_rows_missing_is_not_finished() {
        let mut a = Assembler::default();
        a.add(2, 2, 0, &[1; 8]).unwrap();
        assert_eq!(a.finish(), Err(ScreenError::Gone));
        assert_eq!(Assembler::default().finish(), Err(ScreenError::Gone));
    }

    #[test]
    fn no_compositor_is_gone() {
        assert!(matches!(
            Compositor::open(Path::new("/nonexistent/ultar.sock"), None),
            Err(ScreenError::Gone)
        ));
    }
}
