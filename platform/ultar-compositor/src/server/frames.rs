//! Frame callbacks (paced to the display also when nothing changed) and
//! screen capture (paused while the session is locked; the compositor
//! shows the recording indicator while it runs).

use super::Compositor;
use crate::geom::Rect;
use crate::output::Output;
use crate::state::{rows_per_piece, Captured, ClientId, INDICATOR_MS};
use ultar_surface::proto::{Event, OutputId, MAX_CHUNK};

/// A capture in progress: whose, the output with its mask (none: a window), the next row.
type NextRows = (ClientId, Option<(OutputId, bool)>, u32);

impl Compositor {
    /// An output without damage: frame callbacks are answered at most once
    /// per refresh interval (a client asking in a loop gets no faster
    /// answers and learns nothing about other clients' damage).
    pub(super) fn idle_frame(&mut self, o: &Output) {
        let now = self.clock.now_ms();
        let interval = o.frame_interval_us() / 1000;
        let due = self
            .last_present
            .get(&o.id)
            .is_none_or(|&t| now >= t + interval);
        if due && self.frames_done(o.id) > 0 {
            self.last_present.insert(o.id, now);
        }
    }

    /// Sends `FrameDone` to the surfaces on an output that asked for it;
    /// returns how many.
    pub(super) fn frames_done(&mut self, output: OutputId) -> usize {
        let Some(area) = self.state.layout.get(output).map(|o| o.logical_rect()) else {
            return 0;
        };
        let mut sent = 0;
        let time = self.clock.now_ms() as u32;
        let keys: Vec<_> = self
            .state
            .scene()
            .into_iter()
            .filter(|p| p.content.intersect(&area).is_some())
            .map(|p| p.key)
            .collect();
        for key in keys {
            let wanted = self
                .state
                .surface_mut(key)
                .is_some_and(|s| std::mem::replace(&mut s.frame_requested, false));
            if wanted {
                sent += 1;
                self.state.send(
                    key.client,
                    Event::FrameDone {
                        surface: key.surface,
                        time_ms: time,
                    },
                );
            }
        }
        sent
    }

    /// Sends the next rows of every capture in progress.
    pub(super) fn stream_captures(&mut self) {
        if self.state.locked() {
            return;
        }
        let ready: Vec<NextRows> = self
            .state
            .clients
            .iter()
            .filter(|(_, c)| c.conn.pending() <= MAX_CHUNK)
            .filter_map(|(&id, c)| {
                let job = c.capture.as_ref()?;
                let output = match job.what {
                    Captured::Output { output, masked } => Some((output, masked)),
                    Captured::Window { .. } => None,
                };
                Some((id, output, job.row))
            })
            .collect();
        for (id, output, row) in ready {
            let piece = match output {
                Some(output) => self.output_piece(id, output, row),
                None => self.state.window_piece(id),
            };
            if let Some(piece) = piece {
                self.state.session.recording_until = self.state.now + INDICATOR_MS;
                self.state.send(id, piece);
            }
        }
    }

    /// The rows from `row` of what is on `output` now (the indicator included); the capture
    /// ends with the last, or when the output is gone.
    fn output_piece(
        &mut self,
        id: ClientId,
        (output, masked): (OutputId, bool),
        row: u32,
    ) -> Option<Event> {
        let stale = self
            .state
            .damage
            .get(&output)
            .is_some_and(|d| !d.is_empty());
        if stale || self.renderer.frame(output.0).is_none() {
            self.render_now();
        }
        let Some(frame) = self.renderer.frame(output.0) else {
            self.state.clients.get_mut(&id)?.capture = None;
            return None;
        };
        let (width, height) = (frame.width(), frame.height());
        let n = rows_per_piece(width).min(height - row.min(height));
        let mut data = frame.to_bytes(Rect::new(0, row as i32, width as i32, n as i32));
        if masked {
            // the helper's capture: what is not its to see comes black
            self.state.mask_capture(output, &mut data, width, row);
        }
        let last = row + n >= height;
        let client = self.state.clients.get_mut(&id)?;
        if last {
            client.capture = None;
        } else if let Some(job) = client.capture.as_mut() {
            job.row = row + n;
        }
        Some(Event::CaptureData {
            output,
            width,
            height,
            row,
            data,
            last,
        })
    }
}
