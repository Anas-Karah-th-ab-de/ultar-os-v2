//! The pointer shape a window asks the compositor for.

use super::{Client, ClientError, Window};
use crate::proto::{CursorShape, Request};

impl Window {
    /// Asks for the pointer image over this window's content (the arrow until asked; the
    /// compositor keeps its own over the title bar and while it moves or resizes the
    /// window). Sends only when the shape changes. Surfaces that are no windows (panels,
    /// popups, overlays) have no shape of their own: nothing is sent for them.
    pub fn set_cursor_shape(
        &mut self,
        client: &mut Client,
        shape: CursorShape,
    ) -> Result<(), ClientError> {
        if !self.has_frame || self.cursor == shape {
            return Ok(());
        }
        client.send(&Request::SetCursorShape {
            surface: self.surface(),
            shape,
        })?;
        self.cursor = shape;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::WindowConfig;
    use super::*;
    use crate::proto::{Event, Rights, Role, Transport, PROTOCOL_VERSION};
    use crate::wire::FrameReader;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;

    /// The requests the other end got so far.
    fn received(peer: &mut UnixStream, reader: &mut FrameReader) -> Vec<Request> {
        peer.set_nonblocking(true).unwrap();
        let mut buf = [0u8; 4096];
        while let Ok(n) = peer.read(&mut buf) {
            if n == 0 {
                break;
            }
            reader.push(&buf[..n]);
        }
        let mut requests = Vec::new();
        while let Ok(Some((op, body))) = reader.next_frame() {
            requests.push(Request::decode(op, &body).unwrap());
        }
        requests
    }

    #[test]
    fn the_shape_is_sent_only_when_it_changes_and_only_for_windows() {
        let (ours, mut peer) = UnixStream::pair().unwrap();
        let welcome = Event::Welcome {
            version: PROTOCOL_VERSION,
            transport: Transport::Inline,
            rights: Rights::NONE,
            max_buffer_bytes: 1 << 20,
        };
        peer.write_all(&welcome.encode().unwrap()).unwrap();
        let mut client = Client::with_stream(ours, "test").unwrap();
        let mut reader = FrameReader::new();
        let mut window = Window::create(&mut client, &WindowConfig::toplevel("t")).unwrap();
        let config = WindowConfig::with_role(Role::Overlay, "", true);
        let mut overlay = Window::create(&mut client, &config).unwrap();
        received(&mut peer, &mut reader);
        let surface = window.surface();
        for shape in [
            CursorShape::Default,
            CursorShape::Text,
            CursorShape::Text,
            CursorShape::Hand,
            CursorShape::Default,
        ] {
            window.set_cursor_shape(&mut client, shape).unwrap();
            overlay.set_cursor_shape(&mut client, shape).unwrap();
        }
        let shapes = [CursorShape::Text, CursorShape::Hand, CursorShape::Default];
        assert_eq!(
            received(&mut peer, &mut reader),
            shapes.map(|shape| Request::SetCursorShape { surface, shape })
        );
    }
}
