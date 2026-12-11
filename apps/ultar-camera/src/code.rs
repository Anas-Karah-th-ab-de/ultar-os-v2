//! QR codes in the camera's picture: where the code is and what it says.

use crate::frame::Frame;
use ultar_bus::messages::mesh::PairJoin;

/// Width above which the picture is shrunk before the search (a code fills much of the picture
/// when someone holds it up; the search is quick on a small picture).
const WIDE: u32 = 960;

/// A code that was read.
#[derive(Clone, PartialEq, Debug)]
pub struct Code {
    /// What the code says.
    pub text: String,
    /// Its four corners in the picture's pixels.
    pub corners: [(f32, f32); 4],
}

impl Code {
    /// The address the code leads to, when it is a web address.
    pub fn link(&self) -> Option<&str> {
        let t = self.text.trim();
        let web = t.starts_with("https://") || t.starts_with("http://");
        (web && !t.contains(char::is_whitespace)).then_some(t)
    }

    /// The pairing the code asks for, when a device of the mesh shows it to be paired (a TV
    /// box, a desktop): `settings://mesh/pair?device=…&code=…`, read strictly. The camera only
    /// hands it to Settings; the person confirms there before anything is paired.
    pub fn pairing(&self) -> Option<PairJoin> {
        PairJoin::from_link(&self.text)
    }
}

/// The first QR code of the picture that can be read.
pub fn read(frame: &Frame) -> Option<Code> {
    let step = frame.w.div_ceil(WIDE).max(1);
    let (w, h) = ((frame.w / step) as usize, (frame.h / step) as usize);
    if w < 21 || h < 21 {
        return None;
    }
    let mut image = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| {
        let i = (y * step as usize * frame.w as usize + x * step as usize) * 3;
        crate::frame::luma(&frame.rgb[i..i + 3])
    });
    image.detect_grids().into_iter().find_map(|grid| {
        let (_, text) = grid.decode().ok()?;
        let corners = grid
            .bounds
            .map(|p| ((p.x * step as i32) as f32, (p.y * step as i32) as f32));
        Some(Code { text, corners })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_web_address_is_a_link() {
        let code = |text: &str| Code {
            text: text.to_owned(),
            corners: [(0.0, 0.0); 4],
        };
        assert_eq!(
            code(" https://ultar.code-craft.tech/x ").link(),
            Some("https://ultar.code-craft.tech/x")
        );
        assert_eq!(code("WIFI:S:net;T:WPA;P:secret;;").link(), None);
        assert_eq!(code("https://a b").link(), None);
        assert_eq!(code("javascript:alert(1)").link(), None);
    }

    #[test]
    fn only_the_mesh_pairing_address_is_a_pairing() {
        let code = |text: &str| Code {
            text: text.to_owned(),
            corners: [(0.0, 0.0); 4],
        };
        let join = PairJoin {
            device: "abcdefghij234567klmn".into(),
            code: "042917".into(),
        };
        assert_eq!(code(&join.link()).pairing(), Some(join.clone()));
        assert_eq!(code(&join.link()).link(), None, "not a web address");
        assert_eq!(code("settings://users").pairing(), None);
        assert_eq!(code("settings://mesh/pair?device=x&code=1").pairing(), None);
        assert_eq!(code("https://ultar.code-craft.tech/").pairing(), None);
    }

    #[test]
    fn a_picture_without_a_code_has_none() {
        let gray = Frame::new(64, 64, vec![128; 64 * 64 * 3]);
        assert_eq!(gray.and_then(|f| read(&f)), None);
        let tiny = Frame::new(8, 8, vec![0; 8 * 8 * 3]);
        assert_eq!(tiny.and_then(|f| read(&f)), None);
    }
}
