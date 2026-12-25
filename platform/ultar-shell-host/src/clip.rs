//! The clipboard of the shell's programs. Every program may ask for its text once
//! ([`Host::read_clipboard`]). A program with the right `ui.clipboard-history` (the shells,
//! OFFEN-PLAN 11.14) has more after [`Host::keep_clipboard`]: its fields copy and paste as in
//! every window (Ctrl+C, Ctrl+X, Ctrl+V), it reads each copy that is made
//! ([`HostEvent::Copied`]), offers one again ([`Host::offer`]) and has it pasted where the person
//! types ([`Host::paste_there`]).
//!
//! One question at a time: the compositor answers a second one with nothing. A copy that comes
//! while another is read waits for it; of several only the last counts.

use super::{Host, HostEvent, Tree};
use std::collections::HashMap;
use std::sync::Arc;
use ultar_surface::client::ClientError;
use ultar_surface::proto::{
    Event, Request, SurfaceId, TransferId, CLIP_IMAGE_MIME, CLIP_TEXT_MIME, MAX_CHUNK,
};

/// Longest clipboard text taken for a field or a question ([`Host::read_clipboard`]), in bytes;
/// the rest is left out.
pub const MAX_CLIPBOARD: usize = 64 * 1024;
/// Longest copy read for the history, in bytes (the compositor ends longer ones before).
pub const MAX_COPY: usize = 4 * 1024 * 1024;
/// Most readers of the own offer served at a time.
const MAX_SERVING: usize = 16;

/// Who waits for what comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    /// The program itself: [`HostEvent::Clipboard`].
    Program,
    /// The focused field of this surface.
    Field(SurfaceId),
    /// The history: [`HostEvent::Copied`] with this type.
    Copy(&'static str),
}

/// What is read, offered and served.
#[derive(Debug, Default)]
pub(super) struct Clip {
    /// The program has the history's right.
    keeps: bool,
    reading: Option<(Want, Vec<u8>)>,
    /// A copy that came while another was read.
    waiting: Option<&'static str>,
    /// What this program offers now.
    offer: Option<(&'static str, Arc<[u8]>)>,
    /// How far each reader of the offer is.
    serving: HashMap<u32, usize>,
}

/// The type of a copy the history keeps: text before a picture; `None`: neither.
pub fn kept_type(mimes: &[String]) -> Option<&'static str> {
    [CLIP_TEXT_MIME, CLIP_IMAGE_MIME]
        .into_iter()
        .find(|kept| mimes.iter().any(|m| m == kept))
}

impl<T: Tree> Host<T> {
    /// This program has the right `ui.clipboard-history`: its fields copy and paste, and it
    /// hears of copies.
    pub fn keep_clipboard(&mut self) {
        self.clip.keeps = true;
    }

    /// Asks for the clipboard's text for the program itself, for the person's last press or key;
    /// it comes as [`HostEvent::Clipboard`]. `false`: nothing was pressed yet, or something is on
    /// its way. Only for programs with the shell right: the compositor answers them with nothing
    /// when the keyboard is elsewhere by now; another client would lose its connection.
    pub fn read_clipboard(&mut self) -> Result<bool, ClientError> {
        let Some(serial) = self.serial.filter(|_| self.clip.reading.is_none()) else {
            return Ok(false);
        };
        self.client.send(&Request::ReadSelection {
            serial,
            mime: ultar_surface::ui::TEXT_MIME.to_owned(),
        })?;
        self.clip.reading = Some((Want::Program, Vec::new()));
        Ok(true)
    }

    /// Reads the copy that was just made (`Event::SelectionChange`) in this type of
    /// [`kept_type`]; it comes as [`HostEvent::Copied`].
    pub fn read_copy(&mut self, mime: &'static str) -> Result<(), ClientError> {
        if self.clip.reading.is_some() {
            self.clip.waiting = Some(mime);
            return Ok(());
        }
        self.ask(Want::Copy(mime), mime)
    }

    fn ask(&mut self, want: Want, mime: &'static str) -> Result<(), ClientError> {
        self.client.bridge_read_selection(mime)?;
        self.clip.reading = Some((want, Vec::new()));
        Ok(())
    }

    /// Offers this on the clipboard, in the place of what is there.
    pub fn offer(&mut self, mime: &'static str, data: Arc<[u8]>) -> Result<(), ClientError> {
        self.client.bridge_set_selection(&[mime.to_owned()])?;
        self.clip.offer = Some((mime, data));
        self.clip.serving.clear();
        Ok(())
    }

    /// Takes back what this program offers; what another one copied stays.
    pub fn withdraw_offer(&mut self) -> Result<(), ClientError> {
        if self.clip.offer.take().is_none() {
            return Ok(());
        }
        self.clip.serving.clear();
        self.client.bridge_set_selection(&[])
    }

    /// Has what this program offers pasted into the window that has the keys once the
    /// program's own surface is gone; for the person's last press or key.
    pub fn paste_there(&mut self) -> Result<(), ClientError> {
        match (self.serial, &self.clip.offer) {
            (Some(serial), Some(_)) => self.client.send(&Request::ClipboardPaste { serial }),
            _ => Ok(()),
        }
    }

    /// Ctrl+C, Ctrl+X and Ctrl+V in the fields of the program.
    pub(super) fn field_edits(&mut self, out: &mut Vec<HostEvent>) -> Result<(), ClientError> {
        if !self.clip.keeps {
            return Ok(());
        }
        let ids: Vec<SurfaceId> = self.surfaces.keys().copied().collect();
        for id in ids {
            let Some(s) = self.surfaces.get_mut(&id) else {
                continue;
            };
            let ui = s.view.ui_mut();
            let (copied, pastes) = (ui.take_copy(), ui.take_paste());
            if let Some(text) = copied {
                let data: Arc<[u8]> = text.into_bytes().into();
                self.offer(CLIP_TEXT_MIME, data.clone())?;
                out.push(HostEvent::Copied(CLIP_TEXT_MIME, data.to_vec()));
            }
            if pastes {
                self.paste_into(id, out)?;
            }
        }
        Ok(())
    }

    /// The clipboard's text goes into the focused field of a surface.
    fn paste_into(&mut self, id: SurfaceId, out: &mut Vec<HostEvent>) -> Result<(), ClientError> {
        // the compositor does not give a program its own offer
        if let Some((mime, data)) = &self.clip.offer {
            let text = (*mime == CLIP_TEXT_MIME).then(|| cut(data.to_vec()));
            self.into_field(id, &text.unwrap_or_default(), out);
            return Ok(());
        }
        if self.clip.reading.is_some() {
            return Ok(());
        }
        self.ask(Want::Field(id), CLIP_TEXT_MIME)
    }

    fn into_field(&mut self, id: SurfaceId, text: &str, out: &mut Vec<HostEvent>) {
        if let Some(s) = self.surfaces.get_mut(&id).filter(|_| !text.is_empty()) {
            let actions = s.view.ui_mut().paste(text);
            out.extend(actions.into_iter().map(|a| HostEvent::Action(id, a)));
        }
    }

    /// Takes an event of the clipboard; `true`: the event was one.
    pub(super) fn clipboard(
        &mut self,
        event: &Event,
        out: &mut Vec<HostEvent>,
    ) -> Result<bool, ClientError> {
        match event {
            Event::SendRequest { transfer, mime } if self.clip.keeps => {
                self.serve(*transfer, mime)?;
                return Ok(true);
            }
            Event::SelectionChange { .. } => {
                // another program's copy: the own offer is over (the program hears of it)
                self.clip.offer = None;
                self.clip.serving.clear();
                return Ok(false);
            }
            _ => {}
        }
        let Some((want, came)) = self.clip.reading.as_mut() else {
            return Ok(false);
        };
        match event {
            Event::Data { data, last, .. } => {
                let most = match want {
                    Want::Copy(_) => MAX_COPY,
                    Want::Program | Want::Field(_) => MAX_CLIPBOARD,
                };
                let room = most.saturating_sub(came.len());
                came.extend_from_slice(&data[..data.len().min(room)]);
                if !*last {
                    return Ok(true);
                }
            }
            Event::TransferCancelled { .. } => came.clear(),
            _ => return Ok(false),
        }
        let Some((want, data)) = self.clip.reading.take() else {
            return Ok(true);
        };
        match want {
            Want::Program => out.push(HostEvent::Clipboard(cut(data))),
            Want::Field(id) => self.into_field(id, &cut(data), out),
            Want::Copy(mime) if !data.is_empty() => out.push(HostEvent::Copied(mime, data)),
            Want::Copy(_) => {}
        }
        if let Some(mime) = self.clip.waiting.take() {
            self.ask(Want::Copy(mime), mime)?;
        }
        Ok(true)
    }

    /// The next piece of the offer for a reader.
    fn serve(&mut self, transfer: TransferId, mime: &str) -> Result<(), ClientError> {
        let clip = &mut self.clip;
        let data: &[u8] = match &clip.offer {
            Some((offered, data)) if *offered == mime => data,
            _ => &[],
        };
        if clip.serving.len() >= MAX_SERVING && !clip.serving.contains_key(&transfer.0) {
            clip.serving.clear();
        }
        let start = clip
            .serving
            .remove(&transfer.0)
            .unwrap_or(0)
            .min(data.len());
        let end = (start + MAX_CHUNK).min(data.len());
        let last = end == data.len();
        if !last {
            clip.serving.insert(transfer.0, end);
        }
        let data = data[start..end].to_vec();
        self.client.send(&Request::SendData {
            transfer,
            data,
            last,
        })
    }
}

/// The text of what came, at most [`MAX_CLIPBOARD`] of it.
fn cut(mut data: Vec<u8>) -> String {
    data.truncate(MAX_CLIPBOARD);
    String::from_utf8_lossy(&data).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_kept_before_a_picture_and_nothing_else() {
        let mimes = |of: &[&str]| of.iter().map(|m| (*m).to_owned()).collect::<Vec<_>>();
        let both = mimes(&["text/html", CLIP_IMAGE_MIME, CLIP_TEXT_MIME]);
        assert_eq!(kept_type(&both), Some(CLIP_TEXT_MIME));
        let picture = mimes(&["image/bmp", CLIP_IMAGE_MIME]);
        assert_eq!(kept_type(&picture), Some(CLIP_IMAGE_MIME));
        assert_eq!(kept_type(&mimes(&["text/html"])), None);
        assert_eq!(cut(vec![b'a'; MAX_CLIPBOARD + 9]).len(), MAX_CLIPBOARD);
    }
}
