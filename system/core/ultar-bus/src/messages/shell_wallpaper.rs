//! The person's own picture as the desktop background (`shell.wallpaper_room`,
//! `shell.wallpaper`; OFFEN-PLAN 9.12). The shell decodes no picture file: the picture viewer
//! does that inside its cell and hands over plain pixels in the size the shell names – a
//! bounded number of bytes that mean nothing but colours. The desktop shell answers; the phone
//! has no such service. Only the picture viewer may ask (bus policy).

use super::shell_places::SERVICE;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Most pixels of a background (a screen of 4096 × 2304).
pub const MAX_PIXELS: u64 = 4096 * 2304;
/// Longest edge of a background.
pub const MAX_EDGE: u32 = 8192;
/// Bytes of one pixel: red, green, blue.
pub const PIXEL: usize = 3;

/// `shell.wallpaper_room` – how large a background the shell takes.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WallpaperRoom {}

/// Answer to [`WallpaperRoom`]: the main screen's pixels, or fewer in its proportion.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WallpaperRoomReply {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl WallpaperRoomReply {
    /// The room of a screen of `width` × `height` pixels.
    pub fn of(width: u32, height: u32) -> WallpaperRoomReply {
        let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
        let edge = f64::from(MAX_EDGE);
        let fits = (MAX_PIXELS as f64 / (w * h)).sqrt();
        let scale = fits.min(edge / w).min(edge / h).min(1.0);
        let side = |v: f64| ((v * scale).floor() as u32).max(1);
        WallpaperRoomReply {
            width: side(w),
            height: side(h),
        }
    }
}

/// `shell.wallpaper` – the background of the person in front is this picture from now on. With
/// it goes one descriptor: a file in memory that holds [`Wallpaper::bytes`] bytes, the rows from
/// top to bottom. The setting `appearance.wallpaper.mode` becomes `custom`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Wallpaper {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl Wallpaper {
    /// How many bytes the picture has; `None`: no size the shell takes.
    pub fn bytes(&self) -> Option<usize> {
        let edges = 1..=MAX_EDGE;
        let pixels = u64::from(self.width) * u64::from(self.height);
        let fits = edges.contains(&self.width) && edges.contains(&self.height);
        (fits && pixels <= MAX_PIXELS).then(|| pixels as usize * PIXEL)
    }
}

/// Answer to [`Wallpaper`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WallpaperReply {
    /// It is the background now, also after the next start. `false`: nothing changed.
    pub kept: bool,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(WallpaperRoom, WallpaperRoomReply, Wallpaper, WallpaperReply);

impl Call for WallpaperRoom {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "wallpaper_room";
    type Reply = WallpaperRoomReply;
}

impl Call for Wallpaper {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "wallpaper";
    type Reply = WallpaperReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn a_picture_names_its_size_and_only_a_bounded_one_is_taken() {
        let ask = Wallpaper {
            width: 1920,
            height: 1080,
        };
        assert_eq!(decode::<Wallpaper>(&encode(&ask).unwrap()).unwrap(), ask);
        assert_eq!(ask.bytes(), Some(1920 * 1080 * 3));
        let of = |width, height| Wallpaper { width, height }.bytes();
        assert_eq!(of(4096, 2304), Some(4096 * 2304 * 3));
        for (w, h) in [
            (0, 1),
            (1, 0),
            (4097, 2304),
            (8193, 1),
            (u32::MAX, u32::MAX),
        ] {
            assert_eq!(of(w, h), None, "{w} {h}");
        }
    }

    #[test]
    fn the_room_is_the_screen_or_a_smaller_one_in_its_proportion() {
        let of = |w, h| WallpaperRoomReply::of(w, h);
        for (w, h) in [(1920, 1080), (1080, 1920), (3840, 2160)] {
            assert_eq!(
                of(w, h),
                WallpaperRoomReply {
                    width: w,
                    height: h
                }
            );
        }
        for (w, h) in [(5120u32, 2880u32), (7680, 4320), (16_000, 900), (0, 0)] {
            let room = of(w, h);
            let ask = Wallpaper {
                width: room.width,
                height: room.height,
            };
            assert!(ask.bytes().is_some(), "{room:?}");
            let wanted = f64::from(w.max(1)) / f64::from(h.max(1));
            let got = f64::from(room.width) / f64::from(room.height);
            assert!((wanted / got - 1.0).abs() < 0.01, "{room:?}");
        }
    }
}
