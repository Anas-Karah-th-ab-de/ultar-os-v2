//! The camera of the running app: it reads a code for a field. The pictures come from the camera
//! service (`ultar-camstream`), which asks the person before the app gets the first one and shows
//! the mark while the camera runs. They are read on a thread of their own ([`ultar_codes`]) and
//! kept nowhere; the camera is let go as soon as a code was read or the person ends it.

use crate::run::CameraFault;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;
use std::time::Duration;
use ultar_camstream::client::Stream;
use ultar_camstream::proto::{Mode, Status};
use ultar_ui::canvas::Canvas;
use ultar_ui::Color;

/// Longest wait for the next picture before the thread looks whether it is still wanted.
const WAIT: Duration = Duration::from_millis(200);
/// Widest picture that is searched and shown; a wider one is made smaller.
const WIDE: usize = 960;

fn fault(status: Status) -> CameraFault {
    match status {
        Status::Denied => CameraFault::Denied,
        Status::Busy => CameraFault::Busy,
        Status::NoCamera => CameraFault::Missing,
        Status::Ok | Status::Failed => CameraFault::Broken,
    }
}

/// A picture of the camera, `w` x `h` pixels, red, green and blue each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shot {
    /// Width.
    pub w: usize,
    /// Height.
    pub h: usize,
    /// The pixels, row after row.
    pub rgb: Vec<u8>,
}

impl Shot {
    /// The picture in a JPEG, at most [`WIDE`] pixels wide; `None`: not a picture.
    pub fn from_jpeg(jpeg: &[u8]) -> Option<Shot> {
        let cursor = zune_jpeg::zune_core::bytestream::ZCursor::new(jpeg);
        let mut decoder = zune_jpeg::JpegDecoder::new(cursor);
        let rgb = decoder.decode().ok()?;
        let (w, h) = decoder.dimensions()?;
        if w == 0 || h == 0 || rgb.len() != w * h * 3 {
            return None;
        }
        let step = w.div_ceil(WIDE);
        if step == 1 {
            return Some(Shot { w, h, rgb });
        }
        let small = (0..h / step).flat_map(|y| (0..w / step).map(move |x| (y * w + x) * step));
        let rgb = small.flat_map(|i| [rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]]);
        let rgb = rgb.collect();
        let (w, h) = (w / step, h / step);
        Some(Shot { w, h, rgb })
    }

    /// The code in the picture.
    fn code(&self) -> Option<String> {
        let luma = |p: &[u8]| {
            let sum = u32::from(p[0]) * 77 + u32::from(p[1]) * 150 + u32::from(p[2]) * 29;
            u8::try_from(sum >> 8).unwrap_or(u8::MAX)
        };
        let gray: Vec<u8> = self.rgb.chunks_exact(3).map(luma).collect();
        ultar_codes::read(&gray, self.w, self.h).map(|code| code.text)
    }

    /// The picture for an area of `w` x `h` pixels: as large as it fits, `ground` around it.
    pub fn canvas(&self, (w, h): (u32, u32), ground: Color) -> Option<Canvas> {
        let (aw, ah) = (w as usize, h as usize);
        let mut out = [ground.b, ground.g, ground.r, 255].repeat(aw * ah);
        // the smaller of the two scales, as a fraction: pixels of the area per pixel of the shot
        let (num, den) = if aw * self.h <= ah * self.w {
            (aw, self.w)
        } else {
            (ah, self.h)
        };
        let (fw, fh) = ((self.w * num / den).max(1), (self.h * num / den).max(1));
        let (x0, y0) = ((aw - fw.min(aw)) / 2, (ah - fh.min(ah)) / 2);
        for y in 0..fh.min(ah) {
            let row = (y * self.h / fh) * self.w;
            for x in 0..fw.min(aw) {
                let from = (row + x * self.w / fw) * 3;
                let to = ((y0 + y) * aw + x0 + x) * 4;
                out[to] = self.rgb[from + 2];
                out[to + 1] = self.rgb[from + 1];
                out[to + 2] = self.rgb[from];
            }
        }
        Canvas::from_bgrx(w, h, out).ok()
    }
}

/// What the thread tells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// A picture to be shown.
    Shot(Shot),
    /// A code, read twice in a row.
    Code(String),
    /// No picture, or none any more.
    Fault(CameraFault),
}

/// Takes a code only when two pictures in a row show the same: a code without a check digit that is
/// half covered may read as another one.
#[derive(Default)]
struct Twice(Option<String>);

impl Twice {
    fn sure(&mut self, code: Option<String>) -> Option<String> {
        let same = code.is_some() && code == self.0;
        self.0 = code;
        self.0.clone().filter(|_| same)
    }
}

/// The camera while it reads for a field. Dropping it lets the camera go.
pub struct Scanner {
    seen: Receiver<Seen>,
    over: Arc<AtomicBool>,
}

impl Scanner {
    /// Opens the camera behind `socket` on a thread of its own; `prepare` runs there first (it
    /// wakes the camera service, which may ask the person).
    pub fn start(socket: Option<&Path>, prepare: impl FnOnce() + Send + 'static) -> Scanner {
        // one picture on its way: the window shows the newest, the thread never runs ahead
        let (tell, seen) = sync_channel(1);
        let over = Arc::new(AtomicBool::new(false));
        let socket = socket.map(Path::to_path_buf);
        let work = {
            let (tell, over) = (tell.clone(), over.clone());
            move || {
                prepare();
                let opened = socket.as_deref().ok_or(CameraFault::Denied);
                let opened = opened.and_then(|s| {
                    if !s.exists() {
                        return Err(CameraFault::Missing);
                    }
                    Stream::open(s, Mode::Full).map_err(fault)
                });
                let ended = opened.map_or_else(Some, |stream| watch(&stream, &tell, &over));
                if let Some(why) = ended {
                    let _ = tell.send(Seen::Fault(why));
                }
            }
        };
        if std::thread::Builder::new()
            .name("scan".into())
            .spawn(work)
            .is_err()
        {
            let _ = tell.try_send(Seen::Fault(CameraFault::Broken));
        }
        Scanner { seen, over }
    }

    /// What came since the last call.
    pub fn take(&self) -> Vec<Seen> {
        self.seen.try_iter().collect()
    }
}

impl Drop for Scanner {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
    }
}

/// Shows and reads pictures until a code is sure, nobody wants it any more (`over`) or the camera
/// ends (then why).
fn watch(stream: &Stream, tell: &SyncSender<Seen>, over: &AtomicBool) -> Option<CameraFault> {
    let mut twice = Twice::default();
    while !over.load(Ordering::Relaxed) {
        let Some(shot) = stream.wait(WAIT).and_then(|jpeg| Shot::from_jpeg(&jpeg)) else {
            if let Some(status) = stream.ended() {
                return Some(fault(status));
            }
            continue;
        };
        let code = twice.sure(shot.code());
        if tell.send(Seen::Shot(shot)).is_err() {
            return None;
        }
        if let Some(code) = code {
            let _ = tell.send(Seen::Code(code));
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_counts_only_when_the_next_picture_shows_the_same() {
        let mut twice = Twice::default();
        let code = |text: &str| Some(text.to_owned());
        assert_eq!(twice.sure(code("4006381333931")), None, "one picture");
        assert_eq!(twice.sure(code("4006381333937")), None, "another code");
        assert_eq!(twice.sure(None), None);
        assert_eq!(twice.sure(code("4006381333931")), None, "not in a row");
        assert_eq!(twice.sure(code("4006381333931")), code("4006381333931"));
    }
}
